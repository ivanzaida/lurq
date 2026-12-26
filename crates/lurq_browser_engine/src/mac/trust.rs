//! What a server asks for or shows before it answers: a name and a password, a certificate.

use std::rc::Rc;

use block2::RcBlock;
use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::{ClassType, Message, msg_send, rc::Retained, runtime::AnyObject, sel};
use objc2_core_foundation::{CFArray, CFError, CFRetained};
use objc2_foundation::{
  NSString, NSURLAuthenticationChallenge, NSURLAuthenticationMethodDefault, NSURLAuthenticationMethodHTTPBasic,
  NSURLAuthenticationMethodHTTPDigest, NSURLAuthenticationMethodNTLM, NSURLAuthenticationMethodServerTrust,
  NSURLCredential, NSURLCredentialPersistence, NSURLProtectionSpace, NSURLSessionAuthChallengeDisposition,
};
use objc2_security::{
  SecCertificate, SecTrust, errSecCertificateExpired, errSecCertificateNotValidYet, errSecCertificateRevoked,
  errSecHostNameMismatch, errSecNotTrusted,
};

use super::{Host, hosted::Hosted, turns::Queue};
use crate::{
  Fault, Request, SignIn,
  kept::{Kept, asker, awaited},
};

type Answer = RcBlock<dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential)>;

fn uses(answer: &Answer, given: Option<Retained<NSURLCredential>>) {
  match given {
    Some(given) => answer.call((
      NSURLSessionAuthChallengeDisposition::UseCredential,
      Retained::autorelease_ptr(given),
    )),
    None => otherwise(
      answer,
      NSURLSessionAuthChallengeDisposition::CancelAuthenticationChallenge,
    ),
  }
}

fn otherwise(answer: &Answer, how: NSURLSessionAuthChallengeDisposition) {
  answer.call((how, std::ptr::null_mut()));
}

fn site(of: &NSURLProtectionSpace) -> String {
  let scheme = of
    .protocol()
    .map_or_else(|| "https".to_owned(), |scheme| scheme.to_string());
  match (scheme.as_str(), of.port()) {
    ("https", 443) | ("http", 80) => format!("{scheme}://{}/", of.host()),
    (_, port) => format!("{scheme}://{}:{port}/", of.host()),
  }
}

/// WebKit gives one that hands every call to another, which `objc2` takes for one with no such methods.
fn whole(by: &NSURLAuthenticationChallenge) -> Retained<NSURLAuthenticationChallenge> {
  // SAFETY: every object has the method, and gives another of the kind or none.
  let whole: Option<Retained<AnyObject>> = unsafe { msg_send![by, forwardingTargetForSelector: sel!(protectionSpace)] };
  let whole = whole.and_then(|whole| whole.downcast::<NSURLAuthenticationChallenge>().ok());
  whole.unwrap_or_else(|| by.retain())
}

pub(super) fn challenged(page: &Rc<Hosted>, by: &NSURLAuthenticationChallenge, answer: Answer) {
  let by = whole(by);
  let space = by.protectionSpace();
  let kind = space.authenticationMethod();
  // SAFETY: the names are the system's own.
  let (signs, shows) = unsafe {
    let signs = [
      NSURLAuthenticationMethodDefault,
      NSURLAuthenticationMethodHTTPBasic,
      NSURLAuthenticationMethodHTTPDigest,
      NSURLAuthenticationMethodNTLM,
    ];
    (signs, NSURLAuthenticationMethodServerTrust)
  };
  if signs.iter().any(|sign| **sign == *kind) {
    return sign_in(page, &space, answer);
  }
  // SAFETY: a space of this kind has what the server showed.
  let trust: Option<Retained<SecTrust>> = match *kind == *shows {
    true => unsafe { msg_send![&space, serverTrust] },
    false => None,
  };
  match trust {
    Some(trust) => certificate(page, &space, trust.into(), answer),
    None => otherwise(&answer, NSURLSessionAuthChallengeDisposition::PerformDefaultHandling),
  }
}

fn sign_in(page: &Rc<Hosted>, space: &NSURLProtectionSpace, answer: Answer) {
  let answered = move |given: Option<SignIn>| match given {
    Some(SignIn { user, password }) => {
      let [user, password] = [user, password].map(|text| NSString::from_str(&text));
      let given = NSURLCredential::credentialWithUser_password_persistence(
        &user,
        &password,
        NSURLCredentialPersistence::ForSession,
      );
      uses(&answer, Some(given));
    }
    // The site then shows what it has for those who did not sign in.
    None => otherwise(&answer, NSURLSessionAuthChallengeDisposition::RejectProtectionSpace),
  };
  if let Ok(reply) = awaited(page.id, answered) {
    let site = site(space);
    let going = page
      .plan
      .going
      .borrow()
      .clone()
      .filter(|going| going.starts_with(&site));
    asker(&page.plan.of.options.on_request)(Request::SignIn {
      address: going.unwrap_or(site),
      realm: space.realm().map(|realm| realm.to_string()).unwrap_or_default(),
      reply,
    });
  }
}

fn allowed(trust: &Shown) -> Option<Retained<NSURLCredential>> {
  // SAFETY: the credential holds what the server showed.
  unsafe { msg_send![NSURLCredential::class(), credentialForTrust: &*trust.0] }
}

/// On its way to a thread that may wait for the network, and back.
struct Shown(CFRetained<SecTrust>);

// SAFETY: what it is asked may be asked from any thread, one at a time.
unsafe impl Send for Shown {}

fn fault(why: &CFError) -> Fault {
  match i32::try_from(why.code()).unwrap_or_default() {
    code if code == errSecCertificateExpired || code == errSecCertificateNotValidYet => Fault::Expired,
    code if code == errSecHostNameMismatch => Fault::WrongName,
    code if code == errSecNotTrusted => Fault::Untrusted,
    code if code == errSecCertificateRevoked => Fault::Revoked,
    _ => Fault::Other,
  }
}

fn certificate(page: &Rc<Hosted>, space: &NSURLProtectionSpace, trust: CFRetained<SecTrust>, answer: Answer) {
  let (id, engine, site) = (page.id, page.plan.of.engine, site(space));
  let trust = Shown(trust);
  if Host::with(engine, |host| host.trusted.contains(&site)) == Some(true) {
    return uses(&answer, allowed(&trust));
  }
  let Ok(answer) = Kept::new(id, answer) else { return };
  DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::Default)).exec_async(move || {
    let trust = trust;
    let mut why = std::ptr::null_mut();
    // SAFETY: the reason is written where it is not trusted, and is then ours.
    let why = unsafe {
      let is_trusted = trust.0.evaluate_with_error(&mut why);
      let why = std::ptr::NonNull::new(why).map(|why| CFRetained::from_raw(why));
      (!is_trusted).then(|| why.map_or(Fault::Other, |why| fault(&why)))
    };
    Queue.run(move || {
      let Some(answer) = answer.take() else { return };
      match why {
        None => otherwise(&answer, NSURLSessionAuthChallengeDisposition::PerformDefaultHandling),
        Some(why) => distrusts(id, site, trust, why, answer),
      }
    });
  });
}

fn distrusts(id: u64, address: String, trust: Shown, fault: Fault, answer: Answer) {
  let Some(page) = Host::page(id) else {
    return uses(&answer, None);
  };
  let (to, by) = names(&trust.0);
  let (engine, site) = (page.plan.of.engine, address.clone());
  let answered = move |said: Option<()>| {
    uses(
      &answer,
      said.and_then(|()| {
        Host::with(engine, |host| host.trusted.insert(site));
        allowed(&trust)
      }),
    );
  };
  if let Ok(reply) = awaited(id, answered) {
    asker(&page.plan.of.options.on_request)(Request::BadCertificate {
      address,
      fault,
      issued_to: to,
      issued_by: by,
      reply,
    });
  }
}

/// Whom the certificate is of, and who gave it.
fn names(trust: &SecTrust) -> (String, String) {
  // SAFETY: a chain is a list of certificates.
  unsafe {
    let chain: Option<CFRetained<CFArray<SecCertificate>>> =
      trust.certificate_chain().map(|chain| CFRetained::cast_unchecked(chain));
    let Some(own) = chain.and_then(|chain| chain.get(0)) else {
      return Default::default();
    };
    let to = own.subject_summary().map(|to| to.to_string()).unwrap_or_default();
    (to, issuer(&own.data().to_vec()).unwrap_or_default())
  }
}

/// A part of what is written in DER: its kind, what is in it, and what is after it.
fn part(der: &[u8]) -> Option<(u8, &[u8], &[u8])> {
  let (&kind, rest) = der.split_first()?;
  let (&long, mut rest) = rest.split_first()?;
  let mut length = usize::from(long);
  if long & 0x80 != 0 {
    let (sides, after) = rest.split_at_checked(usize::from(long & 0x7f))?;
    length = sides
      .iter()
      .try_fold(0_usize, |sum, side| sum.checked_mul(256)?.checked_add((*side).into()))?;
    rest = after;
  }
  let (within, after) = rest.split_at_checked(length)?;
  Some((kind, within, after))
}

/// macOS tells whom a certificate is of, and not who gave it.
fn issuer(der: &[u8]) -> Option<String> {
  let (_, whole, _) = part(der)?;
  let (_, mut rest, _) = part(whole)?;
  // Its version, where it says it.
  if let (0xa0, _, after) = part(rest)? {
    rest = after;
  }
  // A number, and how it is signed.
  for _ in 0..2 {
    rest = part(rest)?.2;
  }
  let (_, mut names, _) = part(rest)?;
  let mut said = [None, None];
  while let Some((_, set, after)) = part(names) {
    names = after;
    let (_, name, _) = part(set)?;
    let (_, of, value) = part(name)?;
    let text = part(value).map(|(_, text, _)| String::from_utf8_lossy(text).into_owned());
    match of {
      [0x55, 4, 3] => said[0] = text,
      [0x55, 4, 10] => said[1] = text,
      _ => {}
    }
  }
  said.into_iter().flatten().next()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_certificate_says_who_gave_it() {
    let within = |kind: u8, parts: &[&[u8]]| {
      let all = parts.concat();
      [&[kind, 0x81, all.len() as u8][..], &all].concat()
    };
    let name = |of: u8, text: &str| {
      let of = within(6, &[&[0x55, 4, of]]);
      within(0x31, &[&within(0x30, &[&of, &within(12, &[text.as_bytes()])])])
    };
    let by = within(0x30, &[&name(10, "Lurq"), &name(3, "Lurq root")]);
    let (version, number, signed) = (within(0xa0, &[&[2, 1, 2]]), within(2, &[&[7]]), within(0x30, &[]));
    let certificate = within(0x30, &[&within(0x30, &[&version, &number, &signed, &by])]);
    assert_eq!(issuer(&certificate).as_deref(), Some("Lurq root"));
    assert_eq!(issuer(&certificate[..20]), None);
  }
}
