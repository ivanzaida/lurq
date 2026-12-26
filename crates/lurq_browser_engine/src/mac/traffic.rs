//! What a page asks of the network, and how often its document changes.

use std::{cell::RefCell, collections::HashSet};

use serde_json::Value;

use super::{hosted::Hosted, world};
use crate::settling::{STIRS, Sent};

/// The requests of the page's own scripts under way, each of a frame by its number.
#[derive(Default)]
pub(crate) struct Traffic(RefCell<HashSet<Sent>>);

impl Traffic {
  pub(super) fn hear(&self, event: &str, frame: &str, said: &Value) {
    let number = said["requestId"].as_str().unwrap_or_default();
    // What the browser tells of is over by then.
    if number.starts_with("own") {
      return;
    }
    let sent = (frame.to_owned(), number.to_owned());
    match event {
      "Network.requestWillBeSent" => drop(self.0.borrow_mut().insert(sent)),
      "Network.loadingFinished" | "Network.loadingFailed" => drop(self.0.borrow_mut().remove(&sent)),
      _ => {}
    }
  }

  /// The document of a frame went, and with it what it asked for.
  pub(super) fn is_gone(&self, frame: &str) {
    self.0.borrow_mut().retain(|(of, _)| of != frame);
  }

  pub(super) fn clear(&self) {
    self.0.borrow_mut().clear();
  }
}

impl Hosted {
  /// The requests that are none of what is done next.
  pub(crate) fn watch(&self) -> HashSet<Sent> {
    self.traffic.0.borrow().clone()
  }

  pub(crate) fn sends_since(&self, before: &HashSet<Sent>) -> bool {
    self.traffic.0.borrow().iter().any(|sent| !before.contains(sent))
  }

  /// Which document it is with how often it changed, and whether it is all there.
  pub(crate) fn stirs(&self, answered: impl FnOnce(Option<(String, bool)>) + 'static) {
    world::ask(&self.view, None, STIRS, move |said| {
      let said = said.unwrap_or_default();
      answered(said[0].as_str().map(str::to_owned).zip(said[1].as_bool()));
    });
  }
}
