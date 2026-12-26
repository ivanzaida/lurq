use std::num::NonZeroIsize;

use lurq::{
  app::{App, Tree},
  raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
  },
};
use windows::{
  Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
    UI::WindowsAndMessaging::{
      CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
      WS_EX_TOOLWINDOW, WS_POPUP,
    },
  },
  core::w,
};

/// What a window may be for its page to be unseen.
pub const UNSEEN: [&str; 3] = ["minimized", "hidden", "on another desktop"];

/// Past every monitor, and never with the focus.
pub struct Away(pub HWND);

impl Away {
  pub fn new() -> Self {
    let styles = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let window = unsafe {
      CreateWindowExW(
        styles,
        w!("STATIC"),
        None,
        WS_POPUP,
        30000,
        30000,
        1280,
        760,
        None,
        None,
        None,
        None,
      )
    };
    let window = Self(window.unwrap());
    let _ = unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
    window
  }

  pub fn is_unseen(&self, how: &str, is: bool) {
    if how == "on another desktop" {
      let cloak = i32::from(is);
      return unsafe { DwmSetWindowAttribute(self.0, DWMWA_CLOAK, (&raw const cloak).cast(), 4) }.unwrap();
    }
    let show = match (is, how) {
      (false, _) => SW_SHOWNOACTIVATE,
      (true, "minimized") => SW_SHOWMINNOACTIVE,
      _ => SW_HIDE,
    };
    let _ = unsafe { ShowWindow(self.0, show) };
  }
}

impl Drop for Away {
  fn drop(&mut self) {
    let _ = unsafe { DestroyWindow(self.0) };
  }
}

impl HasWindowHandle for Away {
  fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
    let handle = Win32WindowHandle::new(NonZeroIsize::new(self.0.0 as isize).unwrap());
    // SAFETY: the window lives as long as this.
    Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
  }
}

impl HasDisplayHandle for Away {
  fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
    Ok(DisplayHandle::windows())
  }
}

pub fn pass(tree: &mut Tree, app: &mut App, window: &Away) {
  tree.pass(app, window);
}
