//! Runs of paragraphs of a styled input drawn as blocks of their own: a look of the run's, elements of the app's
//! over it and under it, a fold, and colors over its text. What a rich text editor draws a block of code as a
//! `CodeBlock` draws it by, while the lines stay the input's text.

use std::{ops::Range, sync::Arc};

use super::ParagraphStyle;
use crate::layout::text_style::TextStyle;

/// A run of paragraphs of one kind that follow one another, drawn as a block of its own: see
/// [`TextInput::blocks`](crate::components::TextInput::blocks).
#[derive(Clone, PartialEq)]
pub(crate) struct InputBlock {
  /// The paragraphs of the run, by their places among the input's, as the input was built.
  pub(crate) paragraphs: Range<usize>,
  /// How the run's paragraphs are drawn, in place of their kind's look.
  pub(crate) style: ParagraphStyle,
  /// The room the run keeps over its first paragraph, inside its fill, and the child node of the input that
  /// stands in it: a block's bar.
  pub(crate) header: Option<(f32, usize)>,
  /// The room the run keeps under its last shown paragraph, inside its fill, and the child node that stands in
  /// it: the button under a folded block.
  pub(crate) footer: Option<(f32, usize)>,
  /// How many of its paragraphs are shown, where it shows its first ones alone: the others take no room.
  pub(crate) shown: Option<usize>,
  /// The style of ranges of the run's text, in bytes from its start: the colors of a block of code's tokens.
  pub(crate) tokens: Arc<[(Range<usize>, TextStyle)]>,
  /// How long the run's text was that the tokens were found in: they are drawn while it is that long.
  pub(crate) len: usize,
}

/// A block as an input is built with it: the block, and the elements of its header and of its footer, where it
/// has them.
pub(crate) type BuiltBlock = (InputBlock, Option<crate::node::Element>, Option<crate::node::Element>);

impl InputBlock {
  /// Whether the run is still there among paragraphs of `kinds`: all of its paragraphs, each a line of code or of math.
  /// An edit the input was not built again after may have moved it.
  pub(crate) fn holds(&self, kinds: &[super::ParagraphKind]) -> bool {
    !self.paragraphs.is_empty()
      && kinds
        .get(self.paragraphs.clone())
        .is_some_and(|run| run.iter().all(|kind| kind.is_code() || kind.is_math()))
  }

  /// Whether the paragraph at `index` is one the run does not show.
  pub(crate) fn hides(&self, index: usize) -> bool {
    self
      .shown
      .is_some_and(|shown| index >= self.paragraphs.start + shown.max(1))
  }

  /// The last paragraph the run shows.
  pub(crate) fn last_shown(&self) -> usize {
    let count = self
      .shown
      .map_or(self.paragraphs.len(), |shown| shown.max(1).min(self.paragraphs.len()));
    self.paragraphs.start + count - 1
  }
}
