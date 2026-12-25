//! What a profile keeps: cookies, storage, cache.

use std::{
  cell::RefCell,
  rc::Rc,
  time::{Duration, SystemTime},
};

use block2::RcBlock;
use objc2::{
  DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
  rc::Retained,
  runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSArray, NSDate, NSDictionary, NSError, NSHTTPCookie, NSSet, NSString, NSURL, ns_string};
use objc2_web_kit::*;
use serde_json::{Value, json};

use super::{ASKED, hosted::Hosted, mtm, profile, world};
use crate::{
  Area, Cookie, Data, Error, Items, Profile, SameSite, Site,
  data::{at, seconds},
  pending::Promise,
};

fn store<T>(profile: &Profile, answer: Promise<T>) -> Option<(Retained<WKWebsiteDataStore>, Promise<T>)> {
  match profile::store(ASKED.get(), profile) {
    Ok(store) => Some((store, answer)),
    Err(why) => {
      answer.keep(Err(Error::NoBrowser(why)));
      None
    }
  }
}

fn read(cookie: &NSHTTPCookie) -> Cookie {
  let same_site = cookie.sameSitePolicy().map(|policy| policy.to_string());
  Cookie {
    name: cookie.name().to_string(),
    value: cookie.value().to_string(),
    domain: cookie.domain().to_string(),
    path: cookie.path().to_string(),
    expires: cookie.expiresDate().and_then(|date| at(date.timeIntervalSince1970())),
    http_only: cookie.isHTTPOnly(),
    secure: cookie.isSecure(),
    same_site: match same_site.as_deref() {
      Some("strict" | "Strict") => SameSite::Strict,
      Some("lax" | "Lax") => SameSite::Lax,
      _ => SameSite::None,
    },
  }
}

type Told = Box<dyn FnOnce(Vec<Retained<NSHTTPCookie>>)>;

fn list(store: &WKWebsiteDataStore, told: impl FnOnce(Vec<Retained<NSHTTPCookie>>) + 'static) {
  let told: Told = Box::new(told);
  let told = world::once(told);
  // SAFETY: WebKit gives a list, and holds the store until then.
  unsafe {
    let cookies = store.httpCookieStore();
    let kept = cookies.clone();
    cookies.getAllCookies(&RcBlock::new(move |all: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
      let _kept = &kept;
      told(all.as_ref().to_vec());
    }));
  }
}

/// Whether a request for the address has the cookie.
fn is_sent(cookie: &Cookie, to: &url::Url) -> bool {
  let host = to.host_str().unwrap_or_default();
  let of = cookie.domain.as_str();
  let is_host = match of.strip_prefix('.') {
    Some(over) => host == over || host.ends_with(of),
    None => host == of,
  };
  let path = to.path();
  let is_path = path
    .strip_prefix(cookie.path.as_str())
    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/') || cookie.path.ends_with('/'));
  is_host && is_path && (!cookie.secure || to.scheme() == "https" || host == "localhost")
}

pub(crate) fn cookies(profile: &Profile, address: &str, answer: Promise<Vec<Cookie>>) {
  let Some((store, answer)) = store(profile, answer) else {
    return;
  };
  let to = url::Url::parse(address).ok().filter(|_| !address.is_empty());
  if to.is_none() && !address.is_empty() {
    return answer.keep(Err(Error::Wrong(address.to_owned())));
  }
  list(&store, move |all| {
    let all = all.iter().map(|cookie| read(cookie));
    answer.keep(Ok(
      all
        .filter(|cookie| to.as_ref().is_none_or(|to| is_sent(cookie, to)))
        .collect(),
    ));
  });
}

/// As a server would write it: so alone is a cookie hidden from scripts made.
fn written(cookie: &Cookie) -> String {
  let mut said = format!("{}={}; Path={}", cookie.name, cookie.value, cookie.path);
  if cookie.domain.starts_with('.') {
    said += &format!("; Domain={}", cookie.domain);
  }
  if let Some(expires) = cookie.expires {
    let left = expires.duration_since(SystemTime::now()).unwrap_or_default();
    said += &format!("; Max-Age={}", left.as_secs_f64().ceil());
  }
  for (is, what) in [(cookie.secure, "; Secure"), (cookie.http_only, "; HttpOnly")] {
    if is {
      said += what;
    }
  }
  said
    + match cookie.same_site {
      SameSite::None => "; SameSite=None",
      SameSite::Lax => "; SameSite=Lax",
      SameSite::Strict => "; SameSite=Strict",
    }
}

fn is_same(one: &Cookie, other: &Cookie) -> bool {
  one.name == other.name
    && one.path == other.path
    && one.domain.trim_start_matches('.') == other.domain.trim_start_matches('.')
}

/// WebKit says nothing of a cookie it did not take, so it is looked for after.
pub(crate) fn set_cookie(profile: &Profile, cookie: Cookie, answer: Promise<()>) {
  let Some((store, answer)) = store(profile, answer) else {
    return;
  };
  let refused = Error::Refused(format!("the browser did not take {cookie:?}"));
  let scheme = if cookie.secure { "https" } else { "http" };
  let there = format!("{scheme}://{}{}", cookie.domain.trim_start_matches('.'), cookie.path);
  let is_plain = |text: &str| !text.contains([';', '\r', '\n']);
  let made = NSURL::URLWithString(&NSString::from_str(&there))
    .filter(|_| {
      [&cookie.name, &cookie.value, &cookie.domain, &cookie.path]
        .into_iter()
        .all(|text| is_plain(text))
    })
    .and_then(|there| {
      let header =
        NSDictionary::from_retained_objects(&[ns_string!("Set-Cookie")], &[NSString::from_str(&written(&cookie))]);
      NSHTTPCookie::cookiesWithResponseHeaderFields_forURL(&header, &there).firstObject()
    });
  let Some(made) = made else {
    return answer.keep(Err(refused));
  };
  let past = cookie.expires.is_some_and(|expires| expires <= SystemTime::now());
  let inner = store.clone();
  let done = world::once(move |()| {
    list(&inner, move |all| {
      let has = |other: &Retained<NSHTTPCookie>| {
        let other = read(other);
        is_same(&cookie, &other) && cookie.value == other.value
      };
      answer.keep(match past || all.iter().any(has) {
        true => Ok(()),
        false => Err(refused),
      });
    });
  });
  // SAFETY: a cookie made by the system.
  unsafe {
    store
      .httpCookieStore()
      .setCookie_completionHandler(&made, Some(&RcBlock::new(move || done(()))));
  }
}

pub(crate) fn remove_cookie(profile: &Profile, name: &str, domain: &str, path: &str, answer: Promise<()>) {
  let Some((store, answer)) = store(profile, answer) else {
    return;
  };
  let mut of = Cookie::new(name, "", domain);
  of.path = path.to_owned();
  let inner = store.clone();
  list(&store, move |all| {
    // The last of them answers.
    let over = |held: Option<Rc<Promise<()>>>| {
      if let Some(answer) = held.and_then(Rc::into_inner) {
        answer.keep(Ok(()));
      }
    };
    let answer = Rc::new(answer);
    for cookie in all.iter().filter(|cookie| is_same(&of, &read(cookie))) {
      let held = RefCell::new(Some(Rc::clone(&answer)));
      let done = RcBlock::new(move || over(held.take()));
      // SAFETY: a cookie of the same store.
      unsafe {
        inner
          .httpCookieStore()
          .deleteCookie_completionHandler(cookie, Some(&done))
      };
    }
    over(Some(answer));
  });
}

/// Ends what lasts as long as the browser.
pub(super) fn end_session(store: &Retained<WKWebsiteDataStore>) {
  let inner = store.clone();
  list(store, move |all| {
    for cookie in all.iter().filter(|cookie| cookie.isSessionOnly()) {
      // SAFETY: a cookie of the same store.
      unsafe { inner.httpCookieStore().deleteCookie_completionHandler(cookie, None) };
    }
  });
}

pub(crate) fn clear(profile: &Profile, what: &[Data], within: Option<Duration>, answer: Promise<()>) {
  let Some((store, answer)) = store(profile, answer) else {
    return;
  };
  // SAFETY: the names are WebKit's own, and it is called on the main thread.
  unsafe {
    let mut kinds: Vec<Retained<NSString>> = Vec::new();
    for what in what {
      let of: &[&NSString] = match what {
        Data::Cookies => &[WKWebsiteDataTypeCookies],
        Data::Storage => &[
          WKWebsiteDataTypeLocalStorage,
          WKWebsiteDataTypeSessionStorage,
          WKWebsiteDataTypeIndexedDBDatabases,
          WKWebsiteDataTypeServiceWorkerRegistrations,
          WKWebsiteDataTypeFetchCache,
          WKWebsiteDataTypeFileSystem,
        ],
        Data::Cache => &[WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeMemoryCache],
        Data::All => {
          kinds.extend(WKWebsiteDataStore::allWebsiteDataTypes(mtm()).to_vec());
          &[]
        }
      };
      kinds.extend(of.iter().map(|name| name.retain()));
    }
    let from = within.map_or(0.0, |within| seconds(SystemTime::now()) - within.as_secs_f64());
    let from = NSDate::dateWithTimeIntervalSince1970(from);
    let kept = store.clone();
    let done = world::once(move |()| {
      let _kept = kept;
      answer.keep(Ok(()));
    });
    store.removeDataOfTypes_modifiedSince_completionHandler(
      &NSSet::from_retained_slice(&kinds),
      &from,
      &RcBlock::new(move || done(())),
    );
  }
}

pub(crate) const READ: &str =
  "JSON.stringify(Object.entries(localStorage).map(item => item.map(text => text.toWellFormed())))";

pub(crate) fn write(changes: &[(String, Option<String>)]) -> String {
  writes("localStorage", changes)
}

/// Each change is told to the process that keeps them, and is there once that answers what was asked of it after.
fn writes(area: &str, changes: &[(String, Option<String>)]) -> String {
  format!(
    "(async () => {{ for (const [name, value] of {}) \
     value === null ? {area}.removeItem(name) : {area}.setItem(name, value); \
     await indexedDB.databases().catch(() => null) }})()",
    json!(changes)
  )
}

type Then = Box<dyn FnOnce(bool)>;

define_class!(
  // SAFETY: an object of its own.
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[ivars = RefCell<Option<Then>>]
  /// Told once that an empty document is there.
  struct There;

  unsafe impl NSObjectProtocol for There {}

  unsafe impl WKNavigationDelegate for There {
    #[unsafe(method(webView:didFinishNavigation:))]
    fn finished(&self, _view: &WKWebView, _of: Option<&WKNavigation>) {
      self.tell(true);
    }

    #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
    fn failed(&self, _view: &WKWebView, _of: Option<&WKNavigation>, _why: &NSError) {
      self.tell(false);
    }

    #[unsafe(method(webViewWebContentProcessDidTerminate:))]
    fn fell(&self, _view: &WKWebView) {
      self.tell(false);
    }
  }
);

impl There {
  fn new(mtm: MainThreadMarker) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(RefCell::default());
    // SAFETY: the initializer of `NSObject`.
    unsafe { msg_send![super(this), init] }
  }

  fn tell(&self, is_there: bool) {
    let then = self.ivars().take();
    if let Some(then) = then {
      then(is_there);
    }
  }
}

/// Runs a script in an empty document of the site: nothing is asked of the network, and none of the site's own
/// scripts is there to answer.
pub(crate) fn in_site(profile: &Profile, site: &Site, script: &str, answer: Promise<Value>) {
  let Some((store, answer)) = store(profile, answer) else {
    return;
  };
  let Some(site) = NSURL::URLWithString(&NSString::from_str(site.as_str())) else {
    return answer.keep(Err(Error::Wrong(site.to_string())));
  };
  let (there, script) = (There::new(mtm()), script.to_owned());
  // SAFETY: called on the main thread.
  unsafe {
    let set = WKWebViewConfiguration::new(mtm());
    set.setWebsiteDataStore(&store);
    let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm()), Default::default(), &set);
    view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*there)));
    let (held, inner) = (there.clone(), view.clone());
    // Taken out once it is there: held by its own view, it would never be let go of.
    let then: Then = Box::new(move |is_there| {
      if !is_there {
        return answer.keep(Err(Error::Crashed));
      }
      let kept = (held, inner.clone());
      world::ask(&inner, None, &script, move |said| {
        answer.keep(said);
        super::turns::next(move || drop(kept));
      });
    });
    *there.ivars().borrow_mut() = Some(then);
    view.loadHTMLString_baseURL(ns_string!("<!doctype html>"), Some(&site));
  }
}

fn name(area: Area) -> &'static str {
  match area {
    Area::Local => "localStorage",
    Area::Page => "sessionStorage",
  }
}

pub(super) fn page_storage(page: &Hosted, area: Area, answer: Promise<Items>) {
  if let Err(error) = Site::of(&page.address()) {
    return answer.keep(Err(error));
  }
  world::ask(
    &page.view,
    None,
    &format!("Object.entries({})", name(area)),
    move |said| {
      answer.keep(said.and_then(|said| {
        serde_json::from_value::<Vec<(String, String)>>(said)
          .map(|items| items.into_iter().collect())
          .map_err(|error| Error::Refused(error.to_string()))
      }));
    },
  );
}

pub(super) fn change_page_storage(
  page: &Hosted,
  area: Area,
  changes: &[(String, Option<String>)],
  answer: Promise<()>,
) {
  if let Err(error) = Site::of(&page.address()) {
    return answer.keep(Err(error));
  }
  world::ask(&page.view, None, &writes(name(area), changes), move |said| {
    answer.keep(said.map(|_| ()));
  });
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_cookie_goes_with_the_requests_it_is_for() {
    let sent = |domain: &str, path: &str, secure: bool, to: &str| {
      let mut cookie = Cookie::new("a", "b", domain);
      (cookie.path, cookie.secure) = (path.to_owned(), secure);
      is_sent(&cookie, &url::Url::parse(to).unwrap())
    };
    assert!(sent("a.test", "/", true, "https://a.test/x") && !sent("a.test", "/", true, "http://a.test/"));
    assert!(!sent("a.test", "/", false, "http://b.a.test/") && sent(".a.test", "/", false, "http://b.a.test/"));
    assert!(sent(".a.test", "/", false, "http://a.test/") && !sent(".a.test", "/", false, "http://ba.test/"));
    assert!(sent("a.test", "/x", false, "http://a.test/x/y") && !sent("a.test", "/x", false, "http://a.test/xy"));
  }

  #[test]
  fn a_cookie_is_written_as_a_server_would() {
    let mut cookie = Cookie::new("sid", "1", ".a.test");
    cookie.http_only = true;
    assert_eq!(
      written(&cookie),
      "sid=1; Path=/; Domain=.a.test; Secure; HttpOnly; SameSite=Lax"
    );
  }
}
