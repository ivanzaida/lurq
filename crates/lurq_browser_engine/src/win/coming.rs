//! A page that fell comes back, or is seen not to.

use std::{
  cell::{Cell, RefCell},
  rc::Rc,
};

use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

use super::{
  Host,
  hosted::{Hosted, leave},
  plan::{Plan, Way},
  sessions::{call, hear},
  turns, when_started,
};
use crate::{
  Life, kept,
  page::State,
  patience::{LOOK, Patience, Verdict, WaitsFor},
};

/// How a page that fell is loaded.
#[derive(Default)]
pub(super) struct Coming {
  /// How many of the loads it was told of have not begun.
  pub(super) told: Cell<usize>,
  /// The last that began, by the browser's number.
  by: Cell<Option<u64>>,
  /// The process it was to be shown in may stand still for good, and the view would go on with it.
  is_lost: Cell<bool>,
  /// Whether the page was sent anywhere in its view.
  pub(super) went: Cell<bool>,
  is_heard: Cell<bool>,
  /// The app has the browser tell of requests, and keep what they brought: that is left as it is.
  is_told: Cell<bool>,
  /// The request for the document that the server has not answered.
  asks: Rc<RefCell<Option<String>>>,
}

impl Coming {
  pub(super) fn came(&self) {
    self.told.set(0);
    self.is_lost.set(false);
  }

  /// One led on by the server begins again, with the number it had.
  pub(super) fn begins(&self, load: u64) {
    if self.by.replace(Some(load)) != Some(load) {
      self.told.set(self.told.get().saturating_sub(1));
    }
  }

  /// The browser says of a load that it ended when another may be on its way.
  pub(super) fn is_another(&self, load: u64) -> bool {
    self.told.get() > 0 || self.by.get() != Some(load)
  }

  /// The load that is on its way, and no other was asked for.
  pub(super) fn begun(&self) -> Option<u64> {
    self.by.get().filter(|_| self.told.get() == 0)
  }

  pub(super) fn is_left(&self) {
    self.told.set(0);
    self.by.set(None);
  }

  /// In a view it went nowhere in there is nothing to load again.
  pub(super) fn falls(&self) {
    self.is_left();
    if !self.went.get() {
      self.is_lost.set(true);
    }
  }

  /// The app calls the protocol by itself.
  pub(super) fn app_calls(&self, method: &str) {
    match method {
      "Network.enable" => self.is_told.set(true),
      "Network.disable" => self.is_told.set(false),
      _ => {}
    }
  }

  /// Has the browser tell what a load waits for. `is_told` where the journal has it do so already.
  pub(super) fn hear(&self, view: &ICoreWebView2, is_told: bool) {
    self.asks.take();
    if !self.is_heard.replace(true) {
      let asks = Rc::clone(&self.asks);
      let _ = hear(view, "Network.requestWillBeSent", move |_, session, said| {
        let address = said["request"]["url"].as_str().unwrap_or_default();
        // What is of no server is told of too.
        if session.is_empty() && said["type"] == "Document" && address.starts_with("http") {
          asks.replace(said["requestId"].as_str().map(str::to_owned));
        }
      });
      for answered in ["Network.responseReceived", "Network.loadingFailed"] {
        let asks = Rc::clone(&self.asks);
        let _ = hear(view, answered, move |_, _, said: Value| {
          asks.borrow_mut().take_if(|asked| said["requestId"] == **asked);
        });
      }
    }
    if !is_told && !self.is_told.get() {
      let little = json!({ "maxTotalBufferSize": 0, "maxResourceBufferSize": 0 });
      call(view, "", "Network.enable", &little, |_| {});
    }
  }
}

impl Hosted {
  fn waits_for(&self) -> WaitsFor {
    if kept::stands_still(self.id).is_some() {
      WaitsFor::App
    } else if self.coming.asks.borrow().is_some() {
      WaitsFor::Server
    } else {
      WaitsFor::Browser
    }
  }
}

impl Plan {
  pub(super) fn comes_back(&self) -> bool {
    matches!(*self.of.state.lock().unwrap(), State::Coming(_))
  }

  /// Brings the page back: in its own view, where that is of use, and else in a new one.
  pub(crate) fn revive(self: Rc<Self>, way: Way) {
    let page = Host::page(self.of.id).filter(|page| !page.is_closing() && !page.coming.is_lost.get());
    self.watch(0);
    match page {
      Some(page) => page.come(way),
      None => {
        if let Way::To(address) = way {
          *self.at.borrow_mut() = Some(address);
        }
        self.anew();
      }
    }
  }

  /// Has it made in a new view, unless one is on its way.
  fn anew(self: Rc<Self>) {
    if self.is_on_its_way.replace(true) {
      return;
    }
    leave(self.of.id, move || {
      Host::begin_again();
      when_started(Box::new(move || self.make()));
    });
  }

  /// Sees that the page comes, after so many loads of it were `lost`.
  fn watch(&self, lost: usize) {
    self.watched.set(self.watched.get() + 1);
    if self.comes_back() {
      look(self.of.id, self.watched.get(), lost, Patience::default());
    }
  }

  fn does_not_come(self: Rc<Self>, verdict: Verdict, lost: usize) {
    let page = Host::page(self.of.id);
    if verdict == Verdict::Lost {
      if let Some(page) = &page {
        page.coming.is_lost.set(true);
      }
      if lost < self.of.options.revive.times {
        if let Some(address) = self.going.take() {
          *self.at.borrow_mut() = Some(address);
        }
        self.watch(lost + 1);
        return self.anew();
      }
    }
    self.give_up();
  }

  /// The load is not stopped: a server that answers at last still has its page shown.
  fn give_up(&self) {
    if let Some(page) = Host::page(self.of.id) {
      page.coming.is_left();
    }
    if let Some(crash) = self.fell.get() {
      self.lie(Life::Crashed(crash));
    }
  }

  /// Stops what brings it back. It lies until the app has it loaded again.
  pub(crate) fn stop(&self) {
    if let Some(page) = Host::page(self.of.id) {
      let _ = unsafe { page.view.Stop() };
    }
    if self.comes_back() {
      self.give_up();
    }
  }
}

fn look(id: u64, watched: u64, lost: usize, mut patience: Patience) {
  turns::after(LOOK, move || {
    let Some(plan) = Host::plan(id).filter(|plan| plan.watched.get() == watched && plan.comes_back()) else {
      return;
    };
    let page = Host::page(id).filter(|page| !page.is_closing());
    match patience.look(page.map_or(WaitsFor::Browser, |page| page.waits_for())) {
      Verdict::Waits => look(id, watched, lost, patience),
      verdict => plan.does_not_come(verdict, lost),
    }
  });
}
