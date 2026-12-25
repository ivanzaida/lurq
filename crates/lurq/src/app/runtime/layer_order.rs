//! The order open layers lie in: the one they opened in, as a browser's top layer holds its dialogs and popovers,
//! whatever their order in the tree. One opened over another is over it: it takes the pointer from it, and Escape,
//! and a dialog takes Tab. An app's search declared in its shell before the page opens over a dialog of the page, and
//! a popup over one that was open.
//!
//! Layers that open together lie in the order of the tree. `WindowChrome`'s layer and those like it (the toasts') are
//! no dialogs and keep their places among the others: one declared last is over every other.

use super::Tree;
use crate::{app::ctx::ModalLayer, core::NodeId, layout::layout_engine::OverlayLayoutRecord};

impl Tree {
  /// Puts the layers among `records`, those of one layout in the order of the tree, in the order they opened. One
  /// that opened in this pass goes over those open before it.
  pub(super) fn stack_in_open_order(&mut self, records: &mut Vec<OverlayLayoutRecord>) {
    let mut slots = Vec::new();
    for (slot, record) in records.iter().enumerate() {
      let Some(origin) = opened_by(record) else {
        continue;
      };
      if let Some(origin) = origin {
        self.layers_met.push(origin);
        if !self.layer_open_order.contains(&origin) {
          self.layer_open_order.push(origin);
        }
      }
      slots.push(slot);
    }
    if slots.len() < 2 {
      return;
    }
    let rank = |record: &OverlayLayoutRecord| {
      let origin = opened_by(record).flatten();
      origin
        .and_then(|origin| self.layer_open_order.iter().position(|open| *open == origin))
        .unwrap_or(usize::MAX)
    };
    let mut stacked = slots.clone();
    // Stable: those of one rank keep the order of the tree.
    stacked.sort_by_key(|&slot| rank(&records[slot]));
    if stacked == slots {
      return;
    }
    let mut taken: Vec<Option<OverlayLayoutRecord>> = std::mem::take(records).into_iter().map(Some).collect();
    let layers: Vec<OverlayLayoutRecord> = stacked.iter().filter_map(|&slot| taken[slot].take()).collect();
    for (&slot, layer) in slots.iter().zip(layers) {
      taken[slot] = Some(layer);
    }
    *records = taken.into_iter().flatten().collect();
  }

  /// Forgets the order of the layers the pass just built did not meet: they closed.
  pub(super) fn forget_closed_layers(&mut self) {
    let met = std::mem::take(&mut self.layers_met);
    self.layer_open_order.retain(|open| met.contains(open));
  }
}

/// The node that declares the layer of `record`, if it has an id yet; none at all for a layer that lies where it is
/// declared.
fn opened_by(record: &OverlayLayoutRecord) -> Option<Option<NodeId>> {
  match record {
    OverlayLayoutRecord::Modal { spec, .. } if spec.layer != ModalLayer::Dialog => None,
    OverlayLayoutRecord::Modal { origin, .. }
    | OverlayLayoutRecord::Overlay { origin, .. }
    | OverlayLayoutRecord::SelectMenu { origin, .. } => Some(*origin),
  }
}
