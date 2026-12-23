//! A window's semantic tree: what assistive tools are given of it, node by node, and what changed of it since.

use std::{collections::HashMap, sync::Arc};

use super::{Role, Semantics, resolve};
use crate::{
  app::Tree,
  core::NodeId,
  layout::layout_result::LayoutResult,
  node::{SyntheticNodeRole, node::Node, node_kind::NodeKind, transform::Transform2D},
};

/// What an assistive tool can ask of an element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Actions {
  /// Take the focus.
  pub focus: bool,
  /// Do what a press does: a button's press, a check box's toggle.
  pub click: bool,
  /// Take a value: a text box's text, a slider's number.
  pub set_value: bool,
  /// Step its number up or down: a slider, a spin button.
  pub step: bool,
  /// Open or close what it opens.
  pub expand: bool,
}

/// One element of the semantic tree.
#[derive(Clone, Debug, PartialEq)]
pub struct A11yNode {
  /// The element's id, the same for as long as it is the same element.
  pub id: NodeId,
  /// What it is: what it says, with what its kind says. Its role is `None` only for the tree's root where it says
  /// nothing.
  pub semantics: Semantics,
  /// What it is called: said, or worked out (a button's text).
  pub name: Option<String>,
  /// Where it is drawn, in logical pixels of the window: `[x, y, width, height]`. `None` before its first layout.
  pub bounds: Option<[f32; 4]>,
  pub focusable: bool,
  pub actions: Actions,
  /// The elements in it, in order: what of its descendants is in the tree, with the boxes between left out.
  pub children: Vec<NodeId>,
  /// A text input's text, by lines, with its caret and selection.
  pub text: Option<super::A11yText>,
  /// The elements it controls, of those in the tree: a tab's panel, an open select's list.
  pub controls: Vec<NodeId>,
  /// Of the element that has the focus: the item the keys are on while it keeps the focus (a combo box's highlighted
  /// option), where it is in the tree.
  pub active_descendant: Option<NodeId>,
}

impl A11yNode {
  pub fn role(&self) -> Option<Role> {
    self.semantics.role
  }
}

/// A window's semantic tree: its elements that are something to assistive tools, each with the ones in it. A box
/// that is nothing of itself (a row, a column) is left out and what it holds is put in what holds it; what is
/// hidden is left out with all it holds; what a button, a tab or a check box holds is read as its name, not as
/// elements of its own (ARIA's children presentational).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct A11yTree {
  /// The window's root element; `None` before anything is mounted.
  pub root: Option<NodeId>,
  /// The element that has the focus, if one in the tree has it.
  pub focus: Option<NodeId>,
  pub nodes: HashMap<NodeId, A11yNode>,
}

/// What changed of a tree since another: the elements that are new or not as they were, those that are gone, and
/// where the focus and the root are now. An adapter of the system is given this after each pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct A11yUpdate {
  pub nodes: Vec<A11yNode>,
  pub removed: Vec<NodeId>,
  pub root: Option<NodeId>,
  pub focus: Option<NodeId>,
}

impl A11yUpdate {
  /// Whether nothing changed.
  pub fn is_empty(&self) -> bool {
    self.nodes.is_empty() && self.removed.is_empty()
  }
}

impl A11yTree {
  /// The element with `id`, if it is in the tree.
  pub fn get(&self, id: NodeId) -> Option<&A11yNode> {
    self.nodes.get(&id)
  }

  /// The elements in the tree, from the root down, each before the ones in it.
  pub fn walk(&self) -> Vec<&A11yNode> {
    let mut out = Vec::with_capacity(self.nodes.len());
    let mut stack: Vec<NodeId> = self.root.into_iter().collect();
    while let Some(id) = stack.pop() {
      if let Some(node) = self.nodes.get(&id) {
        out.push(node);
        stack.extend(node.children.iter().rev().copied());
      }
    }
    out
  }

  /// What `newer` changed of this tree: what an adapter that was given this tree is to be given now.
  pub fn update_to(&self, newer: &A11yTree) -> A11yUpdate {
    let mut nodes: Vec<A11yNode> = newer
      .nodes
      .values()
      .filter(|node| self.nodes.get(&node.id) != Some(*node))
      .cloned()
      .collect();
    nodes.sort_by_key(|node| node.id.value());
    let mut removed: Vec<NodeId> = self
      .nodes
      .keys()
      .filter(|id| !newer.nodes.contains_key(id))
      .copied()
      .collect();
    removed.sort_by_key(|id| id.value());
    A11yUpdate {
      nodes,
      removed,
      root: newer.root,
      focus: newer.focus,
    }
  }

  /// The whole tree as an update: what an adapter is given first.
  pub fn as_update(&self) -> A11yUpdate {
    A11yTree::default().update_to(self)
  }

  /// The tree as indented lines, one element a line (`- button "Save" (focused)`): for tests and logs.
  pub fn outline(&self) -> String {
    fn line(tree: &A11yTree, id: NodeId, depth: usize, out: &mut String) {
      let Some(node) = tree.nodes.get(&id) else { return };
      out.push_str(&"  ".repeat(depth));
      out.push_str("- ");
      out.push_str(node.role().map_or("root", Role::as_str));
      if let Some(name) = &node.name {
        out.push_str(&format!(" {name:?}"));
      }
      for (key, value) in super::words::said(&node.semantics) {
        if matches!(&*key, "a11y_role" | "a11y_name") {
          continue;
        }
        out.push_str(&format!(" {}={}", key.trim_start_matches("a11y_"), value));
      }
      if tree.focus == Some(id) {
        out.push_str(" (focused)");
      }
      out.push('\n');
      for child in &node.children {
        line(tree, *child, depth + 1, out);
      }
    }
    let mut out = String::new();
    if let Some(root) = self.root {
      line(self, root, 0, &mut out);
    }
    out
  }
}

/// Whether what `role` holds is read as its name, not as elements of its own: ARIA's roles whose children are
/// presentational.
fn holds_its_name(role: Role) -> bool {
  matches!(
    role,
    Role::Button
      | Role::CheckBox
      | Role::Image
      | Role::Meter
      | Role::MenuItemCheckBox
      | Role::MenuItemRadio
      | Role::Option
      | Role::ProgressBar
      | Role::Radio
      | Role::ScrollBar
      | Role::Separator
      | Role::Slider
      | Role::Switch
      | Role::Tab
  )
}

/// Whether `role` is one of what the keys go over in a list, a menu, a tree or a grid.
fn is_item(role: Role) -> bool {
  matches!(
    role,
    Role::Option
      | Role::MenuItem
      | Role::MenuItemCheckBox
      | Role::MenuItemRadio
      | Role::TreeItem
      | Role::GridCell
      | Role::Row
  )
}

/// What the keys are on in `node`, where the focus is in it: the one it says is active, or the highlighted option of
/// a select that is open.
fn active_in(node: &Node, semantics: &Semantics) -> Option<Arc<str>> {
  if let Some(active) = &semantics.active_descendant {
    return Some(active.clone());
  }
  match node.node_kind() {
    NodeKind::Select { state } if state.is_open() => {
      let highlighted = state.highlighted()?;
      state.labels().get(highlighted).cloned()
    }
    _ => None,
  }
}

/// Whether `node` is an element of the tree of itself, or a box whose content goes to what holds it. A box that
/// says it is live is one: what comes into it is said, as it would not be from the box that holds it.
fn is_element(node: &Node, semantics: &Semantics) -> bool {
  match semantics.role {
    Some(Role::Presentation | Role::Generic) => node.is_focusable() || semantics.live.is_some(),
    Some(_) => true,
    None => node.is_focusable() || node.said_semantics().get_name().is_some() || semantics.live.is_some(),
  }
}

fn actions_of(node: &Node, semantics: &Semantics) -> Actions {
  let disabled = semantics.disabled == Some(true);
  let slider = matches!(node.node_kind(), NodeKind::Slider { .. });
  let text_box = matches!(node.node_kind(), NodeKind::TextInput { state, .. } if !state.is_document());
  Actions {
    focus: node.is_focusable() && !disabled,
    click: resolve::can_invoke(node) && !disabled,
    set_value: (text_box || slider) && !disabled && semantics.read_only != Some(true),
    step: slider && !disabled,
    expand: semantics.expanded.is_some() && !disabled,
  }
}

/// A select that is typed in, as its input says it: a person is in the input, and finds there what the select is.
struct Combobox {
  semantics: Semantics,
  name: Option<String>,
  id: Option<String>,
  open: bool,
}

struct Builder<'t> {
  tree: &'t Tree,
  nodes: HashMap<NodeId, A11yNode>,
  focused: Option<NodeId>,
  /// The elements that have an id of the app's or of a component's, by it: what `controls` names.
  named: HashMap<String, NodeId>,
  /// What the nearest box around says is active in it, while its own is being visited.
  active: Option<Arc<str>>,
  /// What is active for the element that has the focus: what it says, or what the box around it does.
  focused_active: Option<Arc<str>>,
  /// The combobox around what is being visited, until its input is met: what it says, and its name.
  combobox: Option<Combobox>,
  /// The selects that are open, and the lists of options open over the window.
  open_selects: Vec<NodeId>,
  select_menus: Vec<NodeId>,
}

impl<'t> Builder<'t> {
  fn new(tree: &'t Tree) -> Self {
    Self {
      tree,
      nodes: HashMap::new(),
      focused: None,
      named: HashMap::new(),
      active: None,
      focused_active: None,
      combobox: None,
      open_selects: Vec::new(),
      select_menus: Vec::new(),
    }
  }

  /// Puts what the elements say of each other by name (an id, what an item is called) as the elements themselves,
  /// once all of them are there. What is not in the tree is not said: an adapter takes no id it was not given.
  fn relate(&mut self, order: &[NodeId]) {
    let mut controls: Vec<(NodeId, Vec<NodeId>)> = self
      .nodes
      .values()
      .filter_map(|node| Some((node.id, node.semantics.controls.as_deref()?)))
      .map(|(id, ids)| {
        (
          id,
          ids
            .split_whitespace()
            .filter_map(|word| self.named.get(word).copied())
            .collect(),
        )
      })
      .collect();
    // An open select controls its list, which is in a layer over the window: one is open at a time.
    if let ([select], [menu]) = (&*self.open_selects, &*self.select_menus) {
      controls.push((*select, vec![*menu]));
    }
    for (id, controlled) in controls {
      if let Some(node) = self.nodes.get_mut(&id) {
        node.controls = controlled;
      }
    }
    let (Some(focused), Some(active)) = (self.focused, self.focused_active.take()) else {
      return;
    };
    let found = self.active_item(focused, &active, order);
    if let Some(node) = self.nodes.get_mut(&focused) {
      node.active_descendant = found;
    }
  }

  /// The item `active` names for the element `focused`: by its id, else by what it is called, the one that says the
  /// keys are on it first, and of several the first after `focused` in the tree's `order`, where its list is.
  fn active_item(&self, focused: NodeId, active: &str, order: &[NodeId]) -> Option<NodeId> {
    if let Some(id) = self.named.get(active).filter(|id| **id != focused) {
      return Some(*id);
    }
    let from = order.iter().position(|id| *id == focused).unwrap_or(0);
    let (before, after) = order.split_at(from);
    let called = |id: &&NodeId| {
      self
        .nodes
        .get(id)
        .is_some_and(|node| node.name.as_deref() == Some(active) && node.role().is_some_and(is_item))
    };
    let on = |id: &&NodeId| {
      self
        .nodes
        .get(id)
        .is_some_and(|node| node.semantics.active == Some(true))
    };
    let inside = || after.iter().skip(1).chain(before);
    inside()
      .filter(called)
      .find(on)
      .or_else(|| inside().find(called))
      .copied()
  }

  /// Adds `node`'s elements to the tree: `node` itself where it is one, else what it holds; their ids go to `out`.
  fn visit(
    &mut self,
    node: &Node,
    layout: Option<&LayoutResult>,
    abs: (f32, f32),
    inherited: Transform2D,
    out: &mut Vec<NodeId>,
  ) {
    // What says it is hidden, and what is inert (a modal's background, an element taken out of use), is nothing
    // to assistive tools, as an inert element of the web is not.
    if resolve::is_hidden(node) || node.is_inert() {
      return;
    }
    let drawn = match layout {
      Some(layout) => drawn_transform(node, layout, abs, inherited),
      None => inherited,
    };
    let mut semantics = resolve::semantics(node);
    let combobox = match node.node_kind() {
      NodeKind::Select { state } if state.is_combobox() => {
        self.combobox = Some(Combobox {
          semantics: semantics.clone(),
          name: resolve::name(node),
          id: node.element_id().map(str::to_owned),
          open: state.is_open(),
        });
        true
      }
      _ => false,
    };
    // The first input in a combobox is the combobox: it has the focus.
    let input_of = match node.node_kind() {
      NodeKind::TextInput { .. } => self.combobox.take(),
      _ => None,
    };
    let mut name = None;
    if let Some(combobox) = &input_of {
      semantics.role = Some(Role::ComboBox);
      semantics.fill(combobox.semantics.clone());
      name = node
        .said_semantics()
        .get_name()
        .map(str::to_owned)
        .or_else(|| combobox.name.clone());
    }
    let element = !combobox && is_element(node, &semantics);
    let around = self.active.clone();
    if let Some(active) = active_in(node, &semantics) {
      self.active = Some(active);
    }
    let active = self.active.clone();
    let mut children = Vec::new();
    let leaf = element && semantics.role.is_some_and(holds_its_name);
    if !leaf {
      for (index, child) in node.children().iter().enumerate() {
        let child_layout = layout.and_then(|layout| layout.children.get(index));
        let child_abs = match child_layout {
          Some(child_layout) => (abs.0 + child_layout.offset.x, abs.1 + child_layout.offset.y),
          None => abs,
        };
        self.visit(
          child,
          child_layout.map(|child_layout| child_layout.result.as_ref()),
          child_abs,
          drawn,
          &mut children,
        );
      }
    }
    self.active = around;
    if !element {
      out.extend(children);
      return;
    }
    let id = node.node_id();
    if let Some(name) = node.element_id() {
      self.named.entry(name.to_owned()).or_insert(id);
    }
    if let Some(name) = input_of.as_ref().and_then(|combobox| combobox.id.clone()) {
      self.named.entry(name).or_insert(id);
    }
    if input_of.as_ref().is_some_and(|combobox| combobox.open)
      || matches!(node.node_kind(), NodeKind::Select { state } if state.is_open())
    {
      self.open_selects.push(id);
    }
    if node.has_synthetic_role(SyntheticNodeRole::SelectMenu) {
      self.select_menus.push(id);
    }
    let bounds = layout.map(|layout| transformed_box(drawn, [abs.0, abs.1, layout.size.width, layout.size.height]));
    let actions = actions_of(node, &semantics);
    // A text input's text, from where its text is drawn in its box.
    let text = match (node.node_kind(), layout) {
      (NodeKind::TextInput { state, .. }, Some(layout)) => {
        let (x, y) = self.tree.text_input_text_origin(node, state, layout.size);
        Some(super::A11yText::of(state, (abs.0 + x, abs.1 + y), drawn))
      }
      _ => None,
    };
    self.nodes.insert(
      id,
      A11yNode {
        id,
        name: name.or_else(|| resolve::name(node)),
        semantics,
        bounds,
        focusable: actions.focus,
        actions,
        children,
        text,
        controls: Vec::new(),
        active_descendant: None,
      },
    );
    if node.style_state.is_focused() {
      self.focused = Some(id);
      self.focused_active = active;
    }
    out.push(id);
  }
}

/// The ids of what a window says by itself: none of lurq's nodes has one (theirs count up from 1), nor a text
/// run (`accesskit::run_id`).
const ANNOUNCEMENT: u64 = 1 << 62;

/// The place among the root's children of the topmost open modal: the overlay host holds the base tree first,
/// then its layers in the order they stack.
fn top_modal(root: &Node) -> Option<usize> {
  if !root.has_synthetic_role(SyntheticNodeRole::OverlayHost) {
    return None;
  }
  root
    .children()
    .iter()
    .rposition(|child| child.has_synthetic_role(SyntheticNodeRole::Modal))
}

/// How `node` is drawn: its own transform, about its middle, after those of what it is in.
pub(crate) fn drawn_transform(
  node: &Node,
  layout: &LayoutResult,
  abs: (f32, f32),
  inherited: Transform2D,
) -> Transform2D {
  let local = node.effective_transform();
  if local.is_identity() {
    return inherited;
  }
  let middle = [abs.0 + layout.size.width * 0.5, abs.1 + layout.size.height * 0.5];
  inherited.then(&local.around_origin(middle))
}

/// The box that holds `[x, y, width, height]` as `transform` draws it.
pub(crate) fn transformed_box(transform: Transform2D, [x, y, width, height]: [f32; 4]) -> [f32; 4] {
  if transform.is_identity() {
    return [x, y, width, height];
  }
  let corners = [(x, y), (x + width, y), (x, y + height), (x + width, y + height)]
    .map(|(corner_x, corner_y)| transform.transform_point(corner_x, corner_y));
  let left = corners.iter().map(|corner| corner.0).fold(f32::INFINITY, f32::min);
  let top = corners.iter().map(|corner| corner.1).fold(f32::INFINITY, f32::min);
  let right = corners.iter().map(|corner| corner.0).fold(f32::NEG_INFINITY, f32::max);
  let bottom = corners.iter().map(|corner| corner.1).fold(f32::NEG_INFINITY, f32::max);
  [left, top, right - left, bottom - top]
}

/// Where the element with `node_id` is drawn, as it was last laid out: `[x, y, width, height]` in logical pixels of
/// the window.
pub(crate) fn locate(tree: &Tree, node_id: NodeId) -> Option<[f32; 4]> {
  fn walk(
    node: &Node,
    layout: &LayoutResult,
    abs: (f32, f32),
    inherited: Transform2D,
    node_id: NodeId,
  ) -> Option<[f32; 4]> {
    let composed = drawn_transform(node, layout, abs, inherited);
    if node.node_id() == node_id {
      return Some(transformed_box(
        composed,
        [abs.0, abs.1, layout.size.width, layout.size.height],
      ));
    }
    for (index, child) in node.children().iter().enumerate() {
      let child_layout = layout.children.get(index)?;
      if let Some(found) = walk(
        child,
        &child_layout.result,
        (abs.0 + child_layout.offset.x, abs.1 + child_layout.offset.y),
        composed,
        node_id,
      ) {
        return Some(found);
      }
    }
    None
  }
  let root = tree.root()?;
  let layout = tree.last_layout()?;
  walk(root.node, layout, (0.0, 0.0), Transform2D::IDENTITY, node_id)
}

impl Tree {
  /// The window's semantic tree as it was last laid out: what assistive tools are given of it.
  pub fn accessibility_tree(&self) -> A11yTree {
    let Some(root) = self.root() else {
      return A11yTree::default();
    };
    let root = root.node;
    let mut builder = Builder::new(self);
    let layout = self.last_layout();
    // The root is an element of the tree whatever it is: what holds the window's elements.
    let mut children = Vec::new();
    let drawn = match layout {
      Some(layout) => drawn_transform(root, layout, (0.0, 0.0), Transform2D::IDENTITY),
      None => Transform2D::IDENTITY,
    };
    // While a modal is open, what is under it is out of reach, to assistive tools as to the keyboard: the tree
    // holds the topmost modal and the layers over it.
    let from = top_modal(root).unwrap_or(0);
    for (index, child) in root.children().iter().enumerate().skip(from) {
      let child_layout = layout.and_then(|layout| layout.children.get(index));
      let abs = child_layout.map_or((0.0, 0.0), |child_layout| {
        (child_layout.offset.x, child_layout.offset.y)
      });
      builder.visit(
        child,
        child_layout.map(|child_layout| child_layout.result.as_ref()),
        abs,
        drawn,
        &mut children,
      );
    }
    // What the window said by itself is a status of no size at its corner: two of them in turn, so that what is
    // said again is a status that has just come, which a screen reader says.
    if let Some(said) = self.window().announcement() {
      let id = NodeId::from_value(ANNOUNCEMENT | (said.seq & 1));
      builder.nodes.insert(
        id,
        A11yNode {
          id,
          semantics: Semantics::new(Role::Status).live(said.live),
          name: Some(said.text.to_string()),
          bounds: Some([0.0, 0.0, 1.0, 1.0]),
          focusable: false,
          actions: Actions::default(),
          children: Vec::new(),
          text: None,
          controls: Vec::new(),
          active_descendant: None,
        },
      );
      children.push(id);
    }
    let id = root.node_id();
    let semantics = resolve::semantics(root);
    let actions = actions_of(root, &semantics);
    builder.nodes.insert(
      id,
      A11yNode {
        id,
        name: resolve::name(root),
        semantics,
        bounds: layout.map(|layout| [0.0, 0.0, layout.size.width, layout.size.height]),
        focusable: actions.focus,
        actions,
        children,
        text: None,
        controls: Vec::new(),
        active_descendant: None,
      },
    );
    if root.style_state.is_focused() {
      builder.focused = Some(id);
    }
    let mut tree = A11yTree {
      root: Some(id),
      focus: builder.focused,
      nodes: std::mem::take(&mut builder.nodes),
    };
    let order: Vec<NodeId> = tree.walk().into_iter().map(|node| node.id).collect();
    builder.nodes = std::mem::take(&mut tree.nodes);
    builder.relate(&order);
    tree.nodes = builder.nodes;
    tree
  }
}
