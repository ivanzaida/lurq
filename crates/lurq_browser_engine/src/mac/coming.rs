//! A page that fell comes back, or is seen not to.

use std::{
  cell::{Cell, RefCell},
  rc::Rc,
};

use objc2::{rc::Retained, runtime::AnyObject};
use objc2_web_kit::WKNavigation;

use super::{
  Host, Way,
  hosted::{Hosted, leave},
  plan::Plan,
  turns,
};
use crate::{
  Life, kept,
  page::State,
  patience::{LOOK, Patience, Verdict, WaitsFor},
};

/// How a page that fell is loaded.
#[derive(Default)]
pub(super) struct Coming {
  /// How often it was told to go somewhere, and nothing came of it yet.
  pub(super) told: Cell<usize>,
  /// The process it was to be shown in may stand still for good, and the view would go on with it.
  is_lost: Cell<bool>,
  /// The server was asked for the document and has not answered.
  pub(super) asks: Cell<bool>,
  /// The last load that is to bring it back.
  pub(super) goes: RefCell<Option<Retained<WKNavigation>>>,
}

impl Coming {
  pub(super) fn came(&self) {
    self.told.set(0);
    self.is_lost.set(false);
    self.goes.take();
  }

  /// Whether another load took the place of this one, which is told of late.
  pub(super) fn is_another(&self, of: Option<&WKNavigation>) -> bool {
    let is = self
      .goes
      .borrow()
      .as_ref()
      .zip(of)
      .is_some_and(|(goes, of)| **goes != *of);
    if is {
      self.told.set(self.told.get().min(1));
    }
    is
  }
}

impl Hosted {
  fn waits_for(&self) -> WaitsFor {
    if kept::stands_still(self.id).is_some() {
      WaitsFor::App
    } else if self.coming.asks.get() {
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
    let page = Host::page(self.of.id).filter(|page| !page.coming.is_lost.get());
    self.watch(0);
    match page {
      Some(page) => page.comes(way),
      None => {
        if let Way::To(address) = way {
          *self.at.borrow_mut() = Some(address);
        }
        self.anew(None);
      }
    }
  }

  /// The same for one whose process is let go of with its view.
  pub(super) fn again(self: Rc<Self>, past: Option<Retained<AnyObject>>) {
    self.watch(0);
    self.anew(past);
  }

  /// Has it made in a new view, with where it was before, if that is to be there.
  pub(super) fn anew(self: Rc<Self>, past: Option<Retained<AnyObject>>) {
    leave(self.of.id);
    turns::next(move || {
      if Host::plan(self.of.id).is_some() && Host::page(self.of.id).is_none() {
        self.make(past);
      }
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
    if verdict == Verdict::Lost {
      if let Some(page) = Host::page(self.of.id) {
        page.coming.is_lost.set(true);
      }
      if lost < self.of.options.revive.times {
        if let Some(address) = self.going.take() {
          *self.at.borrow_mut() = Some(address);
        }
        self.watch(lost + 1);
        return self.anew(None);
      }
    }
    self.give_up();
  }

  /// The load is not stopped: a server that answers at last still has its page shown.
  fn give_up(&self) {
    if let Some(page) = Host::page(self.of.id) {
      page.coming.told.set(0);
    }
    if let Some(crash) = self.fell.get() {
      self.lie(Life::Crashed(crash));
    }
  }

  /// Stops what brings it back. It lies until the app has it loaded again.
  pub(crate) fn stop(&self) {
    if let Some(page) = Host::page(self.of.id) {
      // SAFETY: called on the main thread.
      unsafe { page.view.stopLoading() };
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
    match patience.look(Host::page(id).map_or(WaitsFor::Browser, |page| page.waits_for())) {
      Verdict::Waits => look(id, watched, lost, patience),
      verdict => plan.does_not_come(verdict, lost),
    }
  });
}
