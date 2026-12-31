//! A person in a page an agent works in too. A window, where there is one, is past every monitor.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod desk;

use std::time::Duration;

use desk::{Shop, call, calls, node, options, stage::Stage};
use lurq::app::events::{DraggedPaths, ImeEvent, MouseButton, ScrollPhase, TouchPhase};
use serde_json::json;

const LONG: Duration = Duration::from_secs(3600);

#[cfg_attr(windows, test)]
pub fn an_app_knows_that_a_person_is_in_a_page() {
  let shop = Shop::new("person-touches");
  let page = &shop.page;
  let (mut stage, _shown) = shop.stage();
  let touched = || page.touched().get_untracked();

  // Nothing of these is a person's.
  stage.tree.mouse_move(700.0, 300.0);
  stage.tree.mouse_move(720.0, 300.0);
  stage.pass();
  let desk = shop.desk(options());
  let does = |stage: &mut Stage, tool: &'static str, args| calls(&desk, tool, args).came(stage).0.unwrap();
  let [buy, name, size, far] = ["Buy", "Name", "Size", "Far"].map(|name| node(&desk, name));
  does(&mut stage, "click", json!({ "node": buy }));
  does(
    &mut stage,
    "type",
    json!({ "node": name, "text": "hat", "enter": true }),
  );
  does(&mut stage, "key", json!({ "key": "a" }));
  does(&mut stage, "choose", json!({ "node": size, "option": "Large" }));
  does(&mut stage, "scroll", json!({ "node": far }));
  does(&mut stage, "scroll", json!({ "down": -4000 }));
  does(&mut stage, "eval", json!({ "script": "field.blur()" }));
  page.press_key("a", "KeyA", Default::default());
  shop.eval("1");
  stage.pass();
  assert_eq!(
    (touched(), page.is_persons(LONG)),
    (0, false),
    "an agent is taken for a person"
  );

  let file = std::env::temp_dir().join("lurq-person.txt");
  let files = DraggedPaths::from_paths([file]);
  let (entered, dropped) = (files.clone(), files);
  type Does = Box<dyn FnOnce(&mut Stage)>;
  let all: [(&str, Does); 14] = [
    (
      "a press",
      Box::new(|s| s.tree.mouse_down(700.0, 300.0, MouseButton::Left)),
    ),
    ("what is dragged by it", Box::new(|s| s.tree.mouse_move(740.0, 320.0))),
    ("and goes on", Box::new(|s| s.tree.mouse_move(760.0, 330.0))),
    (
      "its end",
      Box::new(|s| s.tree.mouse_up(760.0, 330.0, MouseButton::Left)),
    ),
    ("a click", Box::new(|s| s.press(500.0, 300.0, MouseButton::Left))),
    ("a key", Box::new(|s| s.key("a"))),
    (
      "the wheel",
      Box::new(|s| s.tree.wheel(700.0, 300.0, 0.0, -40.0, ScrollPhase::Scroll)),
    ),
    (
      "a finger",
      Box::new(|s| {
        s.tree.touch_event(1, TouchPhase::Start, 700.0, 300.0, None);
      }),
    ),
    (
      "a finger lifted",
      Box::new(|s| {
        s.tree.touch_event(1, TouchPhase::End, 700.0, 300.0, None);
      }),
    ),
    (
      "a file over it",
      Box::new(move |s| s.tree.file_drag_enter(entered, 700.0, 300.0)),
    ),
    ("a file that moves", Box::new(|s| s.tree.file_drag_over(720.0, 300.0))),
    (
      "a file dropped",
      Box::new(move |s| {
        s.tree.file_drop(dropped, 720.0, 300.0);
      }),
    ),
    (
      "a composition",
      Box::new(|s| {
        s.tree.ime(ImeEvent::Preedit {
          text: "に".into(),
          cursor: None,
        })
      }),
    ),
    (
      "text of an input method",
      Box::new(|s| s.tree.ime(ImeEvent::Commit("日本".into()))),
    ),
  ];
  for (what, does) in all {
    let before = touched();
    does(&mut stage);
    stage.pass();
    assert!(touched() > before, "{what} is not counted");
    assert!(page.is_persons(LONG) && !page.is_persons(Duration::ZERO), "{what}");
  }

  // Over the page and not in it.
  let before = touched();
  page.take_over();
  assert!(page.is_persons(Duration::ZERO));
  assert_eq!(touched(), before);
  page.give_back();
  assert!(!page.is_persons(Duration::ZERO));
  assert!(call(&desk, "list", json!({})).is_ok());
}
