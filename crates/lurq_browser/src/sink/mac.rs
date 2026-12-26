use std::{
  ptr::NonNull,
  sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
  },
};

use block2::RcBlock;
use lurq::{
  images::{CardFramesWay, CvPixelBufferFrames, MacosCvPixelBuffer, NativeImageData, cv_pixel_buffer_frames_drawn},
  raw_window_handle::RawWindowHandle,
};
use lurq_browser_engine::{Frame, FrameSink, Page};
use objc2::{
  MainThreadMarker,
  rc::{Retained, Weak},
  runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
  NSScreen, NSView, NSWindow, NSWindowDidChangeBackingPropertiesNotification,
  NSWindowDidChangeOcclusionStateNotification, NSWindowDidMoveNotification, NSWindowOcclusionState,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize};

use super::{Picture, ShownIn, Sink};

/// Of one size, in pixels.
pub(super) struct Frames {
  size: (u32, u32),
  frames: CvPixelBufferFrames,
}

/// The view of the app's window that lurq draws in. AppKit is asked of it on the main thread, which is lurq's; on
/// another it is what it was last.
#[derive(Clone)]
pub(crate) struct Window(Arc<Held>);

struct Held {
  number: isize,
  view: Weak<NSView>,
  /// The bits of an `f64`.
  scale: AtomicU64,
}

// SAFETY: the reference is made and let go of by the runtime, which is of any thread, and the view is asked on the main
// thread alone.
unsafe impl Send for Held {}
// SAFETY: as above.
unsafe impl Sync for Held {}

impl PartialEq for Window {
  fn eq(&self, other: &Self) -> bool {
    self.0.number == other.0.number
  }
}

impl Window {
  pub fn of(handle: RawWindowHandle) -> Option<Self> {
    let RawWindowHandle::AppKit(handle) = handle else {
      return None;
    };
    let number = handle.ns_view.as_ptr() as isize;
    // SAFETY: lurq gives the view of a window that is open.
    let view = unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }?;
    Some(Self(Arc::new(Held {
      number,
      view: Weak::from_retained(&view),
      scale: AtomicU64::new(1f64.to_bits()),
    })))
  }

  pub fn number(&self) -> isize {
    self.0.number
  }

  fn view(&self) -> Option<(Retained<NSView>, Retained<NSWindow>)> {
    MainThreadMarker::new()?;
    let view = self.0.view.load()?;
    let window = view.window()?;
    Some((view, window))
  }

  fn scale(&self) -> f64 {
    if let Some((_, window)) = self.view() {
      self
        .0
        .scale
        .store(window.backingScaleFactor().to_bits(), Ordering::Relaxed);
    }
    f64::from_bits(self.0.scale.load(Ordering::Relaxed))
  }

  /// Has the page look as its window is covered or not, is moved, or is on a screen of another scale.
  pub fn watch(&self, page: &Page) -> Watched {
    let Some((_, window)) = self.view() else {
      return Watched(Vec::new());
    };
    let page = page.clone();
    let looks = RcBlock::new(move |_: NonNull<NSNotification>| page.look());
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the names are AppKit's own, and what is called may be called on any thread.
    let watched = unsafe {
      [
        NSWindowDidChangeOcclusionStateNotification,
        NSWindowDidChangeBackingPropertiesNotification,
        NSWindowDidMoveNotification,
      ]
      .map(|name| center.addObserverForName_object_queue_usingBlock(Some(name), Some(&window), None, &looks))
    };
    Watched(watched.into())
  }
}

pub(crate) struct Watched(Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>);

// SAFETY: they are only given back, which may be done on any thread.
unsafe impl Send for Watched {}

impl Drop for Watched {
  fn drop(&mut self) {
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the center gave them.
    self
      .0
      .iter()
      .for_each(|watched| unsafe { center.removeObserver(watched.as_ref()) });
  }
}

impl Sink {
  pub fn frames_way(&self) -> Option<CardFramesWay> {
    let is_drawn = |_: &Frames| match cv_pixel_buffer_frames_drawn() {
      true => CardFramesWay::Card,
      false => CardFramesWay::Nowhere,
    };
    self.frames.lock().unwrap().as_ref().map(is_drawn)
  }
}

impl FrameSink for Sink {
  fn size(&self) -> Option<(u32, u32)> {
    let shown = self.shown_in.lock().unwrap().clone()?;
    let (_, window) = shown.window.view()?;
    // One that is covered, on another desktop or in the Dock is not seen.
    let is_seen = window.isVisible() && window.occlusionState().contains(NSWindowOcclusionState::Visible);
    let scale = shown.window.scale();
    let side = |length: f32| (f64::from(length) * scale).ceil() as u32;
    (is_seen && shown.in_view && shown.width > 0.0 && shown.height > 0.0)
      .then(|| (side(shown.width), side(shown.height)))
  }

  fn scale(&self) -> f64 {
    let window = self.shown_in.lock().unwrap().as_ref().map(|shown| shown.window.clone());
    window.map_or(1.0, |window| window.scale())
  }

  fn place(&self) -> Option<(i32, i32)> {
    let ShownIn { window, x, y, .. } = self.shown_in.lock().unwrap().clone()?;
    let (view, window) = window.view()?;
    let (x, y) = (f64::from(x), f64::from(y));
    // AppKit counts from below.
    let y = if view.isFlipped() {
      y
    } else {
      view.bounds().size.height - y
    };
    let at = view.convertRect_toView(NSRect::new(NSPoint::new(x, y), NSSize::ZERO), None);
    let at = window.convertRectToScreen(at).origin;
    let screens = NSScreen::screens(MainThreadMarker::new()?);
    let top = screens.firstObject()?.frame().size.height;
    Some((at.x.round() as i32, (top - at.y).round() as i32))
  }

  fn show(&self, frame: Frame) {
    // SAFETY: it is a pixel buffer that lives, and lurq holds it for as long as it draws from it.
    let buffer = unsafe { MacosCvPixelBuffer::retain(frame.picture.as_ptr().as_ptr().cast()) };
    let mut frames = self.frames.lock().unwrap();
    if let Some(shown) = frames.as_ref().filter(|frames| frames.size == frame.size) {
      return shown.frames.show(buffer);
    }
    let new = CvPixelBufferFrames::new();
    new.show(buffer);
    *frames = Some(Frames {
      size: frame.size,
      frames: new.clone(),
    });
    drop(frames);
    let (width, height) = frame.size;
    let scale = self.scale() as f32;
    self.picture.set(Some(Picture {
      data: NativeImageData::from_cv_pixel_buffer_frames(width, height, new).image_data(),
      sides: Some((width as f32 / scale, height as f32 / scale)),
    }));
  }
}
