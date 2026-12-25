//! The window a page is drawn in, for the capture to take it from there.
//!
//! WebKit stops a page whose window is covered or is past every screen. So one point of the window is on a screen, over
//! all else, in a corner past which there is no other screen; it takes no press. The windows of all pages are in the
//! one corner: one that is not wholly opaque covers none of those under it, and is captured as if it were.

use std::cell::{Cell, OnceCell};

use objc2::{
  DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
  rc::Retained,
  runtime::{AnyObject, NSObjectProtocol, Sel},
};
use objc2_app_kit::{
  NSAccessibility, NSBackingStoreType, NSColor, NSEvent, NSEventType, NSResponder, NSScreen, NSStatusWindowLevel,
  NSView, NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowDidBecomeKeyNotification,
  NSWindowDidResignKeyNotification, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSNotificationCenter, NSPoint, NSRect, NSSize};

use super::twice::Twice;

const OPAQUE: f64 = 0.999;

#[derive(Default)]
pub(super) struct Stands {
  /// A page believes it has the focus where its window is the key one, and the app's own window is.
  is_key: Cell<bool>,
  /// Where the page is shown: its top left corner, from that of the main screen, in points.
  place: Cell<Option<(i32, i32)>>,
  twice: OnceCell<Retained<Twice>>,
}

define_class!(
  // SAFETY: a window may be subclassed, and it is let go of on the main thread.
  #[unsafe(super(NSWindow, NSResponder))]
  #[thread_kind = MainThreadOnly]
  #[ivars = Stands]
  pub(super) struct Stage;

  unsafe impl NSObjectProtocol for Stage {}

  impl Stage {
    #[unsafe(method(isKeyWindow))]
    fn is_key(&self) -> bool {
      self.ivars().is_key.get()
    }

    #[unsafe(method(canBecomeKeyWindow))]
    fn can_be_key(&self) -> bool {
      false
    }

    #[unsafe(method(canBecomeMainWindow))]
    fn can_be_main(&self) -> bool {
      false
    }

    /// AppKit keeps windows on the screen.
    #[unsafe(method(constrainFrameRect:toScreen:))]
    fn constrained(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
      frame
    }

    /// WebKit sends a key the page did not take to the app again, which gives it to this window.
    #[unsafe(method(sendEvent:))]
    fn send_event(&self, event: &NSEvent) {
      let kind = event.r#type();
      if ![NSEventType::KeyDown, NSEventType::KeyUp].contains(&kind) {
        // SAFETY: what the window itself does with an event.
        unsafe { msg_send![super(self), sendEvent: event] }
      }
    }

    /// Else the Mac beeps.
    #[unsafe(method(noResponderFor:))]
    fn no_responder(&self, _asked: Sel) {}

    #[unsafe(method(convertRectToScreen:))]
    fn rect_to_screen(&self, rect: NSRect) -> NSRect {
      let (x, y) = self.shift();
      NSRect::new(NSPoint::new(rect.origin.x + x, rect.origin.y + y), rect.size)
    }

    #[unsafe(method(convertRectFromScreen:))]
    fn rect_from_screen(&self, rect: NSRect) -> NSRect {
      let (x, y) = self.shift();
      NSRect::new(NSPoint::new(rect.origin.x - x, rect.origin.y - y), rect.size)
    }

    #[unsafe(method(convertPointToScreen:))]
    fn point_to_screen(&self, point: NSPoint) -> NSPoint {
      let (x, y) = self.shift();
      NSPoint::new(point.x + x, point.y + y)
    }

    #[unsafe(method(convertPointFromScreen:))]
    fn point_from_screen(&self, point: NSPoint) -> NSPoint {
      let (x, y) = self.shift();
      NSPoint::new(point.x - x, point.y - y)
    }
  }
);

/// The height of the main screen, from whose lower left corner AppKit counts.
pub(super) fn main_height(mtm: MainThreadMarker) -> f64 {
  let screens = NSScreen::screens(mtm);
  screens.firstObject().map_or(0.0, |screen| screen.frame().size.height)
}

fn meets(a: NSRect, b: NSRect) -> bool {
  let past = |a: f64, long: f64, b: f64| a + long <= b;
  !(past(a.origin.x, a.size.width, b.origin.x)
    || past(b.origin.x, b.size.width, a.origin.x)
    || past(a.origin.y, a.size.height, b.origin.y)
    || past(b.origin.y, b.size.height, a.origin.y))
}

/// Where a window of the size, in points of a screen of so many pixels, has one point on that screen and none on
/// another. A corner of a screen of the scale wanted is taken, where one is free. With the point, of the window.
fn corner(screens: &[(NSRect, f64)], size: impl Fn(f64) -> NSSize, scale: f64) -> Option<(NSRect, f64, NSPoint)> {
  let free = |&(screen, of): &(NSRect, f64)| {
    let size = size(of);
    let left = [
      screen.origin.x + screen.size.width - 1.0,
      screen.origin.x + 1.0 - size.width,
    ];
    let low = [
      screen.origin.y + 1.0 - size.height,
      screen.origin.y + screen.size.height - 1.0,
    ];
    let corners = left
      .into_iter()
      .flat_map(|x| low.map(|y| NSRect::new(NSPoint::new(x, y), size)));
    let mut corners = corners.filter(|window| screens.iter().filter(|(other, _)| meets(*window, *other)).count() == 1);
    corners.next().map(|window| {
      let past = |screen: f64, window: f64| (screen - window).max(0.0);
      let at = NSPoint::new(
        past(screen.origin.x, window.origin.x),
        past(screen.origin.y, window.origin.y),
      );
      (window, of, at)
    })
  };
  let mut fit = screens.iter().filter(|(_, of)| *of == scale).chain(screens);
  fit.find_map(free)
}

impl Stage {
  pub(super) fn new(mtm: MainThreadMarker, [red, green, blue]: [u8; 3]) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(Stands::default());
    // SAFETY: the window's own initializer, and the window is not let go of as it closes.
    let stage: Retained<Self> = unsafe {
      msg_send![super(this), initWithContentRect: NSRect::default(), styleMask: NSWindowStyleMask::Borderless,
        backing: NSBackingStoreType::Buffered, defer: false]
    };
    // SAFETY: it is held by the page.
    unsafe { stage.setReleasedWhenClosed(false) };
    let side = |side: u8| f64::from(side) / 255.0;
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(side(red), side(green), side(blue), 1.0);
    stage.setBackgroundColor(Some(&color));
    stage.setOpaque(false);
    stage.setAlphaValue(OPAQUE);
    stage.setHasShadow(false);
    stage.setIgnoresMouseEvents(true);
    stage.setLevel(NSStatusWindowLevel);
    stage.setAnimationBehavior(NSWindowAnimationBehavior::None);
    stage.setCollectionBehavior(
      NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::IgnoresCycle
        | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    // An app that is hidden may have an agent at work in its pages.
    stage.setCanHide(false);
    stage.setExcludedFromWindowsMenu(true);
    // A page is told of in the app's window (`spoken.rs`), and not in this one.
    stage.setAccessibilityElement(false);
    stage.setAccessibilityHidden(true);
    // SAFETY: there are none.
    unsafe { stage.setAccessibilityChildren(Some(&NSArray::new())) };
    stage
  }

  /// Takes the size, in pixels, or a point more where it is not whole. Gives the pixels of a point.
  pub(super) fn lay(&self, (width, height): (u32, u32), scale: f64) -> f64 {
    let screens = NSScreen::screens(self.mtm());
    let screens: Vec<_> = screens
      .iter()
      .map(|screen| (screen.frame(), screen.backingScaleFactor()))
      .collect();
    let points = |of: f64| NSSize::new((f64::from(width) / of).ceil(), (f64::from(height) / of).ceil());
    match corner(&screens, points, scale) {
      Some((window, of, at)) => {
        if self.frame() != window {
          self.setFrame_display(window, true);
        }
        self.twice().is_on_a_screen_at(at);
        of
      }
      None => self.backingScaleFactor(),
    }
  }

  pub(super) fn show(&self, is_shown: bool) {
    if is_shown {
      self.orderFrontRegardless();
    } else {
      self.orderOut(None);
    }
  }

  fn twice(&self) -> &Twice {
    self.ivars().twice.get_or_init(|| {
      let twice = Twice::new(self.mtm());
      self.setContentView(Some(&twice));
      twice
    })
  }

  /// Has the system give its capture a frame, though the page did not change.
  pub(super) fn is_drawn_again(&self) {
    self.twice().changes();
  }

  pub(super) fn has(&self, view: Option<&NSView>) {
    self.twice().has(view);
    if let Some(view) = view {
      self.makeFirstResponder(Some(view));
    }
  }

  pub(super) fn has_focus(&self, has: bool) {
    if self.ivars().is_key.replace(has) == has {
      return;
    }
    // SAFETY: the names are AppKit's own.
    let told = unsafe {
      match has {
        true => NSWindowDidBecomeKeyNotification,
        false => NSWindowDidResignKeyNotification,
      }
    };
    let of: &AnyObject = self;
    // SAFETY: the notification is of a window, and is told by one.
    unsafe { NSNotificationCenter::defaultCenter().postNotificationName_object(told, Some(of)) };
  }

  /// Where the page is shown, for what it is told of the screen.
  pub(super) fn stands(&self, place: Option<(i32, i32)>) {
    self.ivars().place.set(place);
  }

  /// Of the page's place from the window's own.
  fn shift(&self) -> (f64, f64) {
    let own = self.frame();
    match self.ivars().place.get() {
      Some((x, y)) => (f64::from(x), main_height(self.mtm()) - f64::from(y) - own.size.height),
      None => (own.origin.x, own.origin.y),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn screen(x: f64, y: f64, width: f64, height: f64, scale: f64) -> (NSRect, f64) {
    (NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)), scale)
  }

  #[test]
  fn a_window_is_in_a_corner_with_no_screen_past_it() {
    let size = |of: f64| NSSize::new(2000.0 / of, 1000.0 / of);
    let main = screen(0.0, 0.0, 1800.0, 1169.0, 2.0);
    let (window, of, at) = corner(&[main], size, 2.0).unwrap();
    assert_eq!((window.origin.x, window.origin.y, of), (1799.0, -499.0, 2.0));
    assert_eq!((at.x, at.y), (0.0, 499.0));
    // Another at its right, as low and higher: neither corner on that side is free.
    let right = screen(1800.0, 0.0, 1920.0, 1200.0, 1.0);
    let (window, of, at) = corner(&[main, right], size, 2.0).unwrap();
    assert_eq!((window.origin.x, window.origin.y, of), (-999.0, -499.0, 2.0));
    assert_eq!((at.x, at.y), (999.0, 499.0));
    let (window, of, _) = corner(&[main, right], size, 1.0).unwrap();
    assert_eq!((window.origin.x, of), (3719.0, 1.0));
    // No screen has such a scale.
    assert!(corner(&[main, right], size, 1.5).is_some() && corner(&[], size, 1.0).is_none());
  }
}
