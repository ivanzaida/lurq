//! What an assistive tool asks of an element, done: the same as a person's hand would do it.

use super::{Orientation, Role, resolve};
use crate::{
  app::{
    Tree,
    synthetic_input::{self, SyntheticInput},
  },
  core::NodeId,
  node::{node::Node, node_kind::NodeKind},
};

/// What an assistive tool asks of an element of the semantic tree ([`Actions`](super::Actions) says which it
/// takes).
#[derive(Clone, Debug, PartialEq)]
pub enum A11yAction {
  /// Take the focus, shown as the keyboard shows it.
  Focus,
  /// Do what a press does: a button's press, a check box's toggle.
  Click,
  /// Take this text: a text box's.
  SetValue(String),
  /// Take this number: a slider's.
  SetNumber(f64),
  /// Step the value up, as the arrow key does.
  Increment,
  /// Step the value down.
  Decrement,
  /// Open what it opens, where it is closed.
  Expand,
  /// Close what it opens, where it is open.
  Collapse,
  /// Bring it into view.
  ScrollIntoView,
  /// Select a text input's text from `anchor` to `focus`, the caret; at one place, put the caret there.
  SetSelection {
    anchor: super::A11yTextPosition,
    focus: super::A11yTextPosition,
  },
  /// Put this in place of a text input's selection, as typing it does.
  ReplaceSelectedText(String),
}

fn find(node: &Node, id: NodeId) -> Option<&Node> {
  if node.node_id() == id {
    return Some(node);
  }
  node.children().iter().find_map(|child| find(child, id))
}

/// The combobox whose input has `id`, if it is one's.
fn combobox_of(node: &Node, id: NodeId) -> Option<crate::node::select_state::SelectState> {
  for child in node.children() {
    if let NodeKind::Select { state } = child.node_kind()
      && state.is_combobox()
      && find(child, id).is_some()
    {
      return Some(state.clone());
    }
    if let Some(found) = combobox_of(child, id) {
      return Some(found);
    }
  }
  None
}

impl Tree {
  /// Does what an assistive tool asks of the element with `id`. Whether it was done: `false` where the element is
  /// gone, disabled, or takes no such action.
  pub fn perform_accessibility_action(&mut self, id: NodeId, action: A11yAction) -> bool {
    self.refresh_dirty_subtrees_settled();
    let Some(node) = self.root().and_then(|root| find(root.node, id)) else {
      return false;
    };
    // A combobox's input is the combobox to a tool (`tree::Combobox`): what opens and closes is the select it is in.
    if matches!(action, A11yAction::Expand | A11yAction::Collapse)
      && matches!(node.node_kind(), NodeKind::TextInput { .. })
      && let Some(state) = self.root().and_then(|root| combobox_of(root.node, id))
    {
      state.set_open(action == A11yAction::Expand);
      self.request_redraw();
      return true;
    }
    let semantics = resolve::semantics(node);
    let disabled = semantics.disabled == Some(true);
    if disabled && !matches!(action, A11yAction::Focus | A11yAction::ScrollIntoView) {
      return false;
    }
    let focusable = node.is_focusable();
    let invokes = node.button_kind_value().is_some() || !node.events.on_click.is_empty();
    let kind = match node.node_kind() {
      NodeKind::TextInput { state, .. } if !state.is_document() => Kind::TextBox(state.clone()),
      NodeKind::Checkbox { .. } => Kind::CheckBox,
      NodeKind::Slider { state } => Kind::Slider(state.clone()),
      _ => Kind::Other,
    };
    let read_only = semantics.read_only == Some(true);
    let expanded = semantics.expanded;
    let stepped = matches!(semantics.role, Some(Role::Slider | Role::SpinButton | Role::ScrollBar));
    let vertical = semantics.orientation == Some(Orientation::Vertical) || semantics.role == Some(Role::SpinButton);
    let center = self.accessibility_center(id);

    match action {
      A11yAction::Focus => {
        if !focusable {
          return false;
        }
        self.with_handle(id, |mut handle| handle.focus_visible())
      }
      A11yAction::ScrollIntoView => self.with_handle(id, |mut handle| handle.scroll_into_view()),
      A11yAction::Click => self.click_for_assistive_tool(id, invokes, &kind, focusable, center),
      A11yAction::Expand | A11yAction::Collapse => {
        let want = action == A11yAction::Expand;
        match expanded {
          Some(open) if open == want => true,
          Some(_) => self.click_for_assistive_tool(id, invokes, &kind, focusable, center),
          None => false,
        }
      }
      A11yAction::SetValue(text) => match kind {
        // As typing it in place of all there was does: the app hears it as input.
        Kind::TextBox(state) if !read_only => {
          state.select_all();
          state.replace_selection_text(&text, &typed(id));
          self.request_render_for_assistive_tool();
          true
        }
        Kind::Slider(state) => match text.trim().parse::<f32>() {
          Ok(number) => {
            state.set_value_external(number);
            self.request_render_for_assistive_tool();
            true
          }
          Err(_) => false,
        },
        _ => false,
      },
      A11yAction::SetNumber(number) => match kind {
        Kind::Slider(state) => {
          state.set_value_external(number as f32);
          self.request_render_for_assistive_tool();
          true
        }
        Kind::TextBox(state) if !read_only => {
          state.set_value_external(super::words::word_of_number(number).to_string());
          self.request_render_for_assistive_tool();
          true
        }
        _ => false,
      },
      A11yAction::SetSelection { anchor, focus } => match kind {
        Kind::TextBox(state) => {
          let text = super::A11yText::of(&state, (0.0, 0.0), crate::node::transform::Transform2D::IDENTITY);
          let (value, shown) = (state.value(), state.caret_layout_text());
          let at = |position| super::text::value_index(&value, &shown, text.index_of(position));
          state.controller_select(at(anchor), at(focus));
          self.request_render_for_assistive_tool();
          true
        }
        _ => false,
      },
      A11yAction::ReplaceSelectedText(text) => match kind {
        Kind::TextBox(state) if !read_only => {
          state.replace_selection_text(&text, &typed(id));
          self.request_render_for_assistive_tool();
          true
        }
        _ => false,
      },
      A11yAction::Increment | A11yAction::Decrement => {
        let up = action == A11yAction::Increment;
        if let Kind::Slider(_) = kind {
          return self.with_handle(id, |handle| {
            if let Some(mut slider) = handle.as_slider() {
              slider.nudge(if up { 1 } else { -1 });
            }
          });
        }
        if !stepped || !focusable {
          return false;
        }
        // A slider of the design system steps on its arrow keys, as a person steps it.
        let key = match (vertical, up) {
          (true, true) => "ArrowUp",
          (true, false) => "ArrowDown",
          (false, true) => "ArrowRight",
          (false, false) => "ArrowLeft",
        };
        if !self.with_handle(id, |mut handle| handle.focus_visible()) {
          return false;
        }
        synthetic_input::apply(self, &SyntheticInput::key_down(key));
        synthetic_input::apply(self, &SyntheticInput::key_up(key));
        true
      }
    }
  }

  fn with_handle(&mut self, id: NodeId, f: impl FnOnce(crate::app::ElementHandle<'_>)) -> bool {
    match self.element_handle_by_node_id(id) {
      Some(handle) => {
        f(handle);
        true
      }
      None => false,
    }
  }

  /// The middle of the element with `id` as it was last laid out, in the window's physical pixels: where a
  /// pointer would press it.
  fn accessibility_center(&self, id: NodeId) -> Option<(f32, f32)> {
    let [x, y, width, height] = super::tree::locate(self, id)?;
    let scale = self.scale_factor();
    Some(((x + width * 0.5) * scale, (y + height * 0.5) * scale))
  }

  fn request_render_for_assistive_tool(&mut self) {
    self.request_redraw();
  }

  fn click_for_assistive_tool(
    &mut self,
    id: NodeId,
    invokes: bool,
    kind: &Kind,
    focusable: bool,
    center: Option<(f32, f32)>,
  ) -> bool {
    if invokes {
      return self.with_handle(id, |mut handle| handle.click());
    }
    match kind {
      Kind::CheckBox => self.with_handle(id, |handle| {
        if let Some(mut checkbox) = handle.as_checkbox() {
          checkbox.toggle();
        }
      }),
      Kind::TextBox(_) | Kind::Slider(_) => self.with_handle(id, |mut handle| handle.focus_visible()),
      Kind::Other => match center {
        // What answers a press of the pointer, not a click of its own (a press handler, a select's trigger): it
        // is pressed where it is drawn.
        Some((x, y)) => {
          synthetic_input::apply(self, &SyntheticInput::click(x, y));
          true
        }
        None if focusable => self.with_handle(id, |mut handle| handle.focus_visible()),
        None => false,
      },
    }
  }
}

/// What an assistive tool's text is typed as: no key of the keyboard, at the element it is typed into.
fn typed(id: NodeId) -> crate::app::events::KeyboardEvent {
  crate::app::events::KeyboardEvent::new("", "", false, false, false, false, id)
}

enum Kind {
  TextBox(crate::node::node_kind::TextInputState),
  CheckBox,
  Slider(crate::node::node_kind::SliderState),
  Other,
}
