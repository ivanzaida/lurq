use std::os::windows::io::IntoRawHandle;

use lurq::{
  images::{CardFrame, CardFrames, CardFramesWay, CardSurface, NativeImageData, card_frames_adapter},
  raw_window_handle::RawWindowHandle,
};
use lurq_browser_engine::{Frame, FrameSink, Page};
use windows::Win32::{
  Foundation::{HWND, POINT},
  Graphics::{
    Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    Gdi::ClientToScreen,
  },
  UI::{
    HiDpi::GetDpiForWindow,
    WindowsAndMessaging::{IsIconic, IsWindowVisible},
  },
};

use super::{Picture, ShownIn, Sink};

pub(super) type Frames = CardFrames;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Window(isize);

/// Windows tells of a window by itself: the engine hears it.
pub(crate) struct Watched;

impl Window {
  pub fn of(handle: RawWindowHandle) -> Option<Self> {
    match handle {
      RawWindowHandle::Win32(handle) => Some(Self(handle.hwnd.get())),
      _ => None,
    }
  }

  pub fn number(&self) -> isize {
    self.0
  }

  pub fn watch(&self, _page: &Page) -> Watched {
    Watched
  }
}

impl Sink {
  pub fn frames_way(&self) -> Option<CardFramesWay> {
    self.frames.lock().unwrap().as_ref()?.way()
  }
}

fn is_on_a_screen(window: isize) -> bool {
  let window = HWND(window as _);
  let mut cloaked = 0u32;
  unsafe {
    // Windows cloaks what is on another desktop.
    let _ = DwmGetWindowAttribute(
      window,
      DWMWA_CLOAKED,
      (&raw mut cloaked).cast(),
      size_of::<u32>() as u32,
    );
    IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() && cloaked == 0
  }
}

impl FrameSink for Sink {
  fn size(&self) -> Option<(u32, u32)> {
    let shown = self.shown_in.lock().unwrap().clone()?;
    let scale = self.scale();
    let side = |length: f32| (f64::from(length) * scale).ceil() as u32;
    let is_seen = shown.in_view && shown.width > 0.0 && shown.height > 0.0 && is_on_a_screen(shown.window.0);
    is_seen.then(|| (side(shown.width), side(shown.height)))
  }

  fn scale(&self) -> f64 {
    let window = self.shown_in.lock().unwrap().as_ref().map_or(0, |shown| shown.window.0);
    match unsafe { GetDpiForWindow(HWND(window as _)) } {
      0 => 1.0,
      dpi => f64::from(dpi) / 96.0,
    }
  }

  fn adapter(&self) -> Option<(u32, i32)> {
    card_frames_adapter()
  }

  fn place(&self) -> Option<(i32, i32)> {
    let ShownIn { window, x, y, .. } = self.shown_in.lock().unwrap().clone()?;
    let scale = self.scale();
    let side = |length: f32| (f64::from(length) * scale).round() as i32;
    let mut at = POINT { x: side(x), y: side(y) };
    unsafe { ClientToScreen(HWND(window.0 as _), &mut at) }
      .as_bool()
      .then_some((at.x, at.y))
  }

  fn show(&self, frame: Frame) {
    let shown = CardFrame::of(frame.texture).ready_at(frame.ready).lease(frame.lease);
    let mut frames = self.frames.lock().unwrap();
    let Some(given) = frame.textures else {
      if let Some(frames) = &*frames {
        frames.show(shown);
      }
      return;
    };
    let surfaces = given
      .textures
      .into_iter()
      .map(|handle| CardSurface::Rgba(handle.into_raw_handle() as isize))
      .collect();
    // SAFETY: the handles are of shared textures of one size and of a fence, and are given away.
    let new = unsafe { CardFrames::with_fence(surfaces, given.fence.into_raw_handle() as isize) };
    new.show(shown);
    *frames = Some(new.clone());
    drop(frames);
    let (width, height) = frame.size;
    self.picture.set(Some(Picture {
      data: NativeImageData::from_card_frames(width, height, new).image_data(),
      sides: None,
    }));
  }
}
