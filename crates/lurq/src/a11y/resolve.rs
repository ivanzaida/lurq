//! What an element is to assistive tools, worked out: what it says of itself ([`Node::said_semantics`]), and what
//! its kind and its state say where it says nothing (a button's name from its text, a check box's state from its
//! value). The DevTools, the MCP server and the semantic tree read it from here alone.

use super::{Role, Semantics, Toggled};
use crate::node::{node::Node, node_kind::NodeKind};

/// What the element is: the role it says, or the one its kind is. `None` for a box that is nothing of itself (a
/// row, a column, a stack), which holds what is something.
pub(crate) fn role(node: &Node) -> Option<Role> {
  if let Some(role) = node.said_semantics().get_role() {
    return Some(role);
  }
  if node.button_kind_value().is_some() {
    return Some(Role::Button);
  }
  match node.node_kind() {
    NodeKind::TextInput { .. } => Some(Role::TextBox),
    NodeKind::Checkbox { .. } => Some(Role::CheckBox),
    NodeKind::Slider { .. } => Some(Role::Slider),
    NodeKind::Select { .. } => Some(Role::ComboBox),
    NodeKind::Text { .. } | NodeKind::RichText { .. } => Some(Role::Text),
    #[cfg(feature = "markdown")]
    NodeKind::InlineLink { .. } => Some(Role::Link),
    // A clickable canvas is a drawing surface, not a button; its items carry the semantics.
    #[cfg(feature = "canvas")]
    NodeKind::Canvas { .. } => Some(Role::Canvas),
    // What is clicked is a button, unless it holds controls of its own: a dialog's panel that keeps a press
    // from its veil is what holds the dialog's buttons, not a button around them.
    _ if (!node.events.on_click.is_empty() || !node.events.on_mouse_click.is_empty())
      && !node.children().iter().any(holds_control) =>
    {
      Some(Role::Button)
    }
    _ => None,
  }
}

/// Whether `node` or something in it is a control of its own: what takes the focus, says its role, or is a button.
fn holds_control(node: &Node) -> bool {
  node.is_focusable()
    || node.button_kind_value().is_some()
    || node.said_semantics().get_role().is_some()
    || node.children().iter().any(holds_control)
}

/// Whether the node is a text: what is read, and names what holds it where nothing else does.
pub(crate) fn is_text(node: &Node) -> bool {
  matches!(node.node_kind(), NodeKind::Text { .. } | NodeKind::RichText { .. })
}

/// Whether the node and all it holds are nothing to assistive tools: it says it is hidden (a watermark's marks, a
/// chart's axis drawn beside what it says).
pub(crate) fn is_hidden(node: &Node) -> bool {
  node.said_semantics().is_hidden()
}

/// The texts in `node` and what it holds, but for what is hidden, in order.
pub(crate) fn texts_within(node: &Node, parts: &mut Vec<String>) {
  if is_hidden(node) {
    return;
  }
  if is_text(node)
    && let Some(text) = node.inspection_text().filter(|text| !text.trim().is_empty())
  {
    parts.push(text);
  }
  for child in node.children() {
    texts_within(child, parts);
  }
}

/// Whether what is a `role` is called by the texts in it where it says no name: ARIA's roles named from their
/// content, but for those that hold more than their own words (a row, a tree's item with its branch).
fn named_by_its_texts(role: Role) -> bool {
  matches!(
    role,
    Role::Button
      | Role::Cell
      | Role::CheckBox
      | Role::ColumnHeader
      | Role::GridCell
      | Role::Heading
      | Role::Link
      | Role::MenuItem
      | Role::MenuItemCheckBox
      | Role::MenuItemRadio
      | Role::Option
      | Role::Radio
      | Role::RowHeader
      | Role::Switch
      | Role::Tab
      | Role::ToolTip
  )
}

/// What the element is called: the name it says; a text input's or a select's placeholder; a text's or a link's
/// words; the texts in a button, an option, a tab, a cell.
pub(crate) fn name(node: &Node) -> Option<String> {
  if let Some(name) = node.said_semantics().get_name() {
    return Some(name.to_owned());
  }
  if let NodeKind::TextInput { state, .. } = node.node_kind() {
    return state.placeholder();
  }
  if is_text(node) {
    return node.inspection_text().filter(|text| !text.trim().is_empty());
  }
  #[cfg(feature = "markdown")]
  if let NodeKind::InlineLink { .. } = node.node_kind() {
    return node.inspection_text().filter(|text| !text.trim().is_empty());
  }
  // A select says what it is for while nothing is chosen, as a text input's placeholder does.
  if let NodeKind::Select { state } = node.node_kind() {
    return state.placeholder().map(|placeholder| placeholder.to_string());
  }
  if role(node).is_some_and(named_by_its_texts) {
    let mut parts = Vec::new();
    texts_within(node, &mut parts);
    let joined = parts.join(" ");
    if !joined.is_empty() {
      return Some(joined);
    }
  }
  None
}

/// What else is said of the element after its name: a field's description or error, a tooltip's text.
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub(crate) fn description(node: &Node) -> Option<String> {
  node.said_semantics().get_description().map(str::to_owned)
}

/// Whether a press of the element does something: a button, what is clicked, a control of a kind of its own.
pub(crate) fn can_invoke(node: &Node) -> bool {
  node.button_kind_value().is_some()
    || !node.events.on_click.is_empty()
    || !node.events.on_mouse_click.is_empty()
    || matches!(
      node.node_kind(),
      NodeKind::TextInput { .. } | NodeKind::Checkbox { .. } | NodeKind::Slider { .. } | NodeKind::Select { .. }
    )
}

/// Whether the pointer over the element does something: opens its tooltip, lights it.
#[cfg_attr(not(feature = "mcp"), allow(dead_code))]
pub(crate) fn can_hover(node: &Node) -> bool {
  !node.events.on_mouse_move.is_empty() || !node.events.on_mouse_enter.is_empty()
}

/// The element's semantics whole: what it says, with what its kind and state say where it does not (its role, a
/// check box's state, a slider's range, a select's being open, its being disabled). Its name is [`name`], worked
/// out apart, since a name from texts within costs a walk.
pub(crate) fn semantics(node: &Node) -> Semantics {
  let mut resolved = node.said_semantics().into_owned();
  if resolved.role.is_none() {
    resolved.role = role(node);
  }
  if resolved.disabled.is_none() && node.is_disabled() {
    resolved.disabled = Some(true);
  }
  // What ARIA's roles are live by themselves: an alert cuts in, a status and a log wait their turn.
  if resolved.live.is_none() {
    resolved.live = match resolved.role {
      Some(Role::Alert) => Some(super::Live::Assertive),
      Some(Role::Status | Role::Log) => Some(super::Live::Polite),
      _ => None,
    };
  }
  match node.node_kind() {
    NodeKind::Checkbox { state } if resolved.checked.is_none() => {
      resolved.checked = Some(Toggled::from(state.is_checked()));
    }
    NodeKind::Slider { state } if !state.is_range() => {
      let (min, max) = state.bounds();
      resolved.value_now.get_or_insert(f64::from(state.value_f32()));
      resolved.value_min.get_or_insert(f64::from(min));
      resolved.value_max.get_or_insert(f64::from(max));
    }
    NodeKind::Select { state } => {
      resolved.expanded.get_or_insert(state.is_open());
      resolved.has_popup.get_or_insert(super::HasPopup::ListBox);
      if resolved.value.is_none() {
        let chosen = state.selected_labels();
        resolved.value = (!chosen.is_empty()).then(|| chosen.join(", ").into());
      }
    }
    NodeKind::TextInput { state, .. } if !state.is_masked() && !state.is_document() && resolved.value.is_none() => {
      resolved.value = Some(state.value().into());
    }
    _ => {}
  }
  // What takes the focus and is no control of a kind (a panel, a surface that hears keys) is a group: what has the
  // focus is always said to be something.
  if resolved.role.is_none() && node.is_focusable() {
    resolved.role = Some(Role::Group);
  }
  resolved
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{
    a11y::Semantics,
    components::{Button, Column, Text},
    node::NodeUpdate,
  };

  #[test]
  fn a_button_is_named_by_its_text() {
    let node = *Button::new("Save").node;
    assert_eq!(role(&node), Some(Role::Button));
    assert_eq!(name(&node).as_deref(), Some("Save"));
  }

  #[test]
  fn what_is_said_stands_over_what_is_worked_out() {
    let node = *Button::new("Save")
      .semantics(Semantics::new(Role::MenuItem).name("Save the file").expanded(false))
      .node;
    assert_eq!(role(&node), Some(Role::MenuItem));
    assert_eq!(name(&node).as_deref(), Some("Save the file"));
    assert_eq!(semantics(&node).expanded, Some(false));
  }

  #[test]
  fn a_box_is_nothing_of_itself_and_hidden_text_names_nothing() {
    let node = Column::new()
      .child(Text::new("Shown"))
      .child(Text::new("Not read").semantics(Semantics::none().hidden(true)))
      .node;
    let node = *node;
    assert_eq!(role(&node), None);
    let mut texts = Vec::new();
    texts_within(&node, &mut texts);
    assert_eq!(texts, ["Shown"]);
  }

  #[test]
  fn describe_in_arias_words_is_kept_without_tooling() {
    let mut node = *Column::new().node;
    NodeUpdate::describe(&mut node, "a11y_role".into(), "tablist".into());
    NodeUpdate::describe(&mut node, "a11y_orientation".into(), "vertical".into());
    let resolved = semantics(&node);
    assert_eq!(resolved.role, Some(Role::TabList));
    assert_eq!(resolved.orientation, Some(crate::a11y::Orientation::Vertical));
  }
}
