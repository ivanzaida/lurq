//! What reads the screen to a person finds a page in the window that shows it.

#[path = "../common/mod.rs"]
mod common;

use std::ptr::NonNull;

use common::{Folder, eval, on_main, open_scaled, site_with, start};
use lurq_browser_engine::{InWindow, PageOptions};
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSBackingStoreType, NSWindow, NSWindowStyleMask};
use objc2_core_foundation::{CFArray, CFRetained, CFString, CFType, CGPoint};
use objc2_foundation::{NSPoint, NSRect, NSSize, ns_string};

/// `kAXValueCGPointType`.
const POINT: u32 = 1;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
  fn AXIsProcessTrusted() -> bool;
  fn AXUIElementCreateApplication(of: i32) -> NonNull<CFType>;
  fn AXUIElementCopyAttributeValue(of: &CFType, name: &CFString, value: &mut Option<NonNull<CFType>>) -> i32;
  fn AXValueGetValue(value: &CFType, kind: u32, given: *mut std::ffi::c_void) -> bool;
}

fn read(of: &CFType, name: &str) -> Result<CFRetained<CFType>, i32> {
  let mut value = None;
  let why = unsafe { AXUIElementCopyAttributeValue(of, &CFString::from_str(name), &mut value) };
  value.map(|value| unsafe { CFRetained::from_raw(value) }).ok_or(why)
}

fn text(of: &CFType, name: &str) -> String {
  read(of, name)
    .ok()
    .and_then(|text| text.downcast::<CFString>().ok())
    .map(|text| text.to_string())
    .unwrap_or_default()
}

fn parts(of: &CFType, name: &str) -> Vec<CFRetained<CFType>> {
  let Some(all) = read(of, name).ok().and_then(|all| all.downcast::<CFArray>().ok()) else {
    return Vec::new();
  };
  let all = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(all) };
  all.iter().collect()
}

/// The tree as lines, so many levels deep.
fn tree(of: &CFType, deep: usize, before: usize, told: &mut String) {
  let mut at = CGPoint::ZERO;
  if let Ok(value) = read(of, "AXPosition") {
    unsafe { AXValueGetValue(&value, POINT, (&raw mut at).cast()) };
  }
  let said = [text(of, "AXRole"), text(of, "AXTitle"), text(of, "AXValue")].join(" ");
  *told += &format!(
    "{:before$}{} at {} {}\n",
    "",
    said.split_whitespace().collect::<Vec<_>>().join(" "),
    at.x,
    at.y
  );
  if deep > 0 {
    parts(of, "AXChildren")
      .iter()
      .for_each(|part| tree(part, deep - 1, before + 1, told));
  }
}

/// A program run so reads another: WebKit has no answer for its own.
pub const READS: &str = "--read";

pub fn read_all(of: i32, deep: usize) -> String {
  let app = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(of)) };
  let mut told = String::new();
  parts(&app, "AXWindows")
    .iter()
    .for_each(|window| tree(window, deep, 0, &mut told));
  told
}

pub fn a_page_is_told_in_the_window_that_shows_it() {
  let folder = Folder::new("spoken");
  let engine = start(&folder);
  let site = site_with(&[(
    "/said",
    "<title>said</title><h1>Heading</h1><button>Press</button><input value=typed>",
  )]);
  let (page, _events) = open_scaled(&engine, &format!("{site}said"), PageOptions::default());
  let shown = page.clone();
  let (window, within) = on_main(move |mtm| {
    let frame = NSRect::new(NSPoint::new(100.0, 100.0), NSSize::new(300.0, 200.0));
    let (style, store) = (NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered);
    let window = NSWindow::alloc(mtm);
    let window = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(window, frame, style, store, false) };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(ns_string!("shows"));
    window.setAlphaValue(0.0);
    window.setIgnoresMouseEvents(true);
    window.orderFrontRegardless();
    let view = Retained::as_ptr(&window.contentView().unwrap()) as isize;
    let within = InWindow::new(&shown, view).unwrap();
    (
      Retained::into_raw(window) as usize,
      Box::into_raw(Box::new(within)) as usize,
    )
  });
  let own = std::process::id() as i32;
  let told = |deep| on_main(move |_| read_all(own, deep));
  // The page's own window is not among them, and the page is where it is shown.
  let window_at = told(0);
  assert!(
    window_at.starts_with("AXWindow shows at 100 ") && window_at.lines().count() == 1,
    "{window_at}"
  );
  let with_page = format!("{window_at} AXGroup at 0 0\n");
  assert_eq!(told(1), with_page);
  common::crash(&page);
  eval(&page, "1");
  assert_eq!(told(1), with_page, "after a crash");
  if unsafe { AXIsProcessTrusted() } {
    let reads = std::process::Command::new(std::env::current_exe().unwrap())
      .args([READS, &own.to_string()])
      .output();
    let said = String::from_utf8(reads.unwrap().stdout).unwrap();
    assert!(
      ["AXWebArea", "AXHeading", "AXButton Press", "AXTextField typed"]
        .iter()
        .all(|part| said.contains(part)),
      "{said}"
    );
  }

  on_main(move |_| drop(unsafe { Box::from_raw(within as *mut InWindow) }));
  assert_eq!(told(1), window_at);
  on_main(move |_| unsafe { Retained::from_raw(window as *mut NSWindow).unwrap().close() });
}
