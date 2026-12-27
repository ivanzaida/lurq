//! The focus an event's handlers ask for in an open layer. What a popup or a dialog holds is in the tree as a layer the
//! layout builds of what is declared, so what a render has just put there is there only after the next layout: a focus
//! asked for with it waits for that, and does not go to what the layer held before.

use super::{Tree, find_node_by_id};
use crate::{core::NodeId, node::SyntheticNodeRole};

impl Tree {
  /// Whether the element `id` is in an open layer that a render since the last layout may have changed: what is there
  /// is what the layer held before.
  pub(super) fn is_in_stale_layer(&self, id: NodeId) -> bool {
    self.tree_rebuilt_since_layout
      && self
        .root
        .as_ref()
        .filter(|root| root.has_synthetic_role(SyntheticNodeRole::OverlayHost))
        .and_then(|host| host.children().get(1..))
        .is_some_and(|layers| layers.iter().any(|layer| find_node_by_id(layer, id).is_some()))
  }

  /// [`Self::apply_focus_request`] once an event is handled: a focus that goes into a layer is moved at once too, the
  /// layer built by the layout the next frame would run. What follows the event, a command of an Edit menu among it,
  /// is done with the focus where it was asked for.
  pub(super) fn apply_focus_request_after_event(&mut self) {
    self.apply_focus_request();
    if self.focus_waits_for_layers {
      self.lay_out_rebuilt_for_input();
    }
  }
}
