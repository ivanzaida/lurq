//! The press that brings the focus to a text input with all its text selected as it comes
//! (`TextInput::select_on_focus`). A click leaves the text selected, as a browser's address bar does; once the pointer
//! has gone further than a hand shakes, the press is a drag that selects from where it was.

use super::{TextSelectionDrag, TextSelectionDragKind, Tree, distance_squared};

/// How far the pointer goes, in logical pixels, before such a press selects anew.
const DRAG_DISTANCE: f32 = 4.0;

impl Tree {
  /// The selection `drag` makes with the pointer at `(x, y)`, or none while it still waits for the pointer to go on
  /// from the press.
  pub(super) fn begun_selection_drag(&mut self, drag: TextSelectionDrag, x: f32, y: f32) -> Option<TextSelectionDrag> {
    let Some(pressed) = drag.waits_from else {
      return Some(drag);
    };
    if distance_squared(pressed, (x, y)) < DRAG_DISTANCE * DRAG_DISTANCE {
      return None;
    }
    if let TextSelectionDragKind::Input { state, .. } = &drag.kind {
      let (local_x, local_y) = drag.local_point(pressed.0, pressed.1);
      self
        .root
        .as_ref()
        .and_then(|root| drag.current_input_state(root))
        .unwrap_or(state)
        .begin_selection_at_point(local_x - drag.x, local_y - drag.y);
    }
    let drag = TextSelectionDrag {
      waits_from: None,
      ..drag
    };
    self.dragging_text_selection = Some(drag.clone());
    Some(drag)
  }
}
