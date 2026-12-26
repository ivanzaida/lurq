//! The value of a field written by something else than its keys while a key edits it: the field's own `on_input`, or
//! another thread.

use std::{
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
  thread,
};

use lurq::{app::events::TextInputEvent, components::TextInput, core::Signal};

use crate::support::window::Window;

/// A field that holds "hello", whose `on_input` makes its value `next`.
fn field_that_becomes(next: &'static str) -> (Signal<String>, Window) {
  let value = Signal::new("hello".to_owned());
  let text = value.clone();
  let mut window = Window::of(300, 30, move |_| {
    let written = text.clone();
    TextInput::new(text.clone())
      .id("field")
      .width(300.0)
      .height(30.0)
      .on_input(move |_: TextInputEvent| written.set(next.to_owned()))
      .into()
  });
  window.click("field");
  window.key("End");
  (value, window)
}

#[test]
fn delete_removes_nothing_more_from_a_text_its_handler_made_shorter() {
  for next in ["", "he"] {
    let (value, mut window) = field_that_becomes(next);
    window.key("ArrowLeft");
    window.key("Delete");
    assert_eq!(value.get_untracked(), next);

    window.tree.keyboard_insert("!");
    assert_eq!(
      value.get_untracked(),
      format!("{next}!"),
      "the caret is in the text there is"
    );
  }
}

#[test]
fn delete_after_a_handler_that_grew_the_text_takes_the_character_at_the_caret() {
  let (value, mut window) = field_that_becomes("hello there");
  window.key("ArrowLeft");
  window.key("Delete");
  assert_eq!(value.get_untracked(), "hell there");
}

#[test]
fn an_edit_of_a_selection_its_handler_cleared_the_text_of_removes_nothing_more() {
  for edits in [
    |window: &mut Window| window.key("Delete"),
    |window: &mut Window| window.key("Backspace"),
    |window: &mut Window| window.tree.keyboard_insert("x"),
  ] {
    let (value, mut window) = field_that_becomes("");
    window
      .tree
      .key_down("ArrowLeft".into(), "ArrowLeft".into(), true, false, false);
    window
      .tree
      .key_down("ArrowLeft".into(), "ArrowLeft".into(), true, false, false);
    edits(&mut window);
    assert!(["", "x"].contains(&value.get_untracked().as_str()));
  }
}

/// `edit` made over and over while another thread clears and fills the value of the field.
fn edits_beside_a_writer(edit: impl Fn(&mut Window)) {
  let long = "a word and another ".repeat(40);
  let value = Signal::new(long.clone());
  let text = value.clone();
  let mut window = Window::of(300, 30, move |_| {
    TextInput::new(text.clone())
      .id("field")
      .width(300.0)
      .height(30.0)
      .into()
  });
  window.click("field");
  let done = Arc::new(AtomicBool::new(false));
  let writer = thread::spawn({
    let done = done.clone();
    move || {
      while !done.load(Ordering::Relaxed) {
        value.set(String::new());
        value.set(long.clone());
      }
    }
  });
  for _ in 0..500 {
    edit(&mut window);
  }
  done.store(true, Ordering::Relaxed);
  writer.join().unwrap();
}

fn press(window: &mut Window, key: &str, shift: bool) {
  window.tree.key_down(key.into(), key.into(), shift, false, false);
}

#[test]
fn a_character_is_typed_while_another_thread_writes_the_value() {
  edits_beside_a_writer(|window| {
    press(window, "End", false);
    window.tree.keyboard_insert("x");
  });
}

#[test]
fn delete_is_pressed_while_another_thread_writes_the_value() {
  edits_beside_a_writer(|window| {
    press(window, "End", false);
    press(window, "ArrowLeft", false);
    press(window, "Delete", false);
  });
}

#[test]
fn a_selection_is_deleted_while_another_thread_writes_the_value() {
  edits_beside_a_writer(|window| {
    press(window, "End", false);
    press(window, "ArrowLeft", true);
    press(window, "ArrowLeft", true);
    press(window, "Backspace", false);
  });
}
