//! The page's text selection over a list that builds only the rows near its view. What is selected is kept in the texts
//! themselves, so the rows a selection runs over have to be there for it to be drawn and copied.

use crate::node::{Node, node_kind::NodeKind};

/// A list that builds some of its rows: each a child of the element that holds this, known by its component key.
pub(crate) trait SelectedRows: Send + Sync {
  /// The selection runs over the rows from the key `first` to the key `last`: from the list's first row, or to its
  /// last, where there is none. The list builds those that are not there, and keeps them while the rows at the ends
  /// are in the selection.
  fn select_rows(&self, first: Option<&str>, last: Option<&str>);
}

impl Node {
  /// Whether the page's selection begins in a text of the node or runs over one.
  pub(crate) fn holds_text_selection(&self) -> bool {
    let is_in_selection = match self.node_kind() {
      NodeKind::Text { state, .. } | NodeKind::RichText { state, .. } => state.is_in_selection(),
      #[cfg(feature = "markdown")]
      NodeKind::TextInput { state, .. } => state.document_text().is_some_and(|text| text.is_in_selection()),
      _ => false,
    };
    is_in_selection || self.children().iter().any(Node::holds_text_selection)
  }
}
