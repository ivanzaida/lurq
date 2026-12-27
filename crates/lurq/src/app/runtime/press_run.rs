//! Which press of a run a press is: what [`MouseEvent::click_count`](crate::app::events::MouseEvent) tells.

use std::time::Duration;

use super::distance_squared;
use crate::{app::events::MouseButton, time::Instant};

struct Press {
  time: Instant,
  position: (f32, f32),
  button: MouseButton,
  count: u32,
}

#[derive(Default)]
pub(super) struct PressRun {
  last: Option<Press>,
  /// The number of a click that was held back, while it is told.
  pub(super) replaying: Option<u32>,
}

impl PressRun {
  pub(super) fn press(
    &mut self,
    now: Instant,
    position: (f32, f32),
    button: MouseButton,
    distance: f32,
    interval: Duration,
  ) {
    let before = self.last.as_ref().filter(|last| {
      last.button == button
        && now.saturating_duration_since(last.time) <= interval
        && distance_squared(last.position, position) <= distance * distance
    });
    let count = before.map_or(1, |last| last.count.saturating_add(1));
    self.last = Some(Press {
      time: now,
      position,
      button,
      count,
    });
  }

  /// The number of the last press of `button`, which its release and its click have too.
  pub(super) fn count(&self, button: MouseButton) -> u32 {
    self.replaying.unwrap_or_else(|| {
      self
        .last
        .as_ref()
        .filter(|last| last.button == button)
        .map_or(1, |last| last.count)
    })
  }
}
