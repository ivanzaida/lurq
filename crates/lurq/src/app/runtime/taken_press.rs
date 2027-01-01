//! A press that is an element's own. An element around it that acts on the presses nothing in it takes, as the title
//! bar of a window moves the window by them (`components::ChromeTitleBar`), reads it of the event
//! (`EventControl::press_taken`).

use crate::{app::events::MouseButton, node::node::Node};

/// Whether a press of `button` on `node` is for the node to act on: it hears it or its click, is dragged by it, or
/// is something a press operates (a text input, a slider, what takes the focus).
pub(super) fn takes_press(node: &Node, button: MouseButton) -> bool {
  let events = &node.events;
  let clicked = events.on_mouse_click.iter().any(|(clicked, _)| *clicked == button);
  let dragged = starts_drag(node, button);
  if clicked || dragged || button != MouseButton::Left {
    return clicked || dragged;
  }
  !events.on_click.is_empty()
    || !events.on_dblclick.is_empty()
    || events
      .on_mouse_down
      .iter()
      .any(|heard| !events.press_watchers.iter().any(|watcher| watcher.same_handler(heard)))
    || !events.on_mouse_up.is_empty()
    || node.is_focusable()
}

/// Whether a press of `button` on `node` begins a drag of it.
pub(super) fn starts_drag(node: &Node, button: MouseButton) -> bool {
  let events = &node.events;
  events.start_drag_buttons.contains_button(button)
    && !(events.on_drag_start.is_empty() && events.on_drag_move.is_empty() && events.on_drag_end.is_empty())
}
