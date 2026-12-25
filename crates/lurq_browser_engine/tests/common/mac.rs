use std::{ptr::NonNull, sync::mpsc};

use dispatch2::DispatchQueue;
use lurq_browser_engine::{Cause, Error, Modifiers, Page, Part, Permission};
use objc2::{ClassType, MainThreadMarker, msg_send, rc::Retained, sel};
use objc2_app_kit::{NSApplication, NSEvent};
use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType};
use objc2_core_graphics::{
  CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowAlpha, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};
use objc2_foundation::{NSArray, NSHTTPCookie, NSString};
use objc2_web_kit::WKWebView;
use serde_json::Value;

use super::{Folder, eval};

pub fn ready() {}

/// What is held with a letter for a command.
pub const COMMAND: Modifiers = Modifiers {
  shift: false,
  ctrl: false,
  alt: false,
  meta: true,
};

/// Of what falls, and why, where the whole browser is ended and where a page is.
pub const FALLS: (Part, Cause) = (Part::Page, Cause::Unknown);

/// A right pages ask for, and how: a script that gives "granted" or "denied".
pub const RIGHT: (Permission, &str) = (
  Permission::Camera,
  "navigator.mediaDevices.getUserMedia({ video: true }).then(() => 'granted', () => 'denied')",
);
pub const WHY_IT_FAILED: &str = "";

/// With a camera that is none, for the system asks the person of a real one.
pub fn may_be_asked(page: &Page) {
  has_a_camera();
  // A program that says nothing of a camera has pages that know of none, and one there already goes on so.
  eval(page, "void (window.was = true)");
  page.reload();
  let knows = || page.eval("!window.was && typeof navigator.mediaDevices").wait() == Ok("object".into());
  assert!(super::within(5000, knows));
}

pub fn has_a_camera() {
  on_main(|mtm| {
    for view in views(mtm) {
      let of = unsafe { view.configuration().preferences() };
      let _: () = unsafe { msg_send![&*of, _setMockCaptureDevicesEnabled: true] };
      let _: () = unsafe { msg_send![&*of, _setMediaCaptureRequiresSecureConnection: false] };
      let _: () = unsafe { msg_send![&*of, _setMediaDevicesEnabled: true] };
    }
  });
}

/// Runs a script as if no person had a hand in it.
pub fn by_itself(page: &Page, script: &str) -> Value {
  let script = serde_json::json!(script);
  eval(
    page,
    &format!("new Promise(done => setTimeout(() => done((0, eval)({script})), 1500))"),
  )
}

/// The names of the cookies the page is given.
pub fn cookies(page: &Page) -> Vec<String> {
  let address = eval(page, "location.href");
  let (told, heard) = mpsc::channel();
  on_main(move |mtm| {
    let view = views(mtm)
      .into_iter()
      .find(|view| is_at(view, address.as_str().unwrap()))
      .unwrap();
    let given = block2::RcBlock::new(move |all: NonNull<NSArray<NSHTTPCookie>>| {
      let all = unsafe { all.as_ref() };
      let _ = told.send(all.iter().map(|cookie| cookie.name().to_string()).collect());
    });
    unsafe {
      view
        .configuration()
        .websiteDataStore()
        .httpCookieStore()
        .getAllCookies(&given)
    };
  });
  heard.recv().unwrap()
}

/// Where the person's own cursor is.
pub fn cursor() -> (i32, i32) {
  let at = NSEvent::mouseLocation();
  (at.x as i32, at.y as i32)
}

/// Whether the machine has a program for mail.
pub fn sends_mail() -> bool {
  true
}

pub fn on_main<T: Send>(work: impl FnOnce(MainThreadMarker) -> T + Send) -> T {
  let mut done = None;
  DispatchQueue::main().exec_sync(|| done = Some(work(MainThreadMarker::new().unwrap())));
  done.unwrap()
}

/// The web views of this program.
pub fn views(mtm: MainThreadMarker) -> Vec<Retained<WKWebView>> {
  let windows = NSApplication::sharedApplication(mtm).windows();
  let inside = windows.iter().filter_map(|window| window.contentView());
  let inside = inside.flat_map(|view| view.subviews().to_vec());
  inside.filter_map(|view| view.downcast::<WKWebView>().ok()).collect()
}

/// The page says its address as it was given, and the system as it encodes it.
fn is_at(view: &WKWebView, address: &str) -> bool {
  let plain = |address: &NSString| {
    let plain = address.stringByRemovingPercentEncoding();
    plain.map_or_else(|| address.to_string(), |plain| plain.to_string())
  };
  let at = unsafe { view.URL() }.and_then(|at| at.absoluteString());
  at.is_some_and(|at| plain(&at) == plain(&NSString::from_str(address)))
}

/// Only a test may know the processes: the names are not of the system's public interface.
fn process(of: &WKWebView, which: Which) -> i32 {
  unsafe {
    match which {
      Which::Page => msg_send![of, _webProcessIdentifier],
      Which::Card => msg_send![of, _gpuProcessIdentifier],
      Which::Network => msg_send![&*of.configuration().websiteDataStore(), _networkProcessIdentifier],
    }
  }
}

#[derive(Clone, Copy)]
enum Which {
  Page,
  Card,
  Network,
}

fn kill(which: &[Which], of: impl Fn(&WKWebView) -> bool + Send) {
  assert!(ends(which, of), "there is nothing to end");
}

/// False where there is none of those.
fn ends(which: &[Which], of: impl Fn(&WKWebView) -> bool + Send) -> bool {
  let mut processes = on_main(move |mtm| {
    let views = views(mtm);
    let all = views.iter().filter(|view| of(view));
    all
      .flat_map(|view| which.iter().map(|which| process(view, *which)))
      .collect::<Vec<_>>()
  });
  processes.retain(|process| *process > 0);
  processes.sort();
  processes.dedup();
  for process in &processes {
    let ended = std::process::Command::new("kill")
      .args(["-9", &process.to_string()])
      .status();
    assert!(ended.unwrap().success());
  }
  !processes.is_empty()
}

/// Ends the page's process, as a crash of it would.
pub fn crash(page: &Page) {
  let address = eval(page, "location.href");
  let owed = page.eval("new Promise(() => {})");
  crash_at(address.as_str().unwrap());
  assert_eq!(owed.wait(), Err(Error::Crashed));
}

/// The page at an address.
pub fn crash_at(address: &str) {
  kill(&[Which::Page], |view| is_at(view, address));
}

/// The number of the process a page is drawn by.
pub fn process_at(address: &str) -> i32 {
  let of = |mtm| {
    views(mtm)
      .iter()
      .find(|view| is_at(view, address))
      .map(|view| process(view, Which::Page))
  };
  on_main(of).unwrap()
}

/// The one the system runs a process with: about 47 for one at work, 4 for one that gives way to all others.
pub fn priority(process: i32) -> Option<u32> {
  let said = std::process::Command::new("ps")
    .args(["-o", "pri=", "-p", &process.to_string()])
    .output();
  String::from_utf8(said.unwrap().stdout).unwrap().trim().parse().ok()
}

pub fn kill_browser(_folder: &Folder) {
  kill(&[Which::Page, Which::Network], |_| true);
}

pub fn kill_gpu_process(_folder: &Folder) {
  // WebKit has none on a Mac with no graphics card.
  if !ends(&[Which::Card], |_| true) {
    println!("no process of the card's");
  }
}

pub fn kill_its_children(_folder: &Folder) {
  kill(&[Which::Page, Which::Card, Which::Network], |_| true);
}

/// The windows this program has on the screen, by their numbers. A page's own is not wholly opaque.
pub fn drawn_by_the_system() -> Vec<(isize, ())> {
  let all = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0);
  let Some(all) = all else { return Vec::new() };
  let mut found = Vec::new();
  for index in 0..all.count() {
    let number = |name: &CFString| unsafe {
      let window = all
        .value_at_index(index)
        .cast::<CFDictionary<CFString, CFType>>()
        .as_ref()?;
      window.get(name)?.downcast::<CFNumber>().ok()?.as_f64()
    };
    let (owner, alpha, id) = unsafe {
      (
        number(kCGWindowOwnerPID),
        number(kCGWindowAlpha),
        number(kCGWindowNumber),
      )
    };
    if owner == Some(f64::from(std::process::id())) && alpha == Some(1.0) {
      let (layer, name) = unsafe { (number(kCGWindowLayer), id.unwrap_or_default()) };
      println!("window {name} is of the layer {layer:?}");
      found.push((name as isize, ()));
    }
  }
  found
}

/// Whether the names above are still there.
pub fn knows_the_processes() -> bool {
  let names = [sel!(_webProcessIdentifier), sel!(_gpuProcessIdentifier)];
  names
    .iter()
    .all(|name| WKWebView::class().instance_method(*name).is_some())
}
