//! `TextInput::select_on_focus` and the press that brings the focus: a click leaves all of it selected, a drag selects
//! what it goes over.

use lurq::{components::TextInput, core::Signal};

use crate::support::window::Window;

fn field() -> (Signal<String>, Window) {
  let value = Signal::new("hello world".to_owned());
  let text = value.clone();
  let window = Window::of(200, 30, move |_| {
    TextInput::new(text.clone())
      .select_on_focus(true)
      .id("field")
      .width(200.0)
      .height(30.0)
      .into()
  });
  (value, window)
}

#[test]
fn a_click_that_brings_the_focus_leaves_all_the_text_selected() {
  let (value, mut window) = field();
  window.click_at(40.0, 15.0);
  assert_eq!(window.copied().as_deref(), Some("hello world"));
  window.tree.keyboard_insert("X");
  assert_eq!(value.get_untracked(), "X");
}

#[test]
fn a_click_of_a_hand_that_is_not_still_leaves_all_the_text_selected() {
  let (_, mut window) = field();
  window.drag((40.0, 15.0), (42.0, 16.0));
  assert_eq!(window.copied().as_deref(), Some("hello world"));
}

#[test]
fn a_drag_that_brings_the_focus_selects_what_it_goes_over() {
  let (_, mut window) = field();
  window.press(1.0, 15.0);
  window.move_to(20.0, 15.0);
  window.move_to(40.0, 15.0);
  window.release(40.0, 15.0);
  let selected = window.copied().expect("the drag selected something");
  assert!(
    "hello world".starts_with(&selected) && selected.len() < "hello world".len(),
    "{selected:?} is what the drag went over"
  );
}

#[test]
fn a_drag_back_to_where_it_began_ends_with_the_caret_there() {
  let (value, mut window) = field();
  window.press(1.0, 15.0);
  window.move_to(40.0, 15.0);
  window.move_to(1.0, 15.0);
  window.release(1.0, 15.0);
  assert_eq!(window.copied(), None);
  window.tree.keyboard_insert("X");
  assert_eq!(value.get_untracked(), "Xhello world");
}

#[test]
fn a_click_in_the_field_that_has_the_focus_puts_the_caret_there() {
  let (value, mut window) = field();
  window.click_at(40.0, 15.0);
  window.click_at(1.0, 15.0);
  assert_eq!(window.copied(), None);
  window.tree.keyboard_insert("X");
  assert_eq!(value.get_untracked(), "Xhello world");
}
