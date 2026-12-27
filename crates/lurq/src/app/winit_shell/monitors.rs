//! The monitors winit tells of, as the app is told of them, and the place of a window made at a remembered one.

use winit::{
  dpi::{PhysicalPosition, Position},
  event_loop::ActiveEventLoop,
  monitor::MonitorHandle,
  window::{Window, WindowAttributes},
};

use crate::app::window::{Monitor, monitors::kept_on_screen};

fn told(monitors: impl Iterator<Item = MonitorHandle>, primary: Option<MonitorHandle>) -> Vec<Monitor> {
  monitors
    .map(|monitor| Monitor {
      name: monitor.name(),
      x: monitor.position().x,
      y: monitor.position().y,
      width: monitor.size().width,
      height: monitor.size().height,
      scale_factor: monitor.scale_factor() as f32,
      is_primary: primary.as_ref() == Some(&monitor),
    })
    .collect()
}

pub(super) fn of(window: &Window) -> Vec<Monitor> {
  told(window.available_monitors(), window.primary_monitor())
}

/// `attrs` with their position moved to where the window can be seen and taken.
pub(super) fn keep_on_screen(attrs: WindowAttributes, event_loop: &ActiveEventLoop) -> WindowAttributes {
  let Some(Position::Physical(position)) = attrs.position else {
    return attrs;
  };
  let monitors = told(event_loop.available_monitors(), event_loop.primary_monitor());
  let size = attrs
    .inner_size
    .map_or((800.0, 600.0), |size| size.to_logical::<f32>(1.0).into());
  let (x, y) = kept_on_screen((position.x, position.y), size, &monitors);
  attrs.with_position(PhysicalPosition::new(x, y))
}
