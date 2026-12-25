//! A focus group that follows the pointer (`FocusGroup::follow_pointer`).

use lurq::{
  components::{Button, Column, Row},
  node::FocusGroup,
};

use crate::support::window::Window;

#[test]
fn the_focus_follows_the_pointer_to_the_innermost_element_that_takes_it() {
  let mut window = Window::of(400, 200, |_| {
    let inner = Button::new("Inner").id("inner").tab_index(0);
    let outer = Row::new()
      .id("outer")
      .tab_index(0)
      .width(200.0)
      .height(40.0)
      .child(inner);
    Column::new()
      .focus_group(FocusGroup::vertical().follow_pointer(true))
      .child(Button::new("First").id("first").tab_index(0))
      .child(outer)
      .into()
  });
  window.key("Tab");
  assert_eq!(window.focus().as_deref(), Some("first"));

  let (x, y) = window.middle("inner");
  window.move_to(x, y);
  assert_eq!(window.focus().as_deref(), Some("inner"));

  // Out of the button and still on the row it is in, which the pointer was on already.
  window.move_to(190.0, y);
  assert_eq!(window.focus().as_deref(), Some("inner"));

  window.click("first");
  window.move_to(190.0, y);
  assert_eq!(window.focus().as_deref(), Some("outer"));
}
