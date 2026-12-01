//! A paragraph of rich text set by the engine a text input sets its text with.
//!
//! A `RichText` leaf is shaped and wrapped by the glyph engine's rich text, in the pixels of the display. A styled
//! text input lays the same words out another way: in logical pixels, a paragraph at a time, with the room round a
//! mark (code in a sentence) counted where its rows are broken. Given the same type the two break most lines
//! alike, and not all: a paragraph that is read as rich text and edited in an input moves as the caret comes in.
//!
//! A leaf with a [`Typeset`] is laid out and drawn by the input's engine instead, so that it breaks where an
//! input breaks: what a `Markdown` document sets its paragraphs with. It stays a text leaf to everything else:
//! selected, highlighted, copied and read as one, its links nodes placed on their words.

use crate::{layout::text_style::TextStyle, node::TextColor};

/// How a `RichText` leaf is set by the input's engine: its own type, and the boxes some of its spans are drawn in.
#[derive(Clone, PartialEq)]
pub(crate) struct Typeset {
  /// The paragraph's type: its rows are as high as its line, whatever the type of its spans.
  pub(crate) base: TextStyle,
  /// The box each span is drawn in, by the span's place among the leaf's: none for a span of words alone.
  pub(crate) boxes: Vec<Option<InlineBox>>,
}

/// The box a span of a typeset paragraph is drawn in, as code in a sentence is: a fill behind its words, with room
/// before and after them that the words beside it are moved by.
#[derive(Clone, PartialEq)]
pub(crate) struct InlineBox {
  /// The room before the words and the room after them, inside the fill, in logical pixels.
  pub(crate) padding: (f32, f32),
  /// The room before the fill and after it, between the box and the word beside it.
  pub(crate) margin: (f32, f32),
  /// The fill: a color or a palette role.
  pub(crate) fill: TextColor,
  /// The radius of the fill's corners.
  pub(crate) radius: f32,
  /// How high the fill is, in place of its line's height.
  pub(crate) height: Option<f32>,
  /// A line inside the fill: its width and its color.
  pub(crate) border: Option<(f32, TextColor)>,
}
