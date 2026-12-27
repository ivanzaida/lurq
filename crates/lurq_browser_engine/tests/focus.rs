//! The focus of a page, its caret and its zoom.
#![cfg(windows)]

mod common;

use std::time::Duration;

use common::{Folder, eval, open_with, press_with, site_with, start, within};
use lurq_browser_engine::{Button, Input, Key, Modifiers, Mouse, Page, PageEvent, PageOptions};
use serde_json::json;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

const PAGE: &str = "<!doctype html><body style='margin:0'><style>button,input{position:absolute;left:0;width:200px;height:40px}</style>\
  <button id=one style='top:0'>1</button><input id=two style='top:50px'><button id=three style='top:100px'>3</button>\
  <script>said = []; for (const of of ['focus', 'blur']) addEventListener(of, e => e.target === window && said.push(of))\
  </script>";

static PAGES: [(&str, &str); 1] = [("/", PAGE)];

/// No window of this program comes in front of the person's own.
fn is_in_front() -> bool {
  let mut of = 0;
  unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut of)) };
  of == std::process::id()
}

fn tab(page: &Page, shift: bool) {
  for down in [true, false] {
    page.input(Input::Key(Key {
      key: "Tab".into(),
      code: "Tab".into(),
      down,
      modifiers: Modifiers {
        shift,
        ..Default::default()
      },
    }));
  }
}

#[test]
fn a_page_is_told_that_the_focus_has_left_it() {
  let folder = Folder::new("focus-leaves");
  let engine = start(&folder);
  let (page, _heard) = open_with(&engine, &site_with(&PAGES), PageOptions::default());
  let has = |page: &Page| eval(page, "document.hasFocus()") == json!(true);
  assert!(within(3000, || has(&page)), "a page nothing shows has it");
  let pressed = || {
    press_with(&page, (50, 70), Button::Left);
    eval(&page, "document.activeElement.id") == "two"
  };
  for _ in 0..3 {
    assert!(within(10000, pressed));
    page.focus(true);
    assert!(within(3000, || has(&page)));
    page.focus(false);
    assert!(within(3000, || !has(&page)), "{}", eval(&page, "said.join()"));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!has(&page), "it has the focus again by itself");
    assert_eq!(eval(&page, "document.activeElement.id"), "two");
    assert!(!is_in_front());
    page.focus(true);
    assert!(within(3000, || has(&page)));
  }
}

#[test]
fn tab_leaves_a_page_at_its_ends_and_comes_in_from_them() {
  let folder = Folder::new("focus-tab");
  let engine = start(&folder);
  let (page, heard) = open_with(&engine, &site_with(&PAGES), PageOptions::default());
  let at = |id: &str| within(3000, || eval(&page, "document.activeElement.id") == id);
  let left = || {
    let limit = std::time::Instant::now() + Duration::from_secs(3);
    while let Ok(event) = heard.recv_timeout(limit.saturating_duration_since(std::time::Instant::now())) {
      if let PageEvent::FocusLeaves { back } = event {
        return Some(back);
      }
    }
    None
  };
  page.enter(false);
  assert!(at("one"));
  tab(&page, false);
  assert!(at("two"));
  tab(&page, false);
  assert!(at("three"));
  tab(&page, false);
  assert_eq!(left(), Some(false));
  assert!(at(""));
  page.enter(true);
  assert!(at("three"));
  tab(&page, true);
  tab(&page, true);
  assert!(at("one"));
  tab(&page, true);
  assert_eq!(left(), Some(true));
  assert!(!is_in_front());
}

#[test]
fn asking_for_the_caret_is_no_press() {
  let folder = Folder::new("focus-caret");
  let engine = start(&folder);
  let (page, _heard) = open_with(&engine, &site_with(&PAGES), PageOptions::default());
  page.caret().wait().unwrap();
  page.caret().wait().unwrap();
  let active = page.cdp(
    "Runtime.evaluate",
    json!({ "expression": "navigator.userActivation.hasBeenActive" }),
  );
  assert_eq!(active.wait().unwrap()["result"]["value"], false);
  // What the app runs itself may do all.
  eval(&page, "1");
  assert_eq!(eval(&page, "navigator.userActivation.isActive"), true);
}

#[test]
fn the_zoom_is_said_and_changed_and_outlives_a_crash() {
  let folder = Folder::new("zoom");
  let engine = start(&folder);
  let options = PageOptions {
    zoom: 1.25,
    ..Default::default()
  };
  let (page, heard) = open_with(&engine, &site_with(&PAGES), options);
  let ratio = |is: f64| within(5000, || eval(&page, "devicePixelRatio").as_f64() == Some(is));
  assert!(ratio(1.25));
  page.zoom(1.5);
  assert!(ratio(1.5));
  let said = || {
    std::iter::from_fn(|| heard.recv_timeout(Duration::from_secs(3)).ok()).find_map(|event| match event {
      PageEvent::Zoom(zoom) => Some(zoom),
      _ => None,
    })
  };
  assert_eq!(said(), Some(1.5));
  // The person's own way.
  let ctrl = Modifiers {
    ctrl: true,
    ..Default::default()
  };
  page.input(Input::Mouse {
    x: 300,
    y: 300,
    held: None,
    modifiers: ctrl,
    what: Mouse::Wheel { x: 0, y: 120 },
  });
  let turned = said().expect("the wheel with Ctrl is told of");
  assert!(turned > 1.5);
  page.zoom(1.5);
  common::crash(&page);
  assert!(ratio(1.5));
  page.zoom(1.0);
  assert!(ratio(1.0));
}
