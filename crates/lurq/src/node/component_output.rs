//! What a component slot keeps of its last render (`ChildSlot::rendered` in
//! `app/ctx.rs`), and how an unchanged component's output is put together
//! from it again.
//!
//! A slot keeps its component's own output: the nodes its render built, with
//! a placeholder where it mounted a component of its own. That component's
//! output is in its own slot, so a component rendering again by itself
//! changes no cache above it, and keeping an output copies only the nodes of
//! one component, not the outputs nested in it. When the parent renders again
//! and the component is unchanged, its output is put together from its slot
//! and the slots of the components it mounted; each placeholder takes back
//! what the mounting code put on the root (`outer_decoration.rs`).
//!
//! The root of a component the render was handed (the slot children of
//! `mount_with`, the child a wrapper such as `Draggable` is given) is not a
//! component of this one: it is kept whole, with what this render put on it.
//! When its component renders again by itself afterwards, the output is put
//! together with its fresh render there, as the live tree has it. The
//! component that holds it may render again by itself too, with the element it
//! was handed before that: each root says which render it is of
//! (`Node::component_rendered_at`), and an older one is replaced as the output
//! goes to the live tree (`Ctx::refresh_components`).
//!
//! A component an element declares (`Element::component`) is mounted once
//! its parent's render returned, where nothing can change the node it gives
//! any more. When it is unchanged, what its parent's output holds for it is
//! no copy of its slot's output but a node that stands for it
//! (`Node::held_component`), and the tree, as it puts the parent's output in
//! the place of the old one, moves the component's live nodes over into
//! that node's place: nothing is copied and nothing is freed, and the nodes
//! keep their ids, their state and their layout. The copy from the slot is
//! still what a component not found in the old tree is made of, one found
//! there more than once, one in a modal's or an overlay's declaration, and
//! one whose root the parent decorates otherwise than before.
//!
//! Where a component stood in something that now leaves with an exit
//! animation (`node/presence.rs`), its live nodes go to its new place all the
//! same, and a copy of them that is only painted stays in what leaves
//! (`Node::leave_copy`).

use std::{
  collections::HashMap,
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
};

use super::{
  node::{Node, SyntheticNodeRole},
  presence,
};
use crate::core::{IdGenerator, NodeId};

/// Whether any render of the process ever held a component back. Until one does, no output is searched.
static HELD_IN_USE: AtomicBool = AtomicBool::new(false);

/// What is known of a held component while its parent's output and the old tree are looked through.
#[derive(Default)]
struct Held<'a> {
  /// The node that stands for it in the new output, where there is one such node.
  stands: Option<&'a Node>,
  /// Its root in the old tree, where it is there once.
  root: Option<&'a Node>,
  /// How often it stands in the new output, and how often its root is in the old tree.
  count: (usize, usize),
  /// One of them is in the declaration of a modal or an overlay.
  declared: bool,
}

impl Node {
  /// A placeholder this node's slot cache holds for a child component's
  /// root; never in the live tree.
  pub(crate) fn is_component_slot_placeholder(&self) -> bool {
    self.has_synthetic_role(SyntheticNodeRole::ComponentSlot)
  }

  fn component_slot_placeholder(&self) -> Node {
    let mut placeholder = Node::new();
    placeholder.component_slot_id = self.component_slot_id;
    placeholder.component_key = self.component_key.clone();
    placeholder.outer_decoration = self.outer_decoration.clone();
    placeholder.synthetic_role = Some(SyntheticNodeRole::ComponentSlot);
    placeholder
  }

  /// A copy of this output for its slot to keep: the root of each component
  /// below it that `own` says the rendering component mounted becomes a
  /// placeholder.
  pub(crate) fn clone_own_output(&self, own: &dyn Fn(u64) -> bool) -> Box<Node> {
    Box::new(self.clone_with_component_roots(&mut |root: &Node| {
      own(root.component_slot_id()?).then(|| root.component_slot_placeholder())
    }))
  }

  /// [`Self::clone_for_reuse`], except that `component_root` is asked about
  /// each component root below this node, in children and declarations: the
  /// node it returns stands for that root's whole subtree, and `None` copies
  /// the root like any other node.
  pub(crate) fn clone_with_component_roots(&self, component_root: &mut dyn FnMut(&Node) -> Option<Node>) -> Node {
    let overlay_declaration = self
      .overlay_declaration
      .as_ref()
      .map(|spec| Box::new(spec.clone_with_node(spec.node.clone_below(component_root))));
    let modal_declaration = self
      .modal_declaration
      .as_ref()
      .map(|spec| Box::new(spec.clone_with_node(spec.node.clone_below(component_root))));
    // A plain loop, as `clone_children_for_reuse` has it, for unoptimized
    // builds' stack.
    let mut children = Vec::with_capacity(self.children.len());
    for child in &self.children {
      children.push(child.clone_below(component_root));
    }
    self.clone_around(overlay_declaration, modal_declaration, children)
  }

  /// The components whose roots are in this output, in children and declarations, each with the render its root is
  /// of. One that is only stood for ([`Self::held_component`]) is not among them.
  pub(crate) fn component_renders(&self, renders: &mut HashMap<u64, u64>) {
    if self.is_held_component() {
      return;
    }
    if let Some(slot) = self.component_slot_id() {
      let oldest = renders.entry(slot).or_insert(self.component_rendered_at);
      *oldest = self.component_rendered_at.min(*oldest);
    }
    for child in &self.children {
      child.component_renders(renders);
    }
    if let Some(spec) = self.overlay_declaration.as_deref() {
      spec.node.component_renders(renders);
    }
    if let Some(spec) = self.modal_declaration.as_deref() {
      spec.node.component_renders(renders);
    }
  }

  /// A node that stands, in the output of its parent's render, for the unchanged component in slot `slot`:
  /// see the module.
  pub(crate) fn held_component(slot: u64, key: Option<&str>) -> Node {
    HELD_IN_USE.store(true, Ordering::Relaxed);
    let mut held = Node::new();
    held.set_component_slot_id(slot);
    held.component_key = key.map(Arc::from);
    held.synthetic_role = Some(SyntheticNodeRole::HeldComponent);
    held
  }

  pub(crate) fn is_held_component(&self) -> bool {
    self.has_synthetic_role(SyntheticNodeRole::HeldComponent)
  }

  /// Before this output is matched with `old`, the tree it takes the place of: finds the components it holds
  /// back, and returns the slots of those whose live nodes `old` has and can give
  /// ([`Self::take_held_components_from`]), each with the id of its root there. The others are made here from
  /// their slots' copies, which `cached` gives, so that they are matched with `old` as any fresh output is.
  pub(crate) fn settle_held_components(
    &mut self,
    old: &Node,
    cached: &dyn Fn(u64) -> Option<Box<Node>>,
  ) -> HashMap<u64, NodeId> {
    if !HELD_IN_USE.load(Ordering::Relaxed) {
      return HashMap::new();
    }
    let moved = {
      let mut held = HashMap::new();
      self.find_held(false, &mut held);
      if held.is_empty() {
        return HashMap::new();
      }
      old.find_held_roots(false, &mut held);
      held
        .into_iter()
        .filter(|(_, held)| held.count == (1, 1) && !held.declared)
        .filter_map(|(slot, held)| {
          let (stands, root) = (held.stands?, held.root?);
          stands.same_plain_outer_decoration(root).then_some((slot, root.node_id))
        })
        .collect::<HashMap<u64, NodeId>>()
    };
    self.make_held(&moved, cached);
    moved
  }

  /// After this output was matched with `old`: the live nodes of each component in `moved` leave `old` and
  /// take the place of the node that stood for the component here. Those in what the matching took over from `old`
  /// because it leaves are taken from there, and leave a copy.
  pub(crate) fn take_held_components_from(
    &mut self,
    old: &mut Node,
    moved: HashMap<u64, NodeId>,
    id_gen: &IdGenerator,
    cached: &dyn Fn(u64) -> Option<Box<Node>>,
  ) {
    if moved.is_empty() {
      return;
    }
    let mut taken = HashMap::with_capacity(moved.len());
    old.take_roots(&moved, &mut taken);
    if taken.len() < moved.len() {
      let leaving = presence::began_leaving();
      if !leaving.is_empty() {
        self.take_leaving_roots(&leaving, false, &moved, &mut taken, id_gen);
      }
    }
    self.put_held(&mut taken, &mut moved.len(), cached);
  }

  fn find_held<'a>(&'a self, declared: bool, held: &mut HashMap<u64, Held<'a>>) {
    if self.is_held_component() {
      if let Some(slot) = self.component_slot_id() {
        let entry = held.entry(slot).or_default();
        entry.stands = Some(self);
        entry.count.0 += 1;
        entry.declared |= declared;
      }
      return;
    }
    for child in &self.children {
      child.find_held(declared, held);
    }
    if let Some(spec) = self.overlay_declaration.as_deref() {
      spec.node.find_held(true, held);
    }
    if let Some(spec) = self.modal_declaration.as_deref() {
      spec.node.find_held(true, held);
    }
  }

  fn find_held_roots<'a>(&'a self, declared: bool, held: &mut HashMap<u64, Held<'a>>) {
    if let Some(entry) = self.component_slot_id().and_then(|slot| held.get_mut(&slot)) {
      entry.root = Some(self);
      entry.count.1 += 1;
      entry.declared |= declared;
      return;
    }
    for child in &self.children {
      child.find_held_roots(declared, held);
    }
    if let Some(spec) = self.overlay_declaration.as_deref() {
      spec.node.find_held_roots(true, held);
    }
    if let Some(spec) = self.modal_declaration.as_deref() {
      spec.node.find_held_roots(true, held);
    }
  }

  /// Puts the copy from its slot in the place of every held component that is not in `moved`.
  fn make_held(&mut self, moved: &HashMap<u64, NodeId>, cached: &dyn Fn(u64) -> Option<Box<Node>>) {
    if self.is_held_component() {
      let Some(slot) = self.component_slot_id() else {
        return;
      };
      if moved.contains_key(&slot) {
        return;
      }
      if let Some(mut output) = cached(slot) {
        output.adopt_outer_decoration(self);
        // What it holds back itself is made too: nothing of it was looked for in the old tree.
        output.make_held(&HashMap::new(), cached);
        *self = *output;
      }
      return;
    }
    for child in &mut self.children {
      child.make_held(moved, cached);
    }
    if let Some(spec) = self.overlay_declaration.as_deref_mut() {
      spec.node.make_held(moved, cached);
    }
    if let Some(spec) = self.modal_declaration.as_deref_mut() {
      spec.changed().node.make_held(moved, cached);
    }
  }

  /// The slot of the component whose live root this is, where `moved` has it. The copy of a root in a place that
  /// was leaving and is taken back has the slot too, and is not the root.
  fn moved_slot(&self, moved: &HashMap<u64, NodeId>) -> Option<u64> {
    let slot = self.component_slot_id()?;
    (moved.get(&slot) == Some(&self.node_id)).then_some(slot)
  }

  fn take_roots(&mut self, moved: &HashMap<u64, NodeId>, taken: &mut HashMap<u64, Node>) {
    if let Some(slot) = self.moved_slot(moved) {
      taken.insert(slot, std::mem::take(self));
      return;
    }
    for child in &mut self.children {
      child.take_roots(moved, taken);
    }
  }

  /// [`Self::take_roots`] of the children that began to leave, `leaving`, a copy staying for each root. `leaves`
  /// says that this node is in one of them. Returns whether a root was taken.
  fn take_leaving_roots(
    &mut self,
    leaving: &[NodeId],
    leaves: bool,
    moved: &HashMap<u64, NodeId>,
    taken: &mut HashMap<u64, Node>,
    id_gen: &IdGenerator,
  ) -> bool {
    let leaves = leaves || leaving.contains(&self.node_id);
    if leaves && let Some(slot) = self.moved_slot(moved) {
      taken.insert(slot, self.leave_copy(id_gen));
      return true;
    }
    let mut copied = false;
    for child in &mut self.children {
      copied |= child.take_leaving_roots(leaving, leaves, moved, taken, id_gen);
    }
    if copied {
      self.layout_cache.mark_descendant_dirty();
    }
    copied
  }

  /// Puts the nodes in `taken` in the place of what stands for them, until none of the `left` held components is
  /// left. One that is not in `taken` is made from its slot after all: what only stands for a component never stays
  /// in the tree. Returns whether one was made.
  fn put_held(
    &mut self,
    taken: &mut HashMap<u64, Node>,
    left: &mut usize,
    cached: &dyn Fn(u64) -> Option<Box<Node>>,
  ) -> bool {
    if self.is_held_component() {
      *left = left.saturating_sub(1);
      let Some(mut root) = self.component_slot_id().and_then(|slot| taken.remove(&slot)) else {
        self.make_held(&HashMap::new(), cached);
        return true;
      };
      // A theme of a subtree put on the node that stood for the component is the live root's now.
      if let Some(theme) = self.theme_scope.as_deref() {
        root.set_theme_scope(theme);
      }
      // And so is a direction, or its being gone.
      root.follow_outer_direction(self);
      *self = root;
      return false;
    }
    let mut made = false;
    for child in &mut self.children {
      if *left == 0 {
        break;
      }
      made |= child.put_held(taken, left, cached);
    }
    if made {
      self.layout_cache.mark_descendant_dirty();
    }
    made
  }

  fn clone_below(&self, component_root: &mut dyn FnMut(&Node) -> Option<Node>) -> Node {
    if self.component_slot_id.is_some()
      && let Some(node) = component_root(self)
    {
      return node;
    }
    self.clone_with_component_roots(component_root)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::layout::Alignment;

  #[test]
  fn one_whose_live_nodes_are_not_found_is_made_from_its_slot() {
    let ids = IdGenerator::new();
    let stands = || Node::held_component(7, None);
    let column = |children| Node::column(0.0, Alignment::Start, children);
    let mut output = column(vec![Node::new(), column(vec![stands()])]);
    let cached = |slot: u64| {
      let mut root = column(vec![Node::new()]);
      root.set_component_slot_id(slot);
      Some(Box::new(root))
    };

    let moved = HashMap::from([(7, ids.next())]);
    output.take_held_components_from(&mut column(Vec::new()), moved, &ids, &cached);

    let made = &output.children()[1].children()[0];
    assert!(!made.is_held_component());
    assert_eq!((made.component_slot_id(), made.children().len()), (Some(7), 1));
    assert!(output.layout_cache.is_dirty(), "what holds it is laid out again");
  }
}
