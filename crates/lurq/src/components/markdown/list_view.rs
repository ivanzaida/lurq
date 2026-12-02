//! A list block the app draws itself
//! ([`MarkdownProps::list_view`](super::MarkdownProps::list_view)).

use std::{cell::RefCell, sync::Arc};

use super::document::{self, Scene};
use crate::{
  app::theme::ThemeMarkdown,
  layout::text_style::TextStyle,
  markdown::{MarkdownBlock, MarkdownInline, MarkdownListItem},
  node::Element,
};

pub(super) type MarkdownListView = Arc<dyn Fn(&MarkdownList<'_>) -> Option<Element> + Send + Sync>;

/// A list block of a Markdown document, given to the document's list view.
/// The view draws its items with [`inlines`](Self::inlines) and
/// [`blocks`](Self::blocks), which draw content as the document does: its
/// links are presented, focusable and clickable through the document's hooks
/// and numbered in the order they are drawn.
///
/// What the view returns stands in the document where the list would. Each thing drawn with
/// [`inlines`](Self::inlines) and [`blocks`](Self::blocks) is a document of its own in it: its text is selected
/// and copied with the texts round it, and a copy of the document over the view takes what the view's documents
/// say.
pub struct MarkdownList<'a> {
  pub(super) ordered: bool,
  pub(super) start: Option<u64>,
  pub(super) items: &'a [MarkdownListItem],
  pub(super) style: &'a TextStyle,
  pub(super) theme: &'a ThemeMarkdown,
  pub(super) scene: &'a Scene<'a>,
  pub(super) drawn: &'a ListDrawn,
}

/// What a list view drew of its list so far: where the list is in the text the document shows, and the text of
/// what was drawn, each thing on a line of its own.
pub(super) struct ListDrawn {
  pub(super) said: usize,
  pub(super) text: RefCell<String>,
}

impl std::fmt::Debug for MarkdownList<'_> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("MarkdownList")
      .field("ordered", &self.ordered)
      .field("start", &self.start)
      .field("items", &self.items)
      .finish_non_exhaustive()
  }
}

impl MarkdownList<'_> {
  pub fn ordered(&self) -> bool {
    self.ordered
  }

  /// The number of an ordered list's first item, as the source gives it.
  pub fn start(&self) -> Option<u64> {
    self.start
  }

  pub fn items(&self) -> &[MarkdownListItem] {
    self.items
  }

  /// The text style of the document's body text.
  pub fn style(&self) -> &TextStyle {
    self.style
  }

  /// The Markdown theme the document is drawn with.
  pub fn theme(&self) -> &ThemeMarkdown {
    self.theme
  }

  /// `inlines` in `style`, drawn as the document draws a paragraph: one
  /// text that wraps and selects as one, links in it.
  pub fn inlines(&self, inlines: &[MarkdownInline], style: &TextStyle) -> Element {
    self.document(&[MarkdownBlock::Paragraph(inlines.to_vec())], style)
  }

  /// `blocks`, drawn as the document draws them, in the document's style: an element for each.
  pub fn blocks(&self, blocks: &[MarkdownBlock]) -> Vec<Element> {
    blocks
      .iter()
      .map(|block| self.document(std::slice::from_ref(block), self.style))
      .collect()
  }

  /// `blocks` as a document of their own, in the type `style`: a part of the document the list is of, whose
  /// links, tasks and blocks of code have their place among the document's.
  fn document(&self, blocks: &[MarkdownBlock], style: &TextStyle) -> Element {
    let said = {
      let text = self.drawn.text.borrow();
      self.drawn.said + text.len() + usize::from(!text.is_empty())
    };
    let drawn = document::build(self.scene, blocks, style, &document::Held::new(), said, None);
    let mut text = self.drawn.text.borrow_mut();
    if !text.is_empty() {
      text.push('\n');
    }
    text.push_str(&drawn.text);
    drawn.element
  }
}
