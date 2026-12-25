//! Where a page goes, and the windows it opens.

use std::{
  cell::Cell,
  ptr::NonNull,
  rc::Rc,
  sync::{Arc, Mutex},
};

use block2::RcBlock;
use objc2::{Message, rc::Retained};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSHTTPURLResponse, NSNumber, NSString, NSURL, ns_string};
use objc2_web_kit::{
  WKNavigationAction, WKNavigationActionPolicy, WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType,
  WKWebView, WKWebViewConfiguration, WKWebpagePreferences, WKWindowFeatures,
};
use url::Position;

use super::{Host, hosted::Hosted, makes, mtm};
use crate::{
  Opens, Reply, Request, Site,
  kept::{asker, awaited, reply},
};

type Decide = RcBlock<dyn Fn(WKNavigationActionPolicy, NonNull<WKWebpagePreferences>)>;

/// A way a page is about to go: WebKit waits until it is decided.
pub(super) struct Goes {
  action: Retained<WKNavigationAction>,
  preferences: Retained<WKWebpagePreferences>,
  decide: Cell<Option<Decide>>,
}

impl Goes {
  pub(super) fn new(action: &WKNavigationAction, preferences: &WKWebpagePreferences, decide: Decide) -> Self {
    Self {
      action: action.retain(),
      preferences: preferences.retain(),
      decide: Cell::new(Some(decide)),
    }
  }

  pub(super) fn decide(&self, policy: WKNavigationActionPolicy) {
    if let Some(decide) = self.decide.take() {
      decide.call((policy, NonNull::from(&*self.preferences)));
    }
  }

  fn address(&self) -> String {
    // SAFETY: WebKit gives a whole request.
    address(unsafe { self.action.request() }.URL().as_deref())
  }
}

/// Unanswered, WebKit would end the program.
impl Drop for Goes {
  fn drop(&mut self) {
    self.decide(WKNavigationActionPolicy::Cancel);
  }
}

pub(super) fn address(of: Option<&NSURL>) -> String {
  of.and_then(NSURL::absoluteString)
    .map(|address| address.to_string())
    .unwrap_or_default()
}

pub(super) fn url(address: &str) -> Option<Retained<NSURL>> {
  let parsed = url::Url::parse(address).ok()?;
  let given = |address: &str| NSURL::URLWithString_encodingInvalidCharacters(&NSString::from_str(address), false);
  given(parsed.as_str()).or_else(|| given(&encoded(&parsed)))
}

/// With nothing left for the system to encode. Before macOS 27 it encodes each `%` once more where it finds anything:
/// `%3C` comes to the page as itself, and not as `<`.
fn encoded(address: &url::Url) -> String {
  let (host, rest) = address.as_str().split_at(address[..Position::BeforePath].len());
  let mut said = host.to_owned();
  let mut is_part = false;
  for (at, byte) in rest.bytes().enumerate() {
    let is_code = || {
      let code = rest.as_bytes().get(at + 1..at + 3);
      code.is_some_and(|code| code.iter().all(u8::is_ascii_hexdigit))
    };
    let stays = match byte {
      b'%' => is_code(),
      b'#' => !std::mem::replace(&mut is_part, true),
      _ => byte.is_ascii_alphanumeric() || b"-._~:/?@!$&'()*+,;=".contains(&byte),
    };
    if stays {
      said.push(char::from(byte));
    } else {
      said.push_str(&format!("%{byte:02X}"));
    }
  }
  said
}

/// Who asks: `https://example.com/`, or nothing.
pub(super) fn site(address: &str) -> String {
  Site::of(address).map(|site| format!("{site}/")).unwrap_or_default()
}

fn is_webs(address: &str) -> bool {
  let scheme = address.split_once(':').map_or("", |(scheme, _)| scheme);
  ["http", "https", "about", "data", "blob", "file", "javascript"].contains(&scheme)
    // SAFETY: called on the main thread.
    || unsafe { WKWebView::handlesURLScheme(&NSString::from_str(scheme), mtm()) }
}

/// To another place of the document that is there: nothing is loaded.
fn stays(page: &Hosted, address: &str, kind: WKNavigationType) -> bool {
  let whole = |address: &str| address.split_once('#').map(|(whole, _)| whole.to_owned());
  let now = page.plan.at.borrow().clone().unwrap_or_default();
  kind != WKNavigationType::Reload
    && !page.alive.loading.get()
    && whole(address).is_some_and(|there| there == whole(&now).unwrap_or(now))
}

pub(super) fn goes(page: &Rc<Hosted>, goes: Goes) {
  let (id, address) = (page.id, goes.address());
  // SAFETY: WebKit gives a whole action.
  let (target, kind, is_file) = unsafe {
    let (target, kind) = (goes.action.targetFrame(), goes.action.navigationType());
    goes
      .preferences
      .setAllowsContentJavaScript(page.plan.of.options.runs_scripts);
    (target, kind, goes.action.shouldPerformDownload())
  };
  if !is_webs(&address) {
    goes.decide(WKNavigationActionPolicy::Cancel);
    return outside(page, address);
  }
  if is_file {
    return goes.decide(WKNavigationActionPolicy::Download);
  }
  // SAFETY: as above.
  if target.is_none_or(|frame| !unsafe { frame.isMainFrame() }) || stays(page, &address, kind) {
    return goes.decide(WKNavigationActionPolicy::Allow);
  }
  if kind == WKNavigationType::FormResubmitted {
    // A person is to be asked of it, and there is no such question: what the form brought is asked for and not sent.
    goes.decide(WKNavigationActionPolicy::Cancel);
    let goes = page.go(&address);
    page.coming.goes.replace(goes);
    return;
  }
  if page.is_shown_why.borrow_mut().take_if(|why| *why == address).is_some() {
    return goes.decide(WKNavigationActionPolicy::Allow);
  }
  let answered = move |allowed: Option<()>| match allowed {
    Some(()) => goes.decide(WKNavigationActionPolicy::Allow),
    None => {
      goes.decide(WKNavigationActionPolicy::Cancel);
      if let Some(page) = Host::page(id) {
        page.is_there(None, Err("the app did not let it".into()));
        page.loaded();
      }
    }
  };
  if let Ok(reply) = awaited(id, answered) {
    asker(&page.plan.of.options.on_request)(Request::Navigate { address, reply });
  }
}

fn outside(page: &Rc<Hosted>, address: String) {
  let there = address.clone();
  let reply = reply(page.id, move |allowed: Option<()>| {
    if let Some(there) = allowed.and_then(|()| url(&there)) {
      NSWorkspace::sharedWorkspace().openURL(&there);
    }
  });
  if let Ok(reply) = reply {
    asker(&page.plan.of.options.on_request)(Request::OutsideApp {
      site: site(&page.address()),
      by_person: page.hand.is_pressed(),
      address,
      reply,
    });
  }
}

/// What the app said of a window as it was asked: only then may the page be told that there is none.
enum Said {
  Asked,
  Given(Option<Opens>),
  Later,
}

/// A window is there at once, as the page's script goes on with it; it goes nowhere until the app says whose it is.
pub(super) fn window(
  page: &Rc<Hosted>,
  set: &WKWebViewConfiguration,
  action: &WKNavigationAction,
  features: &WKWindowFeatures,
) -> Option<Retained<WKWebView>> {
  let made = makes::unclaimed(set);
  let view: Retained<WKWebView> = made.view.clone().into_super();
  // SAFETY: WebKit gives whole parts.
  let (address, size) = unsafe {
    let side = |side: Option<Retained<NSNumber>>| side.map(|side| side.as_u32());
    let size = side(features.width()).zip(side(features.height()));
    (address(action.request().URL().as_deref()), size)
  };
  let (id, there) = (page.id, address.clone());
  let opener = Rc::clone(&page.plan);
  let reply = awaited(id, move |opens: Option<Opens>| match opens {
    Some(Opens::Here) => {
      if let Some(page) = Host::page(id) {
        page.go(&there);
      }
    }
    Some(Opens::In(new)) => {
      let Some(plan) = Host::plan(new.0.id) else { return };
      if plan.of.options.profile == opener.of.options.profile && plan.of.engine == opener.of.engine {
        opener.is_related.set(true);
        plan.adopt(made);
      }
    }
    None => {}
  });
  let reply = reply.ok()?;
  let said = Arc::new(Mutex::new((Said::Asked, Some(reply))));
  let says = Arc::clone(&said);
  let first = Reply::new(move |opens| {
    let mut said = says.lock().unwrap();
    match (&said.0, opens) {
      (Said::Asked, opens) => said.0 = Said::Given(opens),
      (_, Some(opens)) => {
        if let Some(reply) = said.1.take() {
          reply.give(opens);
        }
      }
      _ => drop(said.1.take()),
    }
  });
  asker(&page.plan.of.options.on_request)(Request::Window {
    address,
    size,
    by_person: page.hand.is_pressed(),
    reply: first,
  });
  let mut said = said.lock().unwrap();
  let Said::Given(opens) = std::mem::replace(&mut said.0, Said::Later) else {
    return Some(view);
  };
  let reply = said.1.take()?;
  let opens = opens?;
  let is_opened = matches!(opens, Opens::In(_));
  reply.give(opens);
  is_opened.then_some(view)
}

/// Whether what came is shown, or is a file.
pub(super) fn shows(came: &WKNavigationResponse) -> WKNavigationResponsePolicy {
  // SAFETY: WebKit gives a whole response.
  let (response, can) = unsafe { (came.response(), came.canShowMIMEType()) };
  let given = response.downcast::<NSHTTPURLResponse>().ok();
  let given = given.and_then(|given| given.valueForHTTPHeaderField(ns_string!("Content-Disposition")));
  let is_file = given.is_some_and(|given| {
    given
      .to_string()
      .trim_start()
      .to_ascii_lowercase()
      .starts_with("attachment")
  });
  match can && !is_file {
    true => WKNavigationResponsePolicy::Allow,
    false => WKNavigationResponsePolicy::Download,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn what_is_encoded_in_an_address_is_not_encoded_again() {
    let is = |given: &str| address(url(given).as_deref());
    assert_eq!(
      is("data:text/html,<i>a%25b?c</i>#d#e"),
      "data:text/html,%3Ci%3Ea%25b?c%3C/i%3E#d%23e"
    );
    assert_eq!(is("data:text/plain,50% [é]"), "data:text/plain,50%25%20%5B%C3%A9%5D");
    assert_eq!(is("http://a.b/c|d%20e?f=<"), "http://a.b/c%7Cd%20e?f=%3C");
    assert_eq!(is("http://[::1]:80/a b"), "http://[::1]/a%20b");
    assert_eq!(is("https://a.b/c?d=e#f"), "https://a.b/c?d=e#f");
  }
}
