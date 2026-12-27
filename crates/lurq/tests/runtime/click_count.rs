//! Which press of a run a press, its release and its click are (#454).

use std::{
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use lurq::{
  app::{
    Tree,
    events::{MouseButton, MouseEvent},
  },
  components::{Button, Column, Rect},
};

use crate::support::{pointer_click, run_pass};

type Told = Arc<Mutex<Vec<(&'static str, u32)>>>;

fn log(told: &Told, name: &'static str) -> impl Fn(MouseEvent) + Send + Sync + 'static {
  let told = told.clone();
  move |event: MouseEvent| told.lock().unwrap().push((name, event.click_count))
}

fn take(told: &Told) -> Vec<(&'static str, u32)> {
  std::mem::take(&mut *told.lock().unwrap())
}

#[test]
fn every_click_says_which_of_its_run_it_is_and_none_waits() {
  let told = Told::default();
  let start = Instant::now();
  let mut tree = Tree::new();
  tree.set_press_clock(Some(start));
  tree.set_root(
    Rect::new(200.0, 40.0)
      .on_mouse_down(log(&told, "down"))
      .on_mouse_up(log(&told, "up"))
      .on_click(log(&told, "click")),
  );
  run_pass(&mut tree);

  for count in 1..=3 {
    pointer_click(&mut tree, 20.0, 20.0, MouseButton::Left);
    assert_eq!(take(&told), [("down", count), ("up", count), ("click", count)]);
  }

  // Away from the last press, and then too late after it, a run starts anew.
  pointer_click(&mut tree, 150.0, 20.0, MouseButton::Left);
  assert_eq!(take(&told), [("down", 1), ("up", 1), ("click", 1)]);
  tree.set_press_clock(Some(start + Duration::from_millis(600)));
  pointer_click(&mut tree, 150.0, 20.0, MouseButton::Left);
  assert_eq!(take(&told), [("down", 1), ("up", 1), ("click", 1)]);
}

#[test]
fn another_button_starts_a_run_of_its_own() {
  let told = Told::default();
  let mut tree = Tree::new();
  tree.set_press_clock(Some(Instant::now()));
  tree.set_root(Rect::new(200.0, 40.0).on_mouse_down(log(&told, "down")));
  run_pass(&mut tree);

  pointer_click(&mut tree, 20.0, 20.0, MouseButton::Left);
  pointer_click(&mut tree, 20.0, 20.0, MouseButton::Right);
  pointer_click(&mut tree, 20.0, 20.0, MouseButton::Right);
  assert_eq!(take(&told), [("down", 1), ("down", 1), ("down", 2)]);
}

#[test]
fn a_click_held_back_for_a_double_click_keeps_its_number() {
  let told = Told::default();
  let start = Instant::now();
  let mut tree = Tree::new();
  tree.set_press_clock(Some(start));
  tree.set_root(
    Column::new()
      .child(
        Rect::new(200.0, 40.0)
          .on_click(log(&told, "click"))
          .on_dblclick(log(&told, "dblclick")),
      )
      .child(Rect::new(200.0, 40.0).on_click(log(&told, "other"))),
  );
  run_pass(&mut tree);

  pointer_click(&mut tree, 20.0, 20.0, MouseButton::Left);
  pointer_click(&mut tree, 20.0, 20.0, MouseButton::Left);
  assert_eq!(take(&told), [("dblclick", 2)]);

  // The third press of the run is held back, and told by a click elsewhere, which is the first of its own.
  pointer_click(&mut tree, 20.0, 20.0, MouseButton::Left);
  assert_eq!(take(&told), []);
  pointer_click(&mut tree, 20.0, 60.0, MouseButton::Left);
  assert_eq!(take(&told), [("click", 3), ("other", 1)]);
}

#[test]
fn a_click_made_by_a_key_is_a_first_one() {
  let told = Told::default();
  let mut tree = Tree::new();
  tree.set_root(Button::new("Save").tab_index(0).on_click(log(&told, "click")));
  run_pass(&mut tree);

  tree.key_down("Tab".to_owned(), "Tab".to_owned(), false, false, false);
  for _ in 0..2 {
    tree.key_down("Enter".to_owned(), "Enter".to_owned(), false, false, false);
    tree.key_up("Enter".to_owned(), "Enter".to_owned(), false, false, false);
  }
  assert_eq!(take(&told), [("click", 1), ("click", 1)]);
}
