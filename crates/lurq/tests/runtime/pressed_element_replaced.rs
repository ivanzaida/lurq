//! A press whose element is replaced before the release: the click is of what was under both, as a browser gives it.

use lurq::{
  app::events::MouseEvent,
  components::{Button, Column, Rect, Row},
  core::Signal,
  node::Element,
};

use crate::support::window::Window;

/// A button "Stop" that a press turns into another button, "Send", in the same place: the window, how many times
/// "Send" was clicked, and how many times the row the two are in was.
fn stop_that_becomes_send() -> (Window, Signal<i32>, Signal<i32>) {
  let (stopped, sent, row) = (Signal::new(false), Signal::new(0), Signal::new(0));
  let (now, count, row_count) = (stopped.clone(), sent.clone(), row.clone());
  let window = Window::of(200, 100, move |_| {
    let (stop, count, row_count) = (now.clone(), count.clone(), row_count.clone());
    let button = match now.get() {
      false => Button::new("Stop")
        .key("stop")
        .on_mouse_down(move |_: MouseEvent| stop.set(true)),
      true => Button::new("Send")
        .key("send")
        .on_click(move |_: MouseEvent| count.update(|count| *count += 1)),
    };
    Row::new()
      .on_click(move |_: MouseEvent| row_count.update(|count| *count += 1))
      .child(button.id("button").width(100.0).height(40.0))
      .into()
  });
  (window, sent, row)
}

#[test]
fn an_element_that_came_under_the_pointer_after_the_press_is_not_clicked() {
  let (mut window, sent, row) = stop_that_becomes_send();
  window.click("button");
  assert_eq!(sent.get_untracked(), 0, "\"Send\" was not under the press");
  assert_eq!(row.get_untracked(), 1, "the row was under the press and the release");

  window.click("button");
  assert_eq!(
    (sent.get_untracked(), row.get_untracked()),
    (1, 2),
    "pressed itself, it is clicked"
  );
}

#[test]
fn an_element_built_again_by_its_press_is_clicked() {
  let (pressed, clicks) = (Signal::new(false), Signal::new(0));
  let (now, count) = (pressed.clone(), clicks.clone());
  let mut window = Window::of(200, 100, move |_| {
    let (press, count) = (now.clone(), count.clone());
    // What is in the button is another element once it is pressed; the button is the one it was.
    let inside: Element = match now.get() {
      false => Rect::new(100.0, 40.0).into(),
      true => Column::new().size(100.0, 40.0).into(),
    };
    let button = Button::empty()
      .id("button")
      .on_mouse_down(move |_: MouseEvent| press.set(true))
      .on_click(move |_: MouseEvent| count.update(|count| *count += 1));
    Row::new().child(button.child(inside)).into()
  });
  window.click("button");
  assert_eq!(clicks.get_untracked(), 1);
}
