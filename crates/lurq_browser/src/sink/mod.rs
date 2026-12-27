//! Where a page is seen, and its frames as lurq draws them.

use std::sync::{
  Mutex,
  atomic::{AtomicU64, Ordering},
};

use lurq::{app::component::DevtoolsInspectable, core::Signal, images::ImageData};

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod sys;
#[cfg(windows)]
#[path = "win.rs"]
mod sys;

pub(crate) use sys::{Watched, Window};

/// The window, and the box in it in logical pixels.
#[derive(Clone)]
pub(crate) struct ShownIn {
  /// The view that shows it: the last of them, where there are more.
  pub by: ViewId,
  pub window: Window,
  pub x: f32,
  pub y: f32,
  pub width: f32,
  pub height: f32,
  /// Whether any of it is in the window, and not scrolled away.
  pub in_view: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ViewId(u64);

impl ViewId {
  pub fn new() -> Self {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    Self(NEXT.fetch_add(1, Ordering::Relaxed))
  }
}

/// What lurq draws the page's frames from.
#[derive(Clone)]
pub(crate) struct Picture {
  pub data: ImageData,
  /// In logical pixels, where it is not as large as the page's box.
  pub sides: Option<(f32, f32)>,
}

impl DevtoolsInspectable for Picture {}

pub(crate) struct Sink {
  pub shown_in: Mutex<Option<ShownIn>>,
  frames: Mutex<Option<sys::Frames>>,
  pub picture: Signal<Option<Picture>>,
}

impl Sink {
  pub fn new() -> Self {
    Self {
      shown_in: Mutex::default(),
      frames: Mutex::default(),
      picture: Signal::new(None),
    }
  }

  pub fn is_in_a_view(&self) -> bool {
    self.shown_in.lock().unwrap().is_some()
  }
}
