use std::ptr::NonNull;

use dispatch2::DispatchQueue;
use lurq::{
  app::{App, Tree},
  raw_window_handle::{
    AppKitWindowHandle, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, WindowHandle,
  },
};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
  NSAccessibility, NSBackingStoreType, NSScreen, NSStatusWindowLevel, NSView, NSWindow, NSWindowCollectionBehavior,
  NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_web_kit::WKWebView;

/// What the main thread alone may have, handed to it and back while the test waits.
struct Handed<T>(T);

unsafe impl<T> Send for Handed<T> {}

fn on_main<T: Send>(work: impl FnOnce(MainThreadMarker) -> T) -> T {
  let (mut done, work) = (None, Handed(work));
  DispatchQueue::main().exec_sync(|| {
    let work = work;
    done = Some((work.0)(MainThreadMarker::new().unwrap()));
  });
  done.unwrap()
}

/// What a window may be for its page to be unseen. The system says the same of one past every screen, which these are
/// moved to, as of one covered or on another desktop.
pub const UNSEEN: [&str; 2] = ["hidden", "covered"];

const SIZE: NSSize = NSSize::new(1280.0, 760.0);

fn corner(mtm: MainThreadMarker) -> NSPoint {
  let screen = NSScreen::screens(mtm).firstObject().unwrap().frame();
  NSPoint::new(screen.size.width - 1.0, 1.0 - SIZE.height)
}

/// All but a point of it past the screen, and never with the focus. Of a window wholly past it the system says that it
/// is covered.
pub struct Away {
  window: usize,
  view: usize,
}

impl Away {
  pub fn new() -> Self {
    on_main(|mtm| {
      let (style, store) = (NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered);
      let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
          NSWindow::alloc(mtm),
          NSRect::new(corner(mtm), SIZE),
          style,
          store,
          false,
        )
      };
      unsafe { window.setReleasedWhenClosed(false) };
      window.setAlphaValue(0.01);
      window.setIgnoresMouseEvents(true);
      window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces);
      // Else a person's own window may cover the point.
      window.setLevel(NSStatusWindowLevel);
      window.orderFrontRegardless();
      let view = Retained::as_ptr(&window.contentView().unwrap()) as usize;
      Self {
        window: Retained::into_raw(window) as usize,
        view,
      }
    })
  }

  /// How many pages what reads the screen finds in the window, each of which says that it is there.
  pub fn pages_told(&self) -> usize {
    on_main(|_| {
      let view = unsafe { &*(self.view as *const NSView) };
      let parts = view
        .accessibilityChildren()
        .map_or_else(Vec::new, |parts| parts.to_vec());
      let pages = parts.iter().filter_map(|part| part.downcast_ref::<WKWebView>());
      let within = pages.filter_map(|page| page.accessibilityParent());
      within
        .filter(|of| std::ptr::addr_eq(Retained::as_ptr(of), view))
        .count()
    })
  }

  pub fn is_unseen(&self, how: &str, is: bool) {
    on_main(|mtm| {
      let window = unsafe { &*(self.window as *const NSWindow) };
      match (how, is) {
        ("hidden", true) => window.orderOut(None),
        ("covered", true) => window.setFrameOrigin(NSPoint::new(-30000.0, -30000.0)),
        _ => {
          window.setFrameOrigin(corner(mtm));
          window.orderFrontRegardless();
        }
      }
    });
  }
}

impl Drop for Away {
  fn drop(&mut self) {
    on_main(|_| unsafe { Retained::from_raw(self.window as *mut NSWindow).unwrap().close() });
  }
}

impl HasWindowHandle for Away {
  fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
    let handle = AppKitWindowHandle::new(NonNull::new(self.view as *mut _).unwrap());
    // SAFETY: the window lives as long as this.
    Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(handle)) })
  }
}

impl HasDisplayHandle for Away {
  fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
    Ok(DisplayHandle::appkit())
  }
}

/// On the main thread, as an app's window does it.
pub fn pass(tree: &mut Tree, app: &mut App, window: &Away) {
  on_main(|_| tree.pass(app, window));
}
