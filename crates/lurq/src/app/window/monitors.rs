//! The monitors of the desktop, and a window's remembered place among them.

/// A monitor of the desktop, in the physical pixels a window's position is told in: the main one's top left corner is
/// 0, 0.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Monitor {
  /// The system's name of it, where it has one.
  pub name: Option<String>,
  pub x: i32,
  pub y: i32,
  pub width: u32,
  pub height: u32,
  pub scale_factor: f32,
  /// Whether it is the main one. No monitor is where the system tells of none (Wayland).
  pub is_primary: bool,
}

/// The strip along a window's top it is taken by, and how much of it is to be seen, in logical pixels.
const GRIP_HEIGHT: f32 = 32.0;
const GRIP_SEEN: (f32, f32) = (64.0, 16.0);

impl Monitor {
  /// How far `x`, `y` is from the monitor, squared; 0 on it.
  fn distance(&self, x: i64, y: i64) -> i64 {
    let past = |at: i64, start: i32, size: u32| {
      let (start, end) = (i64::from(start), i64::from(start) + i64::from(size));
      (start - at).max(at - end).max(0)
    };
    past(x, self.x, self.width).pow(2) + past(y, self.y, self.height).pow(2)
  }

  fn shows_grip_of(&self, (x, y): (i32, i32), width: f32) -> bool {
    let seen = |start: i32, size: f32, from: i32, monitor: u32| {
      let end = (start as f32 + size).min(from as f32 + monitor as f32);
      end - (start.max(from)) as f32
    };
    let scale = self.scale_factor;
    seen(x, width * scale, self.x, self.width) >= (GRIP_SEEN.0 * scale).min(width * scale)
      && seen(y, GRIP_HEIGHT * scale, self.y, self.height) >= GRIP_SEEN.1 * scale
  }
}

/// Where a window of `size` (logical) remembered at `position` is put: there, where a person can take it by its top on
/// one of `monitors`, and whole on the nearest of them otherwise.
#[cfg_attr(not(feature = "winit"), allow(dead_code))]
pub(crate) fn kept_on_screen(position: (i32, i32), size: (f32, f32), monitors: &[Monitor]) -> (i32, i32) {
  if monitors.iter().any(|monitor| monitor.shows_grip_of(position, size.0)) {
    return position;
  }
  let physical = |monitor: &Monitor| {
    (
      (size.0 * monitor.scale_factor).round() as i32,
      (size.1 * monitor.scale_factor).round() as i32,
    )
  };
  let nearest = monitors.iter().min_by_key(|monitor| {
    let (width, height) = physical(monitor);
    monitor.distance(
      i64::from(position.0) + i64::from(width / 2),
      i64::from(position.1) + i64::from(height / 2),
    )
  });
  let Some(monitor) = nearest else {
    return position;
  };
  let (width, height) = physical(monitor);
  let within = |at: i32, start: i32, room: u32, size: i32| {
    let last = start
      .saturating_add(i32::try_from(room).unwrap_or(i32::MAX))
      .saturating_sub(size);
    at.min(last).max(start)
  };
  (
    within(position.0, monitor.x, monitor.width, width),
    within(position.1, monitor.y, monitor.height, height),
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  fn monitor(x: i32, y: i32, width: u32, height: u32, scale_factor: f32) -> Monitor {
    Monitor {
      name: None,
      x,
      y,
      width,
      height,
      scale_factor,
      is_primary: (x, y) == (0, 0),
    }
  }

  const SIZE: (f32, f32) = (800.0, 600.0);

  #[test]
  fn a_window_a_person_can_take_stays_where_it_was() {
    let desk = [monitor(0, 0, 1920, 1080, 1.0), monitor(1920, 0, 2560, 1440, 1.0)];
    for position in [
      (100, 100),
      (2500, 200),
      // Over the edge between the two, over the left edge, low at the bottom, and a maximized one's frame.
      (1700, 100),
      (-700, 50),
      (300, 1050),
      (-8, -8),
    ] {
      assert_eq!(kept_on_screen(position, SIZE, &desk), position);
    }
  }

  #[test]
  fn a_window_of_a_monitor_that_is_gone_goes_whole_onto_the_nearest() {
    let desk = [monitor(0, 0, 1920, 1080, 1.0)];
    assert_eq!(kept_on_screen((2500, 200), SIZE, &desk), (1120, 200));
    assert_eq!(kept_on_screen((-3000, 2000), SIZE, &desk), (0, 480));
    // Its title bar over the top, which leaves nothing to take it by.
    assert_eq!(kept_on_screen((300, -400), SIZE, &desk), (300, 0));
    let two = [monitor(0, 0, 1920, 1080, 1.0), monitor(0, 1080, 1920, 1080, 1.0)];
    assert_eq!(kept_on_screen((2500, 1500), SIZE, &two), (1120, 1500));
  }

  #[test]
  fn a_window_is_as_large_as_the_monitor_scales_it() {
    let desk = [monitor(0, 0, 3840, 2160, 1.5)];
    assert_eq!(kept_on_screen((5000, 5000), SIZE, &desk), (2640, 1260));
    // Larger than the monitor: from its top left corner.
    assert_eq!(kept_on_screen((5000, 5000), (4000.0, 3000.0), &desk), (0, 0));
  }

  #[test]
  fn with_no_monitor_told_of_the_position_stays() {
    assert_eq!(kept_on_screen((5000, 5000), SIZE, &[]), (5000, 5000));
  }
}
