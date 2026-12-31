//! A document on its way, there, or not to be had.

use std::{rc::Rc, time::Duration};

use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{
  NSDictionary, NSError, NSErrorUserInfoKey, NSHTTPURLResponse, NSString, NSURL, NSURLErrorDomain,
  NSURLErrorFailingURLErrorKey, NSURLRequest,
};
use objc2_web_kit::{WKNavigation, WKNavigationResponse};
use serde_json::json;

use super::{asks::address, hosted::Hosted, turns};
use crate::{Life, PageEvent};

/// WebKit asks of a form it does not send again within so long.
const ASKS: Duration = Duration::from_millis(100);

impl Hosted {
  pub(super) fn started(&self) {
    let alive = &self.alive;
    alive.loading.set(true);
    alive.on_its_way.set(true);
    alive.documents.set(alive.documents.get() + 1);
    let address = self.address();
    self.coming.asks.set(address.starts_with("http"));
    *self.plan.going.borrow_mut() = Some(address);
    self.plan.say(PageEvent::Loading(true));
  }

  pub(super) fn responded(&self, response: &WKNavigationResponse) {
    // SAFETY: WebKit gives a whole response.
    let (is_main, came) = unsafe { (response.isForMainFrame(), response.response()) };
    if is_main {
      self.coming.asks.set(false);
      self.answers.borrow_mut().clear();
    }
    if let Ok(came) = came.downcast::<NSHTTPURLResponse>() {
      self
        .answers
        .borrow_mut()
        .insert(address(came.URL().as_deref()), came.statusCode());
    }
  }

  pub(super) fn arrive(self: &Rc<Self>, of: Option<&WKNavigation>) {
    if let Some(why) = self.is_nowhere(of) {
      return self.failed(&why, true, of);
    }
    self.is_there(of, Ok(()));
    self.coming.asks.set(false);
    self.alive.on_its_way.set(false);
    self.frames.borrow_mut().clear();
    self.traffic.clear();
    self.cursor.take();
    self.plan.going.take();
    self.is_at();
    self.alive.comes.set(true);
  }

  /// Before macOS 27 WebKit shows a page with nothing in it for a port no one may go to, and tells of no error.
  fn is_nowhere(&self, of: Option<&WKNavigation>) -> Option<Retained<NSError>> {
    /// `WebKitErrorCannotUseRestrictedPort`.
    const PORT: isize = 103;
    let (goes, address) = self.went.take()?;
    if of != Some(&*goes) || !address.starts_with("http") || self.address() != "about:blank" {
      return None;
    }
    let there = super::asks::url(&address)?;
    // SAFETY: the name is the system's own, and holds an address.
    unsafe {
      let told =
        NSDictionary::<NSErrorUserInfoKey, AnyObject>::from_slices(&[NSURLErrorFailingURLErrorKey], &[&*there]);
      let domain = NSString::from_str("WebKitErrorDomain");
      Some(NSError::errorWithDomain_code_userInfo(&domain, PORT, Some(&told)))
    }
  }

  /// The document is there, and the scripts it was to begin with have run.
  pub(super) fn begins(self: &Rc<Self>) {
    if !self.alive.comes.replace(false) {
      return;
    }
    self.plan.of.secrets.is_left(self.plan.of.journal.mark());
    self.plan.say(PageEvent::Document);
    let was_stuck = self.alive.stuck.replace(false);
    self.plan.leaves.set(false);
    self.alive.may_resend.set(false);
    if self.alive.fallen.take().is_some() {
      self.coming.came();
      self.plan.is_open(self);
    } else if was_stuck {
      self.plan.say(PageEvent::Life(Life::Awake));
    }
  }

  pub(super) fn loaded(self: &Rc<Self>) {
    self.begins();
    let told = self.coming.told.take();
    let fallen = self.alive.fallen.get();
    if fallen.is_some() && told > 1 {
      // It was told to go elsewhere meanwhile, and is on its way there.
      return self.coming.told.set(told - 1);
    }
    self.alive.loading.set(false);
    self.alive.on_its_way.set(false);
    self.coming.asks.set(false);
    self.plan.going.take();
    match fallen {
      // It went nowhere: the app did not let it, or it was a file.
      Some(crash) if told == 1 => self.plan.lie(Life::Crashed(crash)),
      _ => self.plan.say(PageEvent::Loading(false)),
    }
  }

  /// `came` is false for a document that never was there: in its place the page says why, as any browser does.
  pub(super) fn failed(self: &Rc<Self>, why: &NSError, never_came: bool, of: Option<&WKNavigation>) {
    if self.alive.fallen.get().is_some() && self.coming.is_another(of) {
      return;
    }
    // SAFETY: the names are the system's own.
    let (of_network, address) = unsafe {
      let there = why.userInfo().objectForKey(NSURLErrorFailingURLErrorKey);
      let there = there.and_then(|there| there.downcast::<NSURL>().ok());
      (*why.domain() == *NSURLErrorDomain, address(there.as_deref()))
    };
    /// The app did not let it, or it is a file.
    const TURNED: isize = 102;
    const CANCELED: isize = -999;
    /// What a form brought is not kept, and WebKit asks next whether to send it again.
    const FORM: isize = -2000;
    if of_network && why.code() == FORM {
      return;
    }
    if self.alive.fallen.get().is_some() && never_came && of_network && why.code() == CANCELED {
      return self.is_canceled();
    }
    self.is_there(of, Err(why.localizedDescription().to_string()));
    let is_ended = if of_network {
      why.code() == CANCELED
    } else {
      why.code() == TURNED
    };
    if !never_came || is_ended || address.is_empty() {
      return self.loaded();
    }
    if self.plan.of.options.journal.network {
      let (number, now) = (
        json!("the document"),
        crate::data::seconds(std::time::SystemTime::now()),
      );
      let asked = json!({ "requestId": number, "request": { "method": "GET", "url": address }, "type": "Document",
                          "timestamp": now });
      let failed =
        json!({ "requestId": number, "errorText": why.localizedDescription().to_string(), "timestamp": now });
      self.plan.of.journal.hear("Network.requestWillBeSent", "", &asked);
      self.plan.of.journal.hear("Network.loadingFailed", "", &failed);
    }
    let why = why.localizedDescription().to_string();
    self.shows_why(&address, &why);
  }

  /// Of a form's result WebKit asks next whether to send the form again, and another load takes this one's place.
  fn is_canceled(self: &Rc<Self>) {
    let (page, goes) = (Rc::downgrade(self), self.coming.goes.borrow().clone());
    turns::after(ASKS, move || {
      if let Some(page) = page.upgrade().filter(|page| *page.coming.goes.borrow() == goes) {
        page.loaded();
      }
    });
  }

  /// In the system's own words and language.
  fn shows_why(self: &Rc<Self>, address: &str, why: &str) {
    let Some(there) = super::asks::url(address) else {
      return self.loaded();
    };
    let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;");
    let page = format!(
      "<!doctype html><meta name=color-scheme content='light dark'><title>{address}</title>\
       <body style='font:16px system-ui;max-width:36em;margin:20vh auto;padding:0 2em;overflow-wrap:anywhere'>\
       <p>{why}<p style='opacity:.6'>{address}",
      address = escape(address),
      why = escape(why),
    );
    *self.is_shown_why.borrow_mut() = Some(address.to_owned());
    // SAFETY: called on the main thread.
    unsafe {
      let request = NSURLRequest::requestWithURL(&there);
      self
        .view
        .loadSimulatedRequest_responseHTMLString(&request, &NSString::from_str(&page));
    }
  }
}
