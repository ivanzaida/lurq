//! Styled spans of a [`super::TextInput`]'s text: the inline marks (bold,
//! italic, underline, inline code, strikethrough, links) a rich editor keeps
//! over a plain string, and what each of its paragraphs is ([`ParagraphKind`]). The text stays the input's
//! `Signal<String>`; the spans live in a second signal bound with [`super::TextInput::spans`], as UTF-8 byte ranges
//! into that text. How each mark looks comes from the theme's
//! [`ThemeTextMarks`](crate::app::theme::ThemeTextMarks).
use std::{ops::Range, sync::Arc};

use crate::{
  app::component::{DevtoolsFormatter, DevtoolsInspectable},
  core::Signal,
};

mod blocks;
mod links;
mod objects;
mod ops;
mod paragraphs;
mod rich_text;
mod tables;
pub(crate) use blocks::{BuiltBlock, InputBlock};
pub(crate) use links::{
  FoundLink, InputLinkLook, InputLinks, LinkAside, LinkPresenter, ShownLink, link_ranges, looks_of,
};
pub use objects::{InlineObject, InlineObjectKind, OBJECT_CHARACTER};
pub(crate) use objects::{normalize_objects, place_objects, slice_objects, splice_objects, text_with_labels};
pub(crate) use ops::{insertion_style, normalize, restyle, slice, splice, style_at, summarize};
pub use paragraphs::{
  CellAlign, Container, HeaderLabel, Nest, NoteKind, ParagraphHeader, ParagraphKind, ParagraphMarker, ParagraphStyle,
  ParagraphStyles,
};
pub(crate) use paragraphs::{Placed, normalize_kinds, paragraph_of, paragraph_ranges, place_kinds, splice_kinds};
pub use rich_text::RichText;

/// What a reference to a footnote links to in a document that is read: this and the footnote's label.
pub(crate) const FOOTNOTE_LINK: &str = "#fn:";
/// What the summary of a `<details>` block of a document that is shown is a link to, before the block's place
/// among the document's and whether it is open (`#details:0:open`, `#details:1:closed`): a press on it turns the
/// block.
pub(crate) const DETAILS_LINK: &str = "#details:";
pub(crate) use rich_text::{Counts, ListRead, ReadLink, Shown, ShownWith};
pub(crate) use tables::{
  TableCaret, TablePlan, TableStep, change_table, insert_table, keep_tables, step_in_table, table_at,
};
pub use tables::{TableChange, TablePlace};

/// The marks of one run of text. The default is plain text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SpanStyle {
  pub bold: bool,
  pub italic: bool,
  /// Inline code: the theme's monospace face over a background.
  pub code: bool,
  /// What a run of code is in the document's Markdown, which writes it back so: code, math, a key, or the source
  /// as it was written. Nothing without `code`: code taken away takes it away.
  pub code_form: CodeForm,
  pub strikethrough: bool,
  pub underline: bool,
  /// A link and the target the app gave it (a URL, a task key, a path): the
  /// input draws it as a link and reports it when it is clicked
  /// ([`super::TextInput::on_link_click`]); it never opens it itself.
  pub link: Option<Arc<str>>,
  /// Whether the link is a wiki link, which Markdown writes `[[target]]` or `[[target|words]]` in place of
  /// `[words](target)`: see [`WikiLink`]. Nothing without a link: a change of the link's target makes it a plain
  /// link, and the end of the link ends it.
  pub wiki: Option<WikiLink>,
  /// The title of the link, which Markdown writes `[words](target "title")`. Nothing without a link: a change of
  /// the link's target takes it away, and the end of the link ends it.
  pub link_title: Option<Arc<str>>,
}

/// What a run of code is in a document's Markdown: how [`super::RichText::to_markdown`] writes it, and
/// [`super::RichText::from_markdown`] reads it. Each is drawn as inline code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CodeForm {
  /// Inline code: `` `code` ``.
  #[default]
  Backticks,
  /// Inline math: `$x^2$`.
  Math,
  /// A key: `<kbd>Ctrl</kbd>`.
  Kbd,
  /// Markdown the input does not take apart, written back as it is: a tag of HTML (`<span>`), a reference to a
  /// footnote (`[^1]`), a line break written `<br>`.
  Source,
  /// A small tag in a sentence, `<tag>changed later</tag>`: what a document that is read shows as a badge. An
  /// editor reads none: a tag is no word of the document it edits.
  Tag,
}

/// How a wiki link's words came to it, which says how it is written back.
///
/// ```
/// use lurq::components::RichText;
///
/// let titles = |target: &str| (target == "/roadmap").then(|| "Roadmap 2027".to_string());
/// let page = RichText::from_markdown_with_wiki_links("See [[/roadmap]] and [[/roadmap|the plan]].", titles);
/// assert_eq!(page.text, "See Roadmap 2027 and the plan.");
/// assert_eq!(page.to_markdown(), "See [[/roadmap]] and [[/roadmap|the plan]].");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum WikiLink {
  /// Its words are the title its target had as it was read or put in (`[[target]]`): while they are still that
  /// title it is written `[[target]]`, so that the title is the app's to change; once a person changes them it is
  /// written with the words they are.
  Titled(Arc<str>),
  /// Its words were written in it (`[[target|words]]`).
  Worded,
}

impl SpanStyle {
  pub fn new() -> Self {
    Self::default()
  }

  pub fn bold(mut self) -> Self {
    self.bold = true;
    self
  }

  pub fn italic(mut self) -> Self {
    self.italic = true;
    self
  }

  pub fn code(mut self) -> Self {
    self.code = true;
    self
  }

  /// Code of `form`: math, a key, or Markdown kept as it is written ([`CodeForm`]).
  pub fn code_form(mut self, form: CodeForm) -> Self {
    self.code = true;
    self.code_form = form;
    self
  }

  /// The link's title, which Markdown writes after its target.
  pub fn link_title(mut self, title: impl Into<Arc<str>>) -> Self {
    self.link_title = Some(title.into());
    self
  }

  pub fn strikethrough(mut self) -> Self {
    self.strikethrough = true;
    self
  }

  pub fn underline(mut self) -> Self {
    self.underline = true;
    self
  }

  pub fn link(mut self, target: impl Into<Arc<str>>) -> Self {
    self.link = Some(target.into());
    self
  }

  /// A wiki link to `target` ([`WikiLink`]): with it Markdown writes the link `[[target]]` or
  /// `[[target|words]]`.
  pub fn wiki_link(mut self, target: impl Into<Arc<str>>, wiki: WikiLink) -> Self {
    self.link = Some(target.into());
    self.wiki = Some(wiki);
    self
  }

  /// Whether the style has `mark`.
  pub fn has(&self, mark: TextMark) -> bool {
    match mark {
      TextMark::Bold => self.bold,
      TextMark::Italic => self.italic,
      TextMark::Code => self.code,
      TextMark::Strikethrough => self.strikethrough,
      TextMark::Underline => self.underline,
    }
  }

  /// The style with `mark` set to `on`.
  pub fn with(mut self, mark: TextMark, on: bool) -> Self {
    match mark {
      TextMark::Bold => self.bold = on,
      TextMark::Italic => self.italic = on,
      TextMark::Code => {
        self.code = on;
        self.code_form = CodeForm::default();
      }
      TextMark::Strikethrough => self.strikethrough = on,
      TextMark::Underline => self.underline = on,
    }
    self
  }

  pub fn is_plain(&self) -> bool {
    *self == Self::default()
  }
}

/// A mark that is on or off; links carry a target and are set with
/// [`super::TextInputController::set_link`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextMark {
  Bold,
  Italic,
  Code,
  Strikethrough,
  Underline,
}

impl TextMark {
  pub const ALL: [Self; 5] = [
    Self::Bold,
    Self::Italic,
    Self::Code,
    Self::Strikethrough,
    Self::Underline,
  ];
}

/// A styled run of text: `range` is UTF-8 byte offsets into the input's text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StyledSpan {
  pub range: Range<usize>,
  pub style: SpanStyle,
}

impl StyledSpan {
  pub fn new(range: Range<usize>, style: SpanStyle) -> Self {
    Self { range, style }
  }
}

impl DevtoolsInspectable for StyledSpan {
  fn inspect(&self, formatter: &mut DevtoolsFormatter<'_>) {
    formatter.value_debug(self);
  }
}

/// Text with its spans, as the input reports a change and as copy and paste
/// carry a styled selection. Spans are sorted, do not overlap, cover only
/// styled text (plain text has no span) and never split a character;
/// adjacent spans have different styles.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct StyledText {
  pub text: String,
  pub spans: Vec<StyledSpan>,
}

impl StyledText {
  /// `text` with `spans`, put in canonical form: clamped to the text and to
  /// character boundaries, sorted, plain runs dropped, equal neighbours
  /// merged; where spans overlap, the later one wins.
  pub fn new(text: impl Into<String>, spans: Vec<StyledSpan>) -> Self {
    let text = text.into();
    let spans = normalize(&text, spans);
    Self { text, spans }
  }

  /// Text without styles.
  pub fn plain(text: impl Into<String>) -> Self {
    Self {
      text: text.into(),
      spans: Vec::new(),
    }
  }

  /// The style of the character that starts at `offset`; plain past the end.
  pub fn style_at(&self, offset: usize) -> SpanStyle {
    style_at(&self.spans, offset)
  }

  /// Runs of the whole text in order, each with its style; plain text
  /// included. Rebuilding Markdown walks these.
  pub fn runs(&self) -> Vec<(&str, SpanStyle)> {
    ops::runs(&self.spans, self.text.len())
      .into_iter()
      .filter(|(range, _)| !range.is_empty())
      .map(|(range, style)| (&self.text[range], style))
      .collect()
  }
}

impl DevtoolsInspectable for StyledText {
  fn inspect(&self, formatter: &mut DevtoolsFormatter<'_>) {
    formatter.value_debug(self);
  }
}

/// A change a styled input made, as its `on_styled_change` handlers get it:
/// what the change was, the spans the input now holds (shared, not copied)
/// and access to its text without copying it, so an app can update its model
/// in place. Nothing of the text is copied unless the handler asks.
#[derive(Clone)]
pub struct StyledChange {
  pub(crate) value: Signal<String>,
  pub(crate) spans: Arc<Vec<StyledSpan>>,
  pub(crate) paragraphs: Option<Arc<Vec<ParagraphKind>>>,
  pub(crate) objects: Option<Arc<Vec<InlineObject>>>,
  pub(crate) edit: StyledEdit,
}

impl StyledChange {
  /// Runs `f` with the input's whole text. `f` must not write the input's
  /// value.
  pub fn with_text<R>(&self, f: impl FnOnce(&str) -> R) -> R {
    self.value.with_untracked(|text| f(text))
  }

  /// The text a [`StyledEdit::Text`] edit inserted; `None` for other edits.
  pub fn inserted_text(&self) -> Option<String> {
    let StyledEdit::Text { replaced, inserted } = &self.edit else {
      return None;
    };
    let range = replaced.start..replaced.start + inserted;
    self.with_text(|text| text.get(range).map(str::to_owned))
  }

  pub fn spans(&self) -> &[StyledSpan] {
    &self.spans
  }

  pub fn edit(&self) -> &StyledEdit {
    &self.edit
  }

  /// What each paragraph of the text is now, one for each; empty for an
  /// input without kinds of paragraphs
  /// ([`TextInput::paragraphs`](super::TextInput::paragraphs)).
  pub fn paragraphs(&self) -> &[ParagraphKind] {
    self.paragraphs.as_deref().map_or(&[], Vec::as_slice)
  }

  /// The objects the text holds now, in its order; empty for an input
  /// without objects ([`TextInput::objects`](super::TextInput::objects)).
  pub fn objects(&self) -> &[InlineObject] {
    self.objects.as_deref().map_or(&[], Vec::as_slice)
  }

  /// The text, its spans, the kinds of its paragraphs and its objects as an
  /// owned [`RichText`] (copies them).
  pub fn to_rich_text(&self) -> RichText {
    RichText::new(
      self.value.get_untracked(),
      self.spans.to_vec(),
      self.paragraphs().to_vec(),
    )
    .with_objects(self.objects().to_vec())
  }

  /// The text and spans as an owned [`StyledText`] (copies them).
  pub fn to_styled_text(&self) -> StyledText {
    StyledText {
      text: self.value.get_untracked(),
      spans: self.spans.to_vec(),
    }
  }
}

impl std::fmt::Debug for StyledChange {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("StyledChange")
      .field("edit", &self.edit)
      .field("spans", &self.spans)
      .finish_non_exhaustive()
  }
}

/// What a styled input's change did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StyledEdit {
  /// `replaced` bytes of the old text gave way to `inserted` bytes starting
  /// at `replaced.start`; spans after it moved by the difference.
  Text { replaced: Range<usize>, inserted: usize },
  /// The marks over `range` changed; the text did not.
  Style { range: Range<usize> },
  /// The kinds of the paragraphs `range` (their indices) changed; the text did not.
  Paragraphs { range: Range<usize> },
  /// Undo or redo put back a whole earlier state.
  Replaced,
}

/// Whether a mark covers a range: all of it, some of it, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarkPresence {
  #[default]
  None,
  Some,
  All,
}

/// The marks over the selection, or the style the next typed text takes
/// when nothing is selected, for a toolbar to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionStyle {
  pub bold: MarkPresence,
  pub italic: MarkPresence,
  pub code: MarkPresence,
  pub strikethrough: MarkPresence,
  pub underline: MarkPresence,
  /// The link target when all of the selection is one link.
  pub link: Option<Arc<str>>,
  /// Whether any of the selection is a link.
  pub has_link: bool,
}

impl DevtoolsInspectable for SelectionStyle {
  fn inspect(&self, formatter: &mut DevtoolsFormatter<'_>) {
    formatter.value_debug(self);
  }
}

impl SelectionStyle {
  pub fn mark(&self, mark: TextMark) -> MarkPresence {
    match mark {
      TextMark::Bold => self.bold,
      TextMark::Italic => self.italic,
      TextMark::Code => self.code,
      TextMark::Strikethrough => self.strikethrough,
      TextMark::Underline => self.underline,
    }
  }

  pub(crate) fn of_style(style: &SpanStyle) -> Self {
    let presence = |on: bool| if on { MarkPresence::All } else { MarkPresence::None };
    Self {
      bold: presence(style.bold),
      italic: presence(style.italic),
      code: presence(style.code),
      strikethrough: presence(style.strikethrough),
      underline: presence(style.underline),
      link: style.link.clone(),
      has_link: style.link.is_some(),
    }
  }
}

/// A link a person clicked in a styled input with the platform's shortcut
/// modifier held (Ctrl, or Cmd on macOS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkClick {
  pub target: Arc<str>,
  /// The link's byte range in the text.
  pub range: Range<usize>,
}
