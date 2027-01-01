//! Whether a form led to the page: loaded again as it is, WebView2 sends that form once more, with no word to anyone.

use std::{cell::Cell, rc::Rc};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{BOOL, Interface, Result, w};

use super::{Host, hosted::Hosted, turns};
use crate::{Request, kept};

#[derive(Default)]
pub(super) struct Form {
  /// The last load that sent one, and whether the server then led it on, with the form or without.
  sent: Cell<Option<(u64, bool)>>,
  /// The same of the load that brought the document the page is at, where that sent one.
  led_here: Cell<Option<bool>>,
  came_by: Cell<u64>,
  /// The app loads the page again, and is asked if that sends a form.
  pub(super) asks: Cell<bool>,
}

impl Form {
  /// The document of a load is there.
  pub(super) fn arrives(&self, load: u64) {
    let sent = self.sent.get().filter(|(of, _)| *of == load);
    self.led_here.set(sent.map(|(_, is_led)| is_led));
    self.came_by.set(load);
  }
}

impl Hosted {
  /// A load begins, or the server leads it on. False for one that waits for the app.
  ///
  /// The browser's history does not tell of a form: it says `reload` of one that was sent again. Nor do the headers of
  /// a load that is led on, which are those it set out with, whether the form goes on (307, 308) or not (301, 302,
  /// 303). Those of a load begun again are right.
  pub(super) fn may_send(self: &Rc<Self>, load: u64, going: &ICoreWebView2NavigationStartingEventArgs) -> Result<bool> {
    let form = &self.alive.form;
    let (mut sends, mut is_led) = <(BOOL, BOOL)>::default();
    unsafe {
      going.RequestHeaders()?.Contains(w!("Content-Type"), &mut sends)?;
      going.IsRedirected(&mut is_led)?;
      let asks = is_reload(going) && form.asks.take();
      if !sends.as_bool() {
        return Ok(true);
      }
      if asks {
        going.SetCancel(true)?;
        form.led_here.set(Some(false));
        let page = Rc::downgrade(self);
        turns::next(move || {
          if let Some(page) = page.upgrade().filter(|page| page.alive.fallen.get().is_none())
            && let Some(address) = page.form()
          {
            page.asks_to_send(address);
          }
        });
        return Ok(false);
      }
    }
    form.sent.set(Some((load, is_led.as_bool())));
    Ok(true)
  }

  /// The address of what a form led to, where the page loaded again may send that form again.
  pub(super) fn form(&self) -> Option<String> {
    let form = &self.alive.form;
    match self.plan.at.borrow().clone() {
      // The first load of a window is begun again, and is not there yet.
      None => self.plan.going.borrow().clone().filter(|_| form.sent.get().is_some()),
      at => at.filter(|_| form.led_here.get().is_some()),
    }
  }

  /// Loads again what a form led to, once the app was asked where that sends the form. Whether it goes anywhere.
  pub(super) fn sends_again(&self, address: String) -> bool {
    let form = &self.alive.form;
    if self.plan.at.borrow().is_none() || form.led_here.get() != Some(true) {
      return self.asks_to_send(address);
    }
    form.asks.set(true);
    self.free();
    unsafe { self.view.Reload() }.is_ok()
  }

  /// WebView2 would send it with no word to anyone. Whether the app is asked.
  fn asks_to_send(&self, address: String) -> bool {
    let (id, came_by) = (self.id, self.alive.form.came_by.get());
    let reply = kept::reply(id, move |allowed: Option<()>| {
      let is_there = |page: &Rc<Self>| page.alive.form.came_by.get() == came_by && page.alive.fallen.get().is_none();
      if let Some(page) = allowed.and_then(|()| Host::page(id)).filter(is_there) {
        page.free();
        let _ = unsafe { page.view.Reload() };
      }
    });
    let Ok(reply) = reply else { return false };
    kept::asker(&self.plan.of.options.on_request)(Request::Resend { address, reply });
    true
  }
}

/// True too where the browser is too old to say.
fn is_reload(going: &ICoreWebView2NavigationStartingEventArgs) -> bool {
  let mut kind = COREWEBVIEW2_NAVIGATION_KIND_RELOAD;
  if let Ok(going) = going.cast::<ICoreWebView2NavigationStartingEventArgs3>() {
    let _ = unsafe { going.NavigationKind(&mut kind) };
  }
  kind == COREWEBVIEW2_NAVIGATION_KIND_RELOAD
}
