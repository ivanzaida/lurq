//! Focus-visible: whether the focused element shows a focus ring, like CSS `:focus-visible`.
//!
//! The tree remembers the modality of the last input that can move focus:
//!
//! - Keyboard: Tab / Shift+Tab, and any key press other than a bare modifier (Shift, Control, Alt, AltGraph,
//!   Super/Meta) made without Control, Alt or Super/Meta held. A shortcut such as Ctrl+C on a clicked button leaves the
//!   modality as it was; a plain key press (arrows, Space, Enter, Escape, letters) turns the ring on, like a browser.
//! - Mouse: a mouse button press anywhere in the window (also one that closes a popup), and
//!   [`super::ElementHandle::click`]. It turns the ring of the current focus off.
//! - Touch: a finger or a pen that lands (a tap, a pan, a pull to refresh), and the press it makes as the pointer. It
//!   turns the ring of the current focus off as the mouse does.
//!
//! Focus is visible while the modality is keyboard, so a programmatic focus request (`Ctx::focus`,
//! [`super::ElementHandle::focus`]) inherits the last input's modality: a request made from a key handler shows the
//! ring, one made from a click handler does not. Before any input the modality is the mouse's, and a finger's on a
//! phone or a tablet (iOS, Android): an app that focuses something at startup shows no ring until the user touches
//! the keyboard.
//!
//! A focused text input is always focus-visible, whatever moved focus there, as browsers do for text fields: the
//! caret alone does not show which field takes the keys.
//!
//! A focus may be one that is shown whatever the last input was (`Tree::focus_shown`), as the web's
//! `element.focus({ focusVisible: true })`:
//!
//! - What an app asks for with `Ctx::focus_visible` or [`super::ElementHandle::focus_visible`].
//! - The control a layer that takes the focus puts it on as it opens (`Modal::takes_focus`, `Overlay::takes_focus`: a
//!   dialog, a popover, a menu), unless the last input was a finger or a pen: a dialog opened by a press of the mouse
//!   shows which of its buttons Enter presses, and one opened by a tap, where there is no Enter, shows no ring.
//!
//! It is that one focus that is shown: a press of a pointer turns its ring off, as it does the keyboard's, and the
//! focus that goes elsewhere after it follows the last input again.

use super::{Tree, find_node_by_path};
use crate::node::{Node, node_kind::NodeKind};

/// What the last focus-moving input was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InputModality {
  Mouse,
  /// A finger or a pen.
  Touch,
  Keyboard,
}

/// Before any input: the mouse's, and a finger's on a phone or a tablet.
impl Default for InputModality {
  fn default() -> Self {
    if cfg!(any(target_os = "ios", target_os = "android")) {
      Self::Touch
    } else {
      Self::Mouse
    }
  }
}

/// Bare modifier presses (as the winit shell and the MCP held-input names report them) do not count as keyboard use.
const MODIFIER_KEYS: [&str; 6] = ["Shift", "Control", "Alt", "AltGraph", "Super", "Meta"];

/// A key press that makes the focus visible: not a bare modifier and not part of a Control / Alt / Super shortcut.
fn is_keyboard_use(key: &str, ctrl: bool, alt: bool, meta: bool) -> bool {
  !(ctrl || alt || meta || MODIFIER_KEYS.contains(&key))
}

/// Whether `input`, the focused control, shows its focus ring under `modality`; `shown` where its focus is one that
/// is shown whatever the last input was.
pub(super) fn shows_focus_ring(modality: InputModality, shown: bool, input: &Node) -> bool {
  shown || modality == InputModality::Keyboard || matches!(input.node_kind(), NodeKind::TextInput { .. })
}

/// Sets `node`'s focus-visible flag everywhere a reader looks: its style state, its
/// [`crate::node::interaction_state::InteractionState`] and its element ref.
pub(super) fn set_node_focus_visible(node: &Node, visible: bool) {
  node.set_style_focus_visible(visible);
  if let Some(state) = &node.interaction {
    state.set_focus_visible(visible);
  }
  if let Some(element_ref) = &node.element_ref {
    element_ref.set_focus_visible(visible);
  }
}

impl Tree {
  /// Whether the focused element is focus-visible, like CSS `:focus-visible`, and so shows its
  /// `focus_visible_style`; `false` when nothing has focus.
  ///
  /// Focus is visible after keyboard input (Tab, or any key press that is not a bare modifier or a
  /// Control / Alt / Super shortcut) and not after a pointer press; a focus request inherits the last
  /// input's modality, and before any input the modality is pointer. A focused text input is always
  /// focus-visible, and so is a focus asked to be shown (`Ctx::focus_visible`,
  /// [`ElementHandle::focus_visible`](super::ElementHandle::focus_visible)) and the one a layer that takes
  /// the focus puts on a control as it opens after anything but a finger or a pen, until a pointer is
  /// pressed.
  pub fn focus_visible(&self) -> bool {
    let Some(root) = self.root.as_ref() else {
      return false;
    };
    self
      .focused_path
      .as_deref()
      .and_then(|path| find_node_by_path(root, path))
      .is_some_and(Node::is_style_focus_visible)
  }

  /// A key press: switches to keyboard modality unless it is a bare modifier or a shortcut.
  pub(super) fn note_key_press_modality(&mut self, key: &str, ctrl: bool, alt: bool, meta: bool) {
    if is_keyboard_use(key, ctrl, alt, meta) {
      self.set_input_modality(InputModality::Keyboard);
    }
  }

  /// Records the modality of the input being handled and updates the current focus's ring. A press of a pointer
  /// ends the showing of a focus that was shown whatever the last input was.
  pub(super) fn set_input_modality(&mut self, modality: InputModality) {
    let hidden = modality != InputModality::Keyboard && std::mem::take(&mut self.focus_shown);
    if self.input_modality == modality && !hidden {
      return;
    }
    self.input_modality = modality;
    if self.focused_node.is_some() {
      self.refresh_focus_ids();
      self.needs_redraw = true;
    }
  }

  /// The modality of a press of the pointer made now: a finger's or a pen's while one is the pointer, else the
  /// mouse's.
  pub(super) fn pointer_modality(&self) -> InputModality {
    match self.pointer_kind_now() {
      crate::app::events::PointerKind::Mouse => InputModality::Mouse,
      _ => InputModality::Touch,
    }
  }

  /// Moves the focus to `target`, the control a layer that takes the focus puts it on as it opens, and shows it
  /// unless the last input was a finger or a pen.
  pub(super) fn focus_layer_entry(&mut self, target: super::FocusTarget) {
    self.focus_node_as(target, self.input_modality != InputModality::Touch);
  }
}
