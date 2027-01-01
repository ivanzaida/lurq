//! The keyframe animations of a node, and how the content of a layer leaves.
//!
//! A node plays its animation from when it mounts: that is how the content
//! of an `Overlay`, a `Popup` or a `Modal` enters. A node can also name the
//! animation it leaves with. When a layer closes, the tree keeps what the
//! layer showed for as long as the longest exit animation in it lasts
//! (`app/runtime/leaving_layers.rs`): each node with one plays it, and the
//! rest stay as they were. A layer with no exit animation in it is gone in
//! the pass that closes it, as before.
//!
//! A child of a container with presence (`.presence()`) leaves the same way.
//! A render that no longer has the child among the container's keeps the
//! child's node where it was (`Node::take_leaving_children`, in the walk that
//! carries node ids over), in flow, until its exit animation ends. Only a
//! child the container can tell from its siblings is kept, one with a key or
//! an id: children without one are matched by their place, and a place whose
//! content changed and a place that was removed look the same. A child that
//! comes back while it leaves, the same key or id among the container's
//! children again, ends its leaving at once: the one leaving goes, and the one
//! that came back enters, so that the two are never there together (a panel
//! opened again while its rows fade out holds its rows once).

use std::{
  cell::RefCell,
  num::NonZeroU64,
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
  time::Duration,
};

use super::{
  interaction_state::InteractionState,
  node::{HitTestBehavior, Node, SyntheticNodeRole},
  node_kind::NodeKind,
};
use crate::{
  animation::{Animation, AnimationFillMode, AnimationIterationCount},
  core::{IdGenerator, NodeId},
  layout::layout_kind::LayoutKind,
};

/// Whether any node of the process was ever given an exit animation. Until one is, reconciling a tree has
/// no leaving child to look for.
static EXIT_ANIMATIONS_IN_USE: AtomicBool = AtomicBool::new(false);

fn exit_animations_in_use() -> bool {
  EXIT_ANIMATIONS_IN_USE.load(Ordering::Relaxed)
}

thread_local! {
  /// The children that reconciling a tree found removed and kept, until the tree that reconciled takes
  /// them (`take_began_leaving`) to start their exit animations. A tree reconciles and takes on one thread,
  /// one after the other.
  static BEGAN_LEAVING: RefCell<Vec<NodeId>> = const { RefCell::new(Vec::new()) };
  /// The children that were leaving and came back, gone with the tree a render replaced: the tree forgets
  /// their leaving (`take_ended_leaving`), and does not look for them when their time is up. Each with the ids of
  /// the nodes that were leaving in it.
  static ENDED_LEAVING: RefCell<Vec<(NodeId, Vec<NodeId>)>> = const { RefCell::new(Vec::new()) };
  /// The nodes that went on elsewhere out of what leaves, each with the copy left there ([`Node::leave_copy`]).
  static COPIED: RefCell<Vec<(NodeId, NodeId)>> = const { RefCell::new(Vec::new()) };
}

/// The children kept so far that the tree has not taken yet.
pub(crate) fn began_leaving() -> Vec<NodeId> {
  if !exit_animations_in_use() {
    return Vec::new();
  }
  BEGAN_LEAVING.with(|began| began.borrow().clone())
}

/// The nodes copied since the last call, each with its copy: see [`Node::leave_copy`].
pub(crate) fn take_copied() -> Vec<(NodeId, NodeId)> {
  if !exit_animations_in_use() {
    return Vec::new();
  }
  COPIED.with(|copied| std::mem::take(&mut *copied.borrow_mut()))
}

/// The children kept since the last call: see [`Node::take_leaving_children`].
pub(crate) fn take_began_leaving() -> Vec<NodeId> {
  // A process with no exit animation has kept nothing, and does not pay for the thread's list.
  if !exit_animations_in_use() {
    return Vec::new();
  }
  BEGAN_LEAVING.with(|began| std::mem::take(&mut *began.borrow_mut()))
}

/// The children that came back while they were leaving, since the last call, each with the ids in it: see
/// [`Node::take_leaving_children`].
pub(crate) fn take_ended_leaving() -> Vec<(NodeId, Vec<NodeId>)> {
  if !exit_animations_in_use() {
    return Vec::new();
  }
  ENDED_LEAVING.with(|ended| std::mem::take(&mut *ended.borrow_mut()))
}

/// The animation a node plays, and the one it leaves with.
#[derive(Clone)]
pub(crate) struct NodeAnimations {
  pub(crate) play: Option<Animation>,
  pub(crate) exit: Option<Animation>,
  /// What a node that leaves was known by, it and the nodes in it, until it has left: what it is found by if it
  /// comes back (`Node::end_leaving`).
  pub(crate) left: Option<Box<Forgotten>>,
}

/// The names a node that leaves gives up (`Node::turn_into_leaving_layer`), each node's by its id, and the role its
/// root had: what it takes back if it comes back while it leaves.
#[derive(Clone, Default)]
pub(crate) struct Forgotten {
  role: Option<SyntheticNodeRole>,
  names: Vec<(NodeId, Names)>,
}

#[derive(Clone)]
struct Names {
  element_id: Option<Arc<str>>,
  component_key: Option<Arc<str>>,
  component_slot_id: Option<NonZeroU64>,
}

impl Forgotten {
  /// The key and the id its root had.
  pub(crate) fn known_as(&self) -> (Option<Arc<str>>, Option<Arc<str>>) {
    self
      .names
      .first()
      .map(|(_, names)| (names.component_key.clone(), names.element_id.clone()))
      .unwrap_or_default()
  }

  /// The slot of the component its root was the root of.
  fn slot(&self) -> Option<NonZeroU64> {
    self.names.first()?.1.component_slot_id
  }
}

impl Node {
  pub(crate) fn set_animation(&mut self, spec: Animation) {
    self.animations_mut().play = Some(spec);
    self.layout_cache.invalidate();
  }

  pub(crate) fn set_exit_animation(&mut self, spec: Animation) {
    self.animations_mut().exit = Some(spec);
    EXIT_ANIMATIONS_IN_USE.store(true, Ordering::Relaxed);
  }

  /// Whether the container keeps a child that is removed from it until the child's exit animation ends:
  /// `.presence()`.
  pub(crate) fn keeps_leaving_children(&self) -> bool {
    self.rare_style.presence
  }

  /// A child a container with presence keeps when it is removed: one the container can tell from its
  /// siblings, by a key or an id, that has an exit animation of its own.
  fn leaves_with_an_animation(&self) -> bool {
    (self.component_key.is_some() || self.element_id.is_some())
      && self
        .animation
        .as_deref()
        .is_some_and(|animations| animations.exit.is_some())
  }

  /// Takes out of this node, the one a render replaces, the children that go on being drawn in `new`, the
  /// node that replaces it: the ones already leaving, and, where `new` has presence, the ones that leave
  /// with an animation and are no longer among its children. Each comes with the place it had. The second
  /// kind is noted for the tree to start their exit animations (`take_began_leaving`). A child leaving that
  /// is among `new`'s children again stays in this node, to go with it, and is noted for the tree to forget
  /// its leaving (`take_ended_leaving`).
  pub(crate) fn take_leaving_children(&mut self, new: &Node) -> Vec<(usize, Node)> {
    if !exit_animations_in_use() {
      return Vec::new();
    }
    let keeps = new.keeps_leaving_children();
    let among_new = |key: &Option<Arc<str>>, id: &Option<Arc<str>>, slot: Option<NonZeroU64>| {
      new.children.iter().any(|kept| {
        // What stands for an unchanged component has not the names that its render gave its root.
        if kept.is_held_component() {
          return kept.component_slot_id == slot;
        }
        &kept.component_key == key && &kept.element_id == id
      })
    };
    // A leaving child no longer has its names: it is known by the ones it left with.
    let comes_back = |child: &Node| {
      keeps
        && child.left_as().is_some_and(|forgotten| {
          let (key, id) = forgotten.known_as();
          (key.is_some() || id.is_some()) && among_new(&key, &id, forgotten.slot())
        })
    };
    let leaves = |child: &Node| {
      (child.is_leaving_layer() && !comes_back(child))
        || (keeps
          && !child.is_leaving_layer()
          && child.leaves_with_an_animation()
          && !among_new(&child.component_key, &child.element_id, child.component_slot_id))
    };
    // One that comes back takes back its names and is continued by the child that came back, as a child of the
    // render before is.
    for child in self.children.iter_mut() {
      if comes_back(child) {
        let mut ids = Vec::new();
        child.subtree_ids(&mut ids);
        ENDED_LEAVING.with(|ended| ended.borrow_mut().push((child.node_id, ids)));
        child.end_leaving();
      }
    }
    if !self.children.iter().any(leaves) {
      return Vec::new();
    }
    let mut taken = Vec::new();
    let mut staying = Vec::with_capacity(self.children.len());
    for (index, child) in std::mem::take(&mut self.children).into_iter().enumerate() {
      if !leaves(&child) {
        staying.push(child);
        continue;
      }
      if !child.is_leaving_layer() {
        BEGAN_LEAVING.with(|began| began.borrow_mut().push(child.node_id));
      }
      taken.push((index, child));
    }
    self.children = staying;
    taken
  }

  /// Puts the children [`Self::take_leaving_children`] took back among this node's, each at the place it
  /// had, or at the end when fewer children are left.
  pub(crate) fn keep_leaving_children(&mut self, leaving: Vec<(usize, Node)>) {
    if leaving.is_empty() {
      return;
    }
    for (index, child) in leaving {
      self.children.insert(index.min(self.children.len()), child);
    }
    self.layout_cache.invalidate();
  }

  /// Takes this node out of what leaves, for it to go on elsewhere, and leaves a copy of it there that is only
  /// painted. Where this node is itself the child that leaves, the copy is that child now.
  pub(crate) fn leave_copy(&mut self, id_gen: &IdGenerator) -> Node {
    let mut copy = self.clone_for_reuse();
    copy.assign_ids(id_gen);
    COPIED.with(|copied| copy.only_paint(self, &mut copied.borrow_mut()));
    BEGAN_LEAVING.with(|began| {
      for id in began.borrow_mut().iter_mut().filter(|id| **id == self.node_id) {
        *id = copy.node_id;
      }
    });
    std::mem::replace(self, copy)
  }

  /// Takes from this copy of `live` what would make it more than a picture: its layers, its refs and the states
  /// that the two share.
  fn only_paint(&mut self, live: &Node, copied: &mut Vec<(NodeId, NodeId)>) {
    copied.push((live.node_id, self.node_id));
    self.layout_neutral = live.is_overlay_declaration();
    self.overlay_declaration = None;
    self.modal_declaration = None;
    self.dropdown_anchor = None;
    self.element_ref = None;
    self.interaction = None;
    self.style_state = InteractionState::new();
    self.autofocus = false;
    match &mut self.node_kind {
      NodeKind::TextInput { state, .. } => *state = state.painted_copy(),
      NodeKind::Select { state } => *state = state.painted_copy(),
      _ => {}
    }
    if let LayoutKind::ScrollModifier { state, given, .. } = &mut self.layout_kind {
      (*state, *given) = (state.painted_copy(), None);
    }
    for (child, live) in self.children.iter_mut().zip(&live.children) {
      child.only_paint(live, copied);
    }
  }

  /// Whether a child somewhere under this node is leaving.
  pub(crate) fn holds_leaving_child(&self) -> bool {
    exit_animations_in_use()
      && self
        .children
        .iter()
        .any(|child| child.is_leaving_layer() || child.holds_leaving_child())
  }

  /// The children of this node, the one a render replaces, that the render's children are matched with:
  /// all of them but the ones already leaving, which no child continues. `None` where none is leaving.
  pub(crate) fn children_to_match(&self) -> Option<Vec<&Node>> {
    (exit_animations_in_use() && self.children.iter().any(Node::is_leaving_layer))
      .then(|| self.children.iter().filter(|child| !child.is_leaving_layer()).collect())
  }

  fn animations_mut(&mut self) -> &mut NodeAnimations {
    self.animation.get_or_insert_with(|| {
      Box::new(NodeAnimations {
        play: None,
        exit: None,
        left: None,
      })
    })
  }

  /// The animation the node plays now.
  pub(crate) fn playing_animation(&self) -> Option<&Animation> {
    self.animation.as_deref()?.play.as_ref()
  }

  /// Whether the node or one below it plays a keyframe animation or leaves
  /// with one.
  pub(crate) fn has_keyframe_animation(&self) -> bool {
    self.animation.is_some() || self.children.iter().any(Node::has_keyframe_animation)
  }

  /// Whether the node or one below it has an exit animation.
  pub(crate) fn has_exit_animation(&self) -> bool {
    self
      .animation
      .as_deref()
      .is_some_and(|animations| animations.exit.is_some())
      || self.children.iter().any(Node::has_exit_animation)
  }

  /// Turns the subtree to its exit animations: each node that has one plays
  /// it from its start in place of what it played, and `restarted` is told of
  /// the node, whose runs the animation engine forgets. Returns how long the
  /// longest of them takes, `None` when the subtree has none that takes any
  /// time.
  pub(crate) fn begin_exit(&mut self, restarted: &mut dyn FnMut(NodeId)) -> Option<Duration> {
    let mut longest = None;
    if let Some(animations) = self.animation.as_deref_mut()
      // The exit stays the node's: a node taken back while it leaves and then removed leaves with it again.
      && let Some(mut exit) = animations.exit.clone()
    {
      // Shorter exits of the layer hold their last pose until the longest ends.
      exit.fill_mode = match exit.fill_mode {
        AnimationFillMode::None | AnimationFillMode::Forwards => AnimationFillMode::Forwards,
        AnimationFillMode::Backwards | AnimationFillMode::Both => AnimationFillMode::Both,
      };
      if exit.iteration_count == AnimationIterationCount::Infinite {
        exit.iteration_count = AnimationIterationCount::Count(1.0);
      }
      longest = Some(exit.total_time());
      animations.play = Some(exit);
      restarted(self.node_id);
      self.layout_cache.invalidate();
    }
    for child in &mut self.children {
      longest = longest.max(child.begin_exit(restarted));
    }
    longest.filter(|time| !time.is_zero())
  }

  /// Makes the root of a layer that is leaving something the tree only
  /// paints: no pointer reaches it, Tab passes it by, it is no modal, no
  /// lookup by id or by element ref finds what is in it, and no component
  /// that renders again puts its output there.
  pub(crate) fn turn_into_leaving_layer(&mut self) {
    // What it gives up is kept, for it to be found again if it comes back while it leaves.
    let mut forgotten = Forgotten {
      role: self.synthetic_role,
      names: Vec::new(),
    };
    self.set_synthetic_role(SyntheticNodeRole::LeavingLayer);
    self.hit_test = HitTestBehavior::None;
    self.forget_names(&mut forgotten.names);
    self.animations_mut().left = Some(Box::new(forgotten));
  }

  /// What a leaving node was known by: `None` for one that is not leaving.
  pub(crate) fn left_as(&self) -> Option<&Forgotten> {
    if !self.is_leaving_layer() {
      return None;
    }
    self.animation.as_deref()?.left.as_deref()
  }

  /// Ends the leaving of a node that comes back while it leaves: it takes back its names, its role and the
  /// pointer, for the node that comes back in its place to continue it, its state and its ids, as a node of the
  /// render before continues. Its exit plays no more.
  pub(crate) fn end_leaving(&mut self) {
    let Some(forgotten) = self
      .animation
      .as_deref_mut()
      .and_then(|animations| animations.left.take())
    else {
      return;
    };
    self.synthetic_role = forgotten.role;
    self.hit_test = HitTestBehavior::default();
    let names: std::collections::HashMap<NodeId, Names> = forgotten.names.into_iter().collect();
    self.take_back_names(&names);
  }

  fn take_back_names(&mut self, names: &std::collections::HashMap<NodeId, Names>) {
    if let Some(known) = names.get(&self.node_id) {
      self.element_id = known.element_id.clone();
      self.component_key = known.component_key.clone();
      self.component_slot_id = known.component_slot_id;
    }
    for child in &mut self.children {
      child.take_back_names(names);
    }
  }

  /// The ids of this node and of every node in it.
  pub(crate) fn subtree_ids(&self, ids: &mut Vec<NodeId>) {
    if self.node_id.is_assigned() {
      ids.push(self.node_id);
    }
    for child in &self.children {
      child.subtree_ids(ids);
    }
  }

  fn forget_names(&mut self, kept: &mut Vec<(NodeId, Names)>) {
    kept.push((
      self.node_id,
      Names {
        element_id: self.element_id.clone(),
        component_key: self.component_key.clone(),
        component_slot_id: self.component_slot_id,
      },
    ));
    self.element_id = None;
    self.component_key = None;
    // The component that rendered this may still be mounted, for the layer when it opens again; what it renders
    // next is not this layer's.
    self.component_slot_id = None;
    self.outer_decoration = None;
    // A canvas draws through its ref, which gets the canvas back when the layer is dropped.
    if !self.draws_canvas() {
      self.element_ref = None;
    }
    for child in &mut self.children {
      child.forget_names(kept);
    }
  }

  fn draws_canvas(&self) -> bool {
    #[cfg(feature = "canvas")]
    {
      matches!(self.node_kind(), super::node_kind::NodeKind::Canvas { .. })
    }
    #[cfg(not(feature = "canvas"))]
    {
      false
    }
  }

  /// A layer the tree keeps on screen while its exit animations play.
  pub(crate) fn is_leaving_layer(&self) -> bool {
    self.has_synthetic_role(SyntheticNodeRole::LeavingLayer)
  }
}
