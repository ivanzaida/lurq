//! A selection of the page's texts that runs from one to another, as it goes on being that where texts come between
//! the two: a virtualized list builds the rows it runs over that were never in view, and they are selected with the
//! rest.

use super::{
  TextSelectionDrag, Tree, collect_selectable_text_range_nodes, find_node_by_path, find_path_by_id,
  set_selectable_text_range,
};
use crate::{core::NodeId, node::Node};

/// The texts at the two ends of a selection, in the order it was made.
#[derive(Clone, Copy)]
pub(super) struct SelectedTexts {
  start: NodeId,
  end: NodeId,
}

/// Selects from the byte `anchor` of the text `start` to the byte `caret` of the text `end`, with every text between.
pub(super) fn select_texts(root: &Node, start: NodeId, anchor: usize, end: NodeId, caret: usize) -> SelectedTexts {
  set_selectable_text_range(root, start, anchor, end, caret);
  tell_lists(root, start, end);
  SelectedTexts { start, end }
}

impl Tree {
  /// Draws the selection of `drag` on to the point `(x, y)`.
  pub(super) fn drag_selection_to(&mut self, drag: &TextSelectionDrag, x: f32, y: f32) {
    let (Some(root), Some(layout)) = (&self.root, &self.last_layout) else {
      drag.update(x, y);
      return;
    };
    if let Some(texts) = drag.update_with_tree(root, layout, x, y, &self.layout_engine.radii()) {
      self.selected_texts = Some(texts);
    }
  }

  /// After a layout of a tree that was built again: selects what came between the two ends of the selection.
  pub(super) fn select_texts_between(&mut self) {
    let (Some(root), Some(SelectedTexts { start, end })) = (&self.root, self.selected_texts) else {
      return;
    };
    let mut nodes = Vec::new();
    collect_selectable_text_range_nodes(root, &mut nodes);
    let place = |id: NodeId| {
      nodes
        .iter()
        .position(|node| node.id == id && node.state.is_in_selection())
    };
    let (Some(start), Some(end)) = (place(start), place(end)) else {
      // The selection is gone, or is another.
      self.selected_texts = None;
      return;
    };
    for node in nodes.iter().take(start.max(end)).skip(start.min(end) + 1) {
      if !node.state.is_in_selection() {
        node.state.set_selection_indices(&node.value, 0, node.value.len());
        self.cached_render_list = None;
      }
    }
  }
}

/// Tells every list that builds only some of its rows, and that the text `start` or the text `end` is in, which of
/// its rows the selection between the two runs over.
fn tell_lists(root: &Node, start: NodeId, end: NodeId) {
  let (Some(start), Some(end)) = (find_path_by_id(root, start), find_path_by_id(root, end)) else {
    return;
  };
  let (first, last) = if start <= end { (start, end) } else { (end, start) };
  let row_key = |path: &[usize], depth: usize| {
    let row = find_node_by_path(root, path.get(..=depth)?)?;
    row.component_key().map(str::to_owned)
  };
  let shared = first.iter().zip(&last).take_while(|(a, b)| a == b).count();
  // A list where the two paths part has each end in a row of its own. A list further down has one of the ends, and the
  // selection goes on out of it. In a list above both are in one row.
  for (path, is_first) in [(&first, true), (&last, false)] {
    for depth in shared..path.len() {
      let Some(rows) = find_node_by_path(root, &path[..depth]).and_then(|list| list.rare.selected_rows.clone()) else {
        continue;
      };
      let own = row_key(path, depth);
      if depth > shared {
        match is_first {
          true => rows.select_rows(own.as_deref(), None),
          false => rows.select_rows(None, own.as_deref()),
        }
      } else if is_first {
        rows.select_rows(own.as_deref(), row_key(&last, depth).as_deref());
      }
    }
  }
}
