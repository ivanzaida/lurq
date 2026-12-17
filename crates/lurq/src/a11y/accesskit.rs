//! The semantic tree in AccessKit's types: what a window's adapter gives the system's assistive tools (UI
//! Automation on Windows, NSAccessibility on macOS), and what they ask of it back.

use accesskit as ak;

use super::{
  A11yAction, A11yNode, A11yUpdate, AutoComplete, Current, HasPopup, Live, Orientation, Role, Sort, Toggled,
};
use crate::core::NodeId;

/// AccessKit's role of `role`; `root` is the window's own node.
fn role_of(node: &A11yNode, root: bool) -> ak::Role {
  if root {
    return ak::Role::Window;
  }
  let Some(role) = node.semantics.role else {
    return ak::Role::GenericContainer;
  };
  match role {
    Role::Alert => ak::Role::Alert,
    Role::AlertDialog => ak::Role::AlertDialog,
    Role::Application => ak::Role::Application,
    Role::Article => ak::Role::Article,
    Role::Banner => ak::Role::Banner,
    Role::BlockQuote => ak::Role::Blockquote,
    Role::Button => ak::Role::Button,
    Role::Canvas => ak::Role::Canvas,
    Role::Caption => ak::Role::Caption,
    Role::Cell => ak::Role::Cell,
    Role::CheckBox => ak::Role::CheckBox,
    Role::Code => ak::Role::Code,
    Role::ColumnHeader => ak::Role::ColumnHeader,
    Role::ComboBox => ak::Role::ComboBox,
    Role::Complementary => ak::Role::Complementary,
    Role::ContentInfo => ak::Role::ContentInfo,
    Role::Definition => ak::Role::Definition,
    Role::Deletion => ak::Role::ContentDeletion,
    Role::Dialog => ak::Role::Dialog,
    Role::Document => ak::Role::Document,
    Role::Emphasis => ak::Role::Emphasis,
    Role::Feed => ak::Role::Feed,
    Role::Figure => ak::Role::Figure,
    Role::Form => ak::Role::Form,
    Role::Generic | Role::Presentation | Role::Subscript | Role::Superscript => ak::Role::GenericContainer,
    Role::Grid => ak::Role::Grid,
    Role::GridCell => ak::Role::GridCell,
    Role::Group => ak::Role::Group,
    Role::Heading => ak::Role::Heading,
    Role::Image => ak::Role::Image,
    Role::Insertion => ak::Role::ContentInsertion,
    Role::Link => ak::Role::Link,
    Role::List => ak::Role::List,
    Role::ListBox => ak::Role::ListBox,
    Role::ListItem => ak::Role::ListItem,
    Role::Log => ak::Role::Log,
    Role::Main => ak::Role::Main,
    Role::Marquee => ak::Role::Marquee,
    Role::Math => ak::Role::Math,
    Role::Menu => ak::Role::Menu,
    Role::MenuBar => ak::Role::MenuBar,
    Role::MenuItem => ak::Role::MenuItem,
    Role::MenuItemCheckBox => ak::Role::MenuItemCheckBox,
    Role::MenuItemRadio => ak::Role::MenuItemRadio,
    Role::Meter => ak::Role::Meter,
    Role::Navigation => ak::Role::Navigation,
    Role::Note => ak::Role::Note,
    Role::Option => ak::Role::ListBoxOption,
    Role::Paragraph => ak::Role::Paragraph,
    Role::ProgressBar => ak::Role::ProgressIndicator,
    Role::Radio => ak::Role::RadioButton,
    Role::RadioGroup => ak::Role::RadioGroup,
    Role::Region => ak::Role::Region,
    Role::Row => ak::Role::Row,
    Role::RowGroup => ak::Role::RowGroup,
    Role::RowHeader => ak::Role::RowHeader,
    Role::ScrollBar => ak::Role::ScrollBar,
    Role::Search => ak::Role::Search,
    Role::SearchBox => ak::Role::SearchInput,
    // AccessKit has no separator of its own: one that is moved is a splitter, one that is not is nothing of itself.
    Role::Separator if node.actions.focus => ak::Role::Splitter,
    Role::Separator => ak::Role::GenericContainer,
    Role::Slider => ak::Role::Slider,
    Role::SpinButton => ak::Role::SpinButton,
    Role::Status => ak::Role::Status,
    Role::Strong => ak::Role::Strong,
    Role::Switch => ak::Role::Switch,
    Role::Tab => ak::Role::Tab,
    Role::Table => ak::Role::Table,
    Role::TabList => ak::Role::TabList,
    Role::TabPanel => ak::Role::TabPanel,
    Role::Term => ak::Role::Term,
    Role::Text => ak::Role::Label,
    Role::TextBox if node.semantics.multiline == Some(true) => ak::Role::MultilineTextInput,
    Role::TextBox => ak::Role::TextInput,
    Role::Time => ak::Role::Time,
    Role::Timer => ak::Role::Timer,
    Role::ToolBar => ak::Role::Toolbar,
    Role::ToolTip => ak::Role::Tooltip,
    Role::Tree => ak::Role::Tree,
    Role::TreeGrid => ak::Role::TreeGrid,
    Role::TreeItem => ak::Role::TreeItem,
  }
}

fn id(node: NodeId) -> ak::NodeId {
  ak::NodeId(node.value())
}

/// An index of ARIA's, from 1, as AccessKit's count: from 0 for a row's or a column's place, a count as it is.
fn count(value: Option<i32>) -> Option<usize> {
  value.and_then(|value| usize::try_from(value).ok())
}

/// `node` as AccessKit's node, its bounds in the window's physical pixels at `scale`.
fn node_of(node: &A11yNode, root: bool, scale: f64) -> ak::Node {
  let said = &node.semantics;
  let mut out = ak::Node::new(role_of(node, root));
  if let Some(name) = &node.name {
    out.set_label(name.as_str());
  }
  if let Some(description) = &said.description {
    out.set_description(&**description);
  }
  if let Some(text) = &said.role_description {
    out.set_role_description(&**text);
  }
  if let Some(language) = &said.language {
    out.set_language(&**language);
  }
  match (&said.value_text, &said.value) {
    (Some(text), _) | (None, Some(text)) => out.set_value(&**text),
    _ => {}
  }
  if let Some(now) = said.value_now {
    out.set_numeric_value(now);
  }
  if let Some(min) = said.value_min {
    out.set_min_numeric_value(min);
  }
  if let Some(max) = said.value_max {
    out.set_max_numeric_value(max);
  }
  if said.disabled == Some(true) {
    out.set_disabled();
  }
  if said.read_only == Some(true) {
    out.set_read_only();
  }
  if said.required == Some(true) {
    out.set_required();
  }
  if said.invalid == Some(true) {
    out.set_invalid(ak::Invalid::True);
  }
  if said.busy == Some(true) {
    out.set_busy();
  }
  if said.modal == Some(true) {
    out.set_modal();
  }
  if said.multiselectable == Some(true) {
    out.set_multiselectable();
  }
  if let Some(checked) = said.checked.or(said.pressed) {
    out.set_toggled(match checked {
      Toggled::True => ak::Toggled::True,
      Toggled::False => ak::Toggled::False,
      Toggled::Mixed => ak::Toggled::Mixed,
    });
  }
  if let Some(expanded) = said.expanded {
    out.set_expanded(expanded);
  }
  if let Some(selected) = said.selected {
    out.set_selected(selected);
  }
  if let Some(current) = said.current {
    out.set_aria_current(match current {
      Current::Item => ak::AriaCurrent::True,
      Current::Page => ak::AriaCurrent::Page,
      Current::Step => ak::AriaCurrent::Step,
      Current::Location => ak::AriaCurrent::Location,
      Current::Date => ak::AriaCurrent::Date,
      Current::Time => ak::AriaCurrent::Time,
    });
  }
  if let Some(popup) = said.has_popup {
    out.set_has_popup(match popup {
      HasPopup::Menu => ak::HasPopup::Menu,
      HasPopup::ListBox => ak::HasPopup::Listbox,
      HasPopup::Tree => ak::HasPopup::Tree,
      HasPopup::Grid => ak::HasPopup::Grid,
      HasPopup::Dialog => ak::HasPopup::Dialog,
    });
  }
  if let Some(orientation) = said.orientation {
    out.set_orientation(match orientation {
      Orientation::Horizontal => ak::Orientation::Horizontal,
      Orientation::Vertical => ak::Orientation::Vertical,
    });
  }
  if let Some(live) = said.live {
    out.set_live(match live {
      Live::Off => ak::Live::Off,
      Live::Polite => ak::Live::Polite,
      Live::Assertive => ak::Live::Assertive,
    });
  }
  if let Some(sort) = said.sort {
    out.set_sort_direction(match sort {
      Sort::Ascending => ak::SortDirection::Ascending,
      Sort::Descending => ak::SortDirection::Descending,
      Sort::Other => ak::SortDirection::Other,
    });
  }
  if let Some(autocomplete) = said.autocomplete {
    out.set_auto_complete(match autocomplete {
      AutoComplete::Inline => ak::AutoComplete::Inline,
      AutoComplete::List => ak::AutoComplete::List,
      AutoComplete::Both => ak::AutoComplete::Both,
    });
  }
  if let Some(level) = count(said.level) {
    out.set_level(level);
  }
  if let Some(position) = count(said.position_in_set) {
    out.set_position_in_set(position);
  }
  if let Some(size) = count(said.set_size) {
    out.set_size_of_set(size);
  }
  // ARIA counts rows and columns from 1, AccessKit from 0.
  if let Some(row) = count(said.row_index).and_then(|row| row.checked_sub(1)) {
    out.set_row_index(row);
  }
  if let Some(column) = count(said.column_index).and_then(|column| column.checked_sub(1)) {
    out.set_column_index(column);
  }
  if let Some(rows) = count(said.row_count) {
    out.set_row_count(rows);
  }
  if let Some(columns) = count(said.column_count) {
    out.set_column_count(columns);
  }
  if let Some([x, y, width, height]) = node.bounds {
    let (x, y, width, height) = (
      f64::from(x) * scale,
      f64::from(y) * scale,
      f64::from(width) * scale,
      f64::from(height) * scale,
    );
    out.set_bounds(ak::Rect::new(x, y, x + width, y + height));
  }
  let actions = node.actions;
  for (action, takes) in [
    (ak::Action::Focus, actions.focus),
    (ak::Action::Click, actions.click),
    (ak::Action::SetValue, actions.set_value),
    (ak::Action::Increment, actions.step),
    (ak::Action::Decrement, actions.step),
    (ak::Action::Expand, actions.expand && said.expanded == Some(false)),
    (ak::Action::Collapse, actions.expand && said.expanded == Some(true)),
  ] {
    if takes {
      out.add_action(action);
    }
  }
  if !root {
    out.add_action(ak::Action::ScrollIntoView);
  }
  out.set_children(node.children.iter().copied().map(id).collect::<Vec<_>>());
  out
}

/// `update` as AccessKit's, at the window's `scale`. `full` gives the tree's root with it: the first update an
/// adapter is given, and every one after it was given none.
pub(crate) fn tree_update(update: &A11yUpdate, scale: f64, full: bool) -> ak::TreeUpdate {
  let root = update.root;
  let nodes = update
    .nodes
    .iter()
    .map(|node| (id(node.id), node_of(node, Some(node.id) == root, scale)))
    .collect();
  let root_id = root.map_or(ak::NodeId(0), id);
  ak::TreeUpdate {
    nodes,
    tree: full.then(|| {
      let mut tree = ak::TreeInfo::new(root_id);
      tree.toolkit_name = Some("lurq".into());
      tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
      tree
    }),
    tree_id: ak::TreeId::ROOT,
    // The window's own node where nothing in it has the focus, as AccessKit asks.
    focus: update.focus.map_or(root_id, id),
  }
}

/// What AccessKit's `request` asks, as lurq's action and the node it is asked of; `None` for what lurq does not do.
pub(crate) fn action_of(request: &ak::ActionRequest) -> Option<(NodeId, A11yAction)> {
  let target = NodeId::from_value(request.target_node.0);
  let action = match request.action {
    ak::Action::Focus => A11yAction::Focus,
    ak::Action::Click => A11yAction::Click,
    ak::Action::Increment => A11yAction::Increment,
    ak::Action::Decrement => A11yAction::Decrement,
    ak::Action::Expand => A11yAction::Expand,
    ak::Action::Collapse => A11yAction::Collapse,
    ak::Action::ScrollIntoView => A11yAction::ScrollIntoView,
    ak::Action::SetValue => match &request.data {
      Some(ak::ActionData::Value(text)) => A11yAction::SetValue(text.to_string()),
      Some(ak::ActionData::NumericValue(number)) => A11yAction::SetNumber(*number),
      _ => return None,
    },
    _ => return None,
  };
  Some((target, action))
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{
    a11y::{A11yTree, Actions, Semantics},
    core::IdGenerator,
  };

  fn node(id: NodeId, semantics: Semantics, children: Vec<NodeId>) -> A11yNode {
    A11yNode {
      id,
      name: None,
      semantics,
      bounds: Some([10.0, 20.0, 30.0, 40.0]),
      focusable: false,
      actions: Actions::default(),
      children,
    }
  }

  #[test]
  fn the_whole_tree_has_its_root_a_window_and_its_bounds_in_physical_pixels() {
    let ids = IdGenerator::new();
    let (root, save) = (ids.next(), ids.next());
    let mut button = node(save, Semantics::new(Role::Button).expanded(false), Vec::new());
    button.name = Some("Save".into());
    button.actions = Actions {
      focus: true,
      click: true,
      expand: true,
      ..Actions::default()
    };
    let tree = A11yTree {
      root: Some(root),
      focus: None,
      nodes: [(root, node(root, Semantics::none(), vec![save])), (save, button)].into(),
    };
    let update = tree_update(&tree.as_update(), 1.5, true);
    assert_eq!(
      update.tree.as_ref().map(|tree| tree.root),
      Some(ak::NodeId(root.value()))
    );
    assert_eq!(update.focus, ak::NodeId(root.value()), "nothing focused: the window");
    let (_, window) = update.nodes.iter().find(|(id, _)| id.0 == root.value()).unwrap();
    assert_eq!(window.role(), ak::Role::Window);
    assert_eq!(window.children(), [ak::NodeId(save.value())]);
    let (_, save_node) = update.nodes.iter().find(|(id, _)| id.0 == save.value()).unwrap();
    assert_eq!(save_node.role(), ak::Role::Button);
    assert_eq!(save_node.label(), Some("Save"));
    assert_eq!(save_node.is_expanded(), Some(false));
    assert_eq!(save_node.bounds(), Some(ak::Rect::new(15.0, 30.0, 60.0, 90.0)));
    assert!(save_node.supports_action(ak::Action::Click));
    assert!(save_node.supports_action(ak::Action::Expand));
    assert!(
      !save_node.supports_action(ak::Action::Collapse),
      "closed: it can only be opened"
    );
  }

  #[test]
  fn an_update_gives_no_tree_and_rows_count_from_zero() {
    let ids = IdGenerator::new();
    let (root, cell) = (ids.next(), ids.next());
    let update = A11yUpdate {
      nodes: vec![node(
        cell,
        Semantics::new(Role::GridCell).row_index(3).column_index(1),
        Vec::new(),
      )],
      removed: Vec::new(),
      root: Some(root),
      focus: Some(cell),
    };
    let update = tree_update(&update, 1.0, false);
    assert!(update.tree.is_none());
    assert_eq!(update.focus, ak::NodeId(cell.value()));
    let (_, cell_node) = &update.nodes[0];
    assert_eq!((cell_node.row_index(), cell_node.column_index()), (Some(2), Some(0)));
  }

  #[test]
  fn what_a_tool_asks_is_lurqs_action() {
    let request = |action, data| ak::ActionRequest {
      action,
      target_tree: ak::TreeId::ROOT,
      target_node: ak::NodeId(7),
      data,
    };
    assert_eq!(
      action_of(&request(
        ak::Action::SetValue,
        Some(ak::ActionData::Value("Ivan".into()))
      )),
      Some((NodeId::from_value(7), A11yAction::SetValue("Ivan".into())))
    );
    assert_eq!(
      action_of(&request(ak::Action::SetValue, Some(ak::ActionData::NumericValue(3.0)))),
      Some((NodeId::from_value(7), A11yAction::SetNumber(3.0)))
    );
    assert_eq!(
      action_of(&request(ak::Action::Click, None)).map(|(_, action)| action),
      Some(A11yAction::Click)
    );
    assert_eq!(action_of(&request(ak::Action::ShowTooltip, None)), None);
  }
}
