//! Which way a line runs in the tree being laid out and painted: the app's, given before a pass
//! ([`LayoutEngine::set_direction`]), and a subtree's own where an element says one (`Node::direction_scope`), for
//! as long as the engine is in that element.
//!
//! A node's direction is an input of its layout that the node does not hold: it is the one of the nearest element
//! above that says one. So a layout kept for the node is kept with the direction it was laid out in
//! (`LayoutCache::laid_out_in`), and is served in that direction alone: an element given another direction lays
//! what is in it out again with no walk to mark it, and so does a subtree that is moved under another one.

use super::LayoutEngine;
use crate::{app::theme::Theme, layout::Direction, node::Node};

/// What a layer drawn over the tree takes from the subtree it is declared in: its theme and its direction, where
/// the subtree has its own.
#[derive(Clone, Copy, Default)]
pub(crate) struct LayerScope<'a> {
  pub(crate) theme: Option<&'a Theme>,
  pub(crate) direction: Option<Direction>,
}

impl<'a> LayerScope<'a> {
  /// The scope in `node`: its own theme and direction where it has them, and the ones around it otherwise.
  pub(crate) fn within(self, node: &'a Node) -> Self {
    Self {
      theme: node.theme_scope.as_deref().or(self.theme),
      direction: node.direction_scope.or(self.direction),
    }
  }

  /// Gives what a layer shows the theme and the direction of the subtree the layer is declared in, unless it
  /// carries its own.
  pub(crate) fn put_on(self, content: &mut Node) {
    if content.theme_scope.is_none()
      && let Some(theme) = self.theme
    {
      content.set_theme_scope(theme);
    }
    if let Some(direction) = self.direction {
      content.surround_with_direction(direction);
    }
  }
}

impl LayoutEngine {
  /// Takes the direction a pass starts in: the app's. Changing it marks no node dirty: a layout kept in the other
  /// direction is not served, and [`Self::surroundings_changed`] says a pass is due.
  pub(crate) fn set_direction(&self, direction: Direction) {
    self.direction.set(direction);
  }

  /// Whether the tree is to be laid out again for what is around its nodes and not theirs: a theme some element
  /// carries is at another version than when the tree was last laid out with it, or the direction a pass starts in
  /// is another one than the last pass started in.
  pub(crate) fn surroundings_changed(&self) -> bool {
    self.theme_scopes_changed() || self.direction.get() != self.direction_laid_out.get()
  }

  /// Notes the direction a pass starts in, as it starts.
  pub(super) fn note_direction_laid_out(&self) {
    self.direction_laid_out.set(self.direction.get());
  }

  /// Which way a line runs where the engine is now: in the node being laid out or painted.
  // Read by the passes that place by it, which are not written yet.
  #[allow(dead_code)]
  pub(crate) fn direction(&self) -> Direction {
    self.direction.get()
  }

  /// Enters `node` for laying out or painting it and what is in it: if it says a direction, that is the one read
  /// until [`Self::leave_direction_scope`]. Returns what to give back to it.
  #[inline]
  pub(super) fn enter_direction_scope(&self, node: &Node) -> Option<Direction> {
    let own = node.direction_scope?;
    Some(self.direction.replace(own))
  }

  #[inline]
  pub(super) fn leave_direction_scope(&self, previous: Option<Direction>) {
    if let Some(previous) = previous {
      self.direction.set(previous);
    }
  }
}
