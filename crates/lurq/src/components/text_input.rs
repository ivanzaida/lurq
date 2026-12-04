pub use crate::node::node_kind::{
  ContentKind, KeyboardKind, ReturnKey, RevealOnFocus, TextInputOverflow, TextInputOverflowAnchor,
};
use crate::{
  app::theme::CaretMode,
  core::Signal,
  impl_into_node,
  layout::text_style::{FontFeatures, TextAlign, TextStyle},
};

impl_into_node!(
  /// The engine's text input: the text, its caret and selection, the keyboard, IME and the clipboard, in a box with
  /// no look of its own. The design system's fields are built on it: an app normally wants
  /// [`ui::Input`](crate::ui::Input), [`ui::Textarea`](crate::ui::Textarea) or another field of `lurq::ui`.
  TextInput
);

/// The numbers of a multiline input's lines, and the bands behind the lines picked out, drawn beside its text where
/// it lays its lines out: a line's number stands at its first row, a wrapped line's band covers all its rows. What a
/// block of code numbers its lines with.
///
/// The numbers stand in the input's start padding, which the app makes as wide as they need, right-aligned `gap`
/// before the text; a band runs across the whole input. Neither is selected, copied or read to tooling.
///
/// ```
/// use lurq::{app::theme::PaletteColor, components::{LineGutter, TextInput}, core::Signal, layout::text_style::TextStyle};
///
/// let code = TextInput::new(Signal::new("fn main() {\n}".to_owned()))
///   .multiline()
///   .padding_left(40.0)
///   .line_gutter(LineGutter::new(TextStyle::default()).marked([2], PaletteColor::Highlight));
/// ```
#[derive(Clone, PartialEq)]
pub struct LineGutter {
  /// The number of the first line.
  pub first_line: usize,
  /// Whether the numbers are drawn; the bands are drawn either way.
  pub numbers: bool,
  /// The room between a number and the text.
  pub gap: f32,
  /// The numbers' type, and their color where `number_color` names none.
  pub style: TextStyle,
  /// The numbers' color.
  pub number_color: Option<crate::node::TextColor>,
  /// The numbers of the lines picked out.
  pub marked: Vec<usize>,
  /// The band behind a line picked out.
  pub marked_band: Option<crate::node::TextColor>,
  /// The number of a line picked out.
  pub marked_number: Option<crate::node::TextColor>,
}

impl LineGutter {
  /// Numbers from 1 in `style`, 16 before the text.
  pub fn new(style: TextStyle) -> Self {
    Self {
      first_line: 1,
      numbers: true,
      gap: 16.0,
      style,
      number_color: None,
      marked: Vec::new(),
      marked_band: None,
      marked_number: None,
    }
  }

  /// The number of the first line.
  pub fn first_line(mut self, number: usize) -> Self {
    self.first_line = number;
    self
  }

  /// Whether the numbers are drawn.
  pub fn numbers(mut self, numbers: bool) -> Self {
    self.numbers = numbers;
    self
  }

  /// The room between a number and the text.
  pub fn gap(mut self, gap: f32) -> Self {
    self.gap = gap;
    self
  }

  /// The numbers' color.
  pub fn color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    self.number_color = Some(color.into());
    self
  }

  /// Picks lines out by their numbers, with a band of `band` behind each.
  pub fn marked(mut self, lines: impl IntoIterator<Item = usize>, band: impl Into<crate::node::TextColor>) -> Self {
    self.marked.extend(lines);
    self.marked_band = Some(band.into());
    self
  }

  /// The color of a picked line's number.
  pub fn marked_color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    self.marked_number = Some(color.into());
    self
  }
}

/// Wavy lines under ranges of an input's text: what a spelling checker marks. The ranges are UTF-8 bytes of the
/// value as it is when the input is built; the app finds them again after an edit. They are drawn under the band
/// of the text, a row at a time, and are not part of the value: nothing of them is selected or copied.
///
/// ```
/// use lurq::{app::theme::PaletteColor, components::{InputSquiggles, TextInput}, core::Signal};
///
/// let text = Signal::new("A mispeled word".to_owned());
/// let input = TextInput::new(text).squiggles(InputSquiggles::new([2..10]).color(PaletteColor::Destructive));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct InputSquiggles {
  pub(crate) ranges: std::sync::Arc<[std::ops::Range<usize>]>,
  pub(crate) color: crate::node::TextColor,
}

impl InputSquiggles {
  /// Lines under `ranges`, in the theme's destructive color.
  pub fn new(ranges: impl IntoIterator<Item = std::ops::Range<usize>>) -> Self {
    Self {
      ranges: ranges.into_iter().collect(),
      color: crate::node::TextColor::Palette(crate::app::theme::PaletteColor::Destructive),
    }
  }

  /// The color of the lines.
  pub fn color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    self.color = color.into();
    self
  }
}

/// A suggestion drawn after the end of an input's text, in the input's type: what a key would complete what is
/// typed with. It is drawn while the input has the focus and holds text, with the caret at the end and nothing
/// selected, and is no part of the value: the app puts it there when it is taken
/// ([`super::TextInputController::replace_selection`]).
///
/// ```
/// use lurq::{app::theme::PaletteColor, components::{InputGhost, TextInput}, core::Signal};
///
/// let command = Signal::new("cargo ru".to_owned());
/// let input = TextInput::new(command)
///   .single_line()
///   .ghost(InputGhost::new("n --release").color(PaletteColor::MutedForeground).opacity(0.7));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct InputGhost {
  pub(crate) text: std::sync::Arc<str>,
  pub(crate) color: Option<crate::node::TextColor>,
  pub(crate) opacity: f32,
}

impl InputGhost {
  /// `text` after the end of what is typed, in the color of the placeholder.
  pub fn new(text: &str) -> Self {
    Self {
      text: text.into(),
      color: None,
      opacity: 1.0,
    }
  }

  /// The color of the suggestion.
  pub fn color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    self.color = Some(color.into());
    self
  }

  /// How opaque the suggestion is, from 0 to 1.
  pub fn opacity(mut self, opacity: f32) -> Self {
    self.opacity = opacity;
    self
  }
}

/// What an empty paragraph of a styled input of several lines says, in the place and the type its text would
/// have: *Type / for blocks* in the empty block the caret is in, as a block editor draws it. It is drawn over the
/// paragraph and is not part of the value: the paragraph keeps its height and the caret its place. The input's own
/// [placeholder](TextInput::placeholder) is drawn in place of it while the whole input is empty.
///
/// ```
/// use lurq::{components::{InputBlockPlaceholder, TextInput}, core::Signal};
///
/// let text = Signal::new("A first paragraph\n\nA third".to_owned());
/// let input = TextInput::new(text).multiline().block_placeholder(InputBlockPlaceholder::new("Type / for blocks"));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct InputBlockPlaceholder {
  pub(crate) text: std::sync::Arc<str>,
  pub(crate) every: bool,
}

impl InputBlockPlaceholder {
  /// `text` in the empty paragraph the caret is in, while the input has the focus and nothing is selected.
  pub fn new(text: &str) -> Self {
    Self {
      text: text.into(),
      every: false,
    }
  }

  /// Whether it is drawn in every empty paragraph, focused or not, and not only in the one the caret is in.
  pub fn every_empty_block(mut self, every: bool) -> Self {
    self.every = every;
    self
  }
}

impl TextInput {
  /// Draws a placeholder in the empty paragraphs of a styled input of several lines: see
  /// [`InputBlockPlaceholder`]. A plain input draws none.
  pub fn block_placeholder(mut self, placeholder: InputBlockPlaceholder) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_block_placeholder(Some(placeholder));
      }
    });
    self
  }

  /// Whether the [placeholder](TextInput::placeholder) is drawn after the [tokens](TextInput::tokens) while
  /// nothing but spaces is typed after the last one, and not only while the input is empty: a prompt after the
  /// chips of a picker. It stands where the caret at the end of the text does, in the placeholder's type; it is
  /// no part of the value, so it is not copied, and the caret stands before it.
  pub fn placeholder_after_tokens(mut self, after: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_placeholder_after_tokens(after);
      }
    });
    self
  }

  /// Draws wavy lines under ranges of the text: see [`InputSquiggles`].
  pub fn squiggles(mut self, squiggles: InputSquiggles) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_squiggles(Some(squiggles));
      }
    });
    self
  }

  /// Fills behind ranges of the text, such as what a teammate's version of a document changed or the matches of a
  /// search: one per laid-out row a range covers, as high as the row's line, each in its own color, with its
  /// padding, its radius and its edge ([`TextHighlight`](super::TextHighlight)). They are drawn over the fills the
  /// input's marks and paragraphs draw and under its selection and its glyphs, and do not move the text. Ranges
  /// are UTF-8 bytes of the value as it is when the input is built, and may run over several paragraphs; an end
  /// inside a character is moved back to its start, and a range past the end is cut at it. The app finds them
  /// again after an edit. They are not part of the value: nothing of them is selected or copied, and none is
  /// drawn while the text is masked or an input method composes over it.
  ///
  /// ```
  /// use lurq::{app::theme::PaletteColor, components::{TextHighlight, TextInput}, core::Signal};
  ///
  /// let text = Signal::new("The plan ships in March.".to_owned());
  /// let input = TextInput::new(text)
  ///   .multiline()
  ///   .highlights([TextHighlight::new(18..23, PaletteColor::Highlight).radius(3.0)]);
  /// ```
  pub fn highlights(
    mut self,
    highlights: impl Into<std::sync::Arc<[crate::node::text_highlight::TextHighlight]>>,
  ) -> Self {
    let highlights = highlights.into();
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_highlights(highlights.clone());
      }
    });
    self
  }

  /// Draws a suggestion after the end of the text while the caret is there: see [`InputGhost`]. A plain input's:
  /// one with tokens or styled spans draws none.
  pub fn ghost(mut self, ghost: InputGhost) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_ghost(Some(ghost));
      }
    });
    self
  }

  /// Draw source-backed inline pills. Invalidated ranges and masked/IME text render normally.
  /// Use validated ranges for the exact current value; no display label replaces stored bytes.
  pub fn tokens(mut self, tokens: super::InputTokens) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_tokens(tokens);
      }
    });
    self
  }

  /// Draws tokens that follow the value: `tokens` is asked for the tokens of each value the input holds, after every
  /// edit and when the app sets the value, and what it gave for a value is kept while the value is the same. A
  /// render that gives the input another asks it again. What an editable code field is colored by:
  /// [`code_language`](Self::code_language) gives it the tokens of a language's tokenizer.
  ///
  /// ```
  /// use lurq::{
  ///   components::{InputToken, InputTokenStyle, InputTokens, TextInput},
  ///   core::Signal,
  ///   node::color::Color,
  /// };
  ///
  /// // Every `#tag` in red.
  /// let note = TextInput::new(Signal::new(String::new())).tokens_with(|value: &str| {
  ///   let red = InputTokenStyle::new(Color::from_hex("#dc2626"), Color::new(0, 0, 0, 0));
  ///   let mut tokens = Vec::new();
  ///   let mut at = 0;
  ///   for word in value.split(' ') {
  ///     if word.len() > 1 && word.starts_with('#') && !word.contains('\n') {
  ///       tokens.push(InputToken::new(at..at + word.len(), red.clone()));
  ///     }
  ///     at += word.len() + 1;
  ///   }
  ///   InputTokens::new(value, tokens).unwrap_or_else(|_| InputTokens::new(value, Vec::new()).unwrap())
  /// });
  /// ```
  pub fn tokens_with(mut self, tokens: impl Fn(&str) -> super::InputTokens + Send + Sync + 'static) -> Self {
    let source: std::sync::Arc<dyn Fn(&str) -> super::InputTokens + Send + Sync> = std::sync::Arc::new(tokens);
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_token_source(source);
      }
    });
    self
  }

  /// Makes this a styled input: `spans` holds the styled runs of the value
  /// as UTF-8 byte ranges ([`super::StyledSpan`]). The input draws them with
  /// the theme's text marks, moves them with every edit, keeps them in its
  /// undo history and writes them back to the signal; the app sets both
  /// signals to load a model. Typed text takes the style of the text before
  /// the caret, except that a link does not grow past its end. A styled
  /// input ignores [`Self::tokens`]; masked, it is plain.
  #[cfg(feature = "markdown")]
  pub fn spans(mut self, spans: Signal<Vec<super::StyledSpan>>) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_spans_signal(spans);
      }
    });
    self
  }

  /// Gives a styled input kinds of paragraphs: `kinds` holds what each hard
  /// paragraph of the value is ([`super::ParagraphKind`]: body text, a
  /// heading, an item of a list, a quote, a line of code), one for each, and
  /// `styles` says how each kind is drawn: its type, the room before its
  /// text and what stands there, and the room between paragraphs. The input
  /// keeps the kinds in step with every edit (a paragraph that is split
  /// gives its kind to both halves; paragraphs that are joined take the
  /// first's), in its undo history, and writes them back to the signal; the
  /// app sets the signal with the value and the spans to load a document.
  /// It needs [`Self::spans`] and [`Self::multiline`].
  #[cfg(feature = "markdown")]
  pub fn paragraphs(mut self, kinds: Signal<Vec<super::ParagraphKind>>, styles: super::ParagraphStyles) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_paragraphs(kinds, styles);
      }
    });
    self
  }

  /// Gives a styled input things in its text that are not text: `objects` holds what each
  /// [`OBJECT_CHARACTER`](super::OBJECT_CHARACTER) of the value is ([`super::InlineObject`]: a picture's source,
  /// its label and its width), and `element` builds what is drawn for one. The element is a child of the input,
  /// laid out in the room the text has and placed where the character stands: its size is the room it takes in
  /// its row, which is as high as it needs, and one wider than the row is made as wide as the row. It moves and
  /// is cut with the text as the input scrolls. To the caret an object is one character: the arrows go past it,
  /// a press on it selects it, Backspace after it selects it and the next deletes it. The pointer and the focus
  /// do not reach what the element holds.
  ///
  /// The input keeps the objects in step with every edit (one before an object moves it, one over it takes it
  /// away), in its undo history, and writes them back to the signal; the app sets the signal with the value to
  /// load a document. `element` is called as the input is built, for each object the signal holds then: a
  /// component that reads the signal builds its input again when it changes. It needs [`Self::spans`].
  ///
  /// ```
  /// use lurq::{
  ///   components::{Column, InlineObject, StyledSpan, TextInput},
  ///   core::Signal,
  /// };
  ///
  /// let value = Signal::new("A square: \u{FFFC}".to_owned());
  /// let objects = Signal::new(vec![InlineObject::new(10, "square").width(24)]);
  /// let input = TextInput::new(value)
  ///   .spans(Signal::new(Vec::<StyledSpan>::new()))
  ///   .objects(objects, |object| {
  ///     let side = object.width.unwrap_or(16) as f32;
  ///     Column::new().width(side).height(side).into()
  ///   })
  ///   .multiline();
  /// ```
  #[cfg(feature = "markdown")]
  pub fn objects(
    mut self,
    objects: Signal<Vec<super::InlineObject>>,
    mut element: impl FnMut(&super::InlineObject) -> crate::node::Element,
  ) -> Self {
    let held = objects.get();
    self.update_node(|node| {
      let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() else {
        return;
      };
      let (state, built) = (
        state.clone(),
        super::styled_text::normalize_objects(&state.value(), held),
      );
      node.clear_child_elements();
      for (index, object) in built.iter().enumerate() {
        // Two objects that show the same thing are told apart by which of them comes first.
        let nth = built[..index].iter().filter(|before| before.same_thing(object)).count();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        // Its width is not part of what it is: the element of an object made wider is the same one.
        std::hash::Hash::hash(&(&object.source, &object.label, nth), &mut hasher);
        let key = format!("object-{:016x}", std::hash::Hasher::finish(&hasher));
        // What the element holds takes neither the pointer nor the focus: a press on it is a press on the text.
        // A block of code of a document is its own: it scrolls, folds and is copied from.
        // So does what an app draws in place of a list: its links are followed and its text is selected.
        let live = matches!(
          object.kind,
          super::InlineObjectKind::Code | super::InlineObjectKind::View
        );
        let child = super::Stack::new().child(element(object)).inert(!live).key(key);
        node.push_child_element(child.into());
      }
      state.set_objects(objects, built);
    });
    self
  }

  /// Whether an object selected alone ([`Self::objects`]) has a handle on its lower corner at the end, which a
  /// drag makes it wider or narrower by. The drag sets the object's `width`, from 16 to the width of the text,
  /// as it goes, so the element built for it follows; it is one undo step, reported once, when the handle is
  /// let go. Off unless told: an object that is not a picture has no width to give.
  #[cfg(feature = "markdown")]
  pub fn resizable_objects(mut self, resizable: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_resizable_objects(resizable);
      }
    });
    self
  }

  /// Runs after every change a styled input makes to its text or spans
  /// (typing, deleting, pasting, styling, undo) with a [`super::StyledChange`]:
  /// the text and spans it now holds, shared rather than copied, and what the
  /// edit was. An app's own writes of the signals do not run it.
  #[cfg(feature = "markdown")]
  pub fn on_styled_change(mut self, f: impl Fn(&super::StyledChange) + Send + Sync + 'static) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.add_styled_change_handler(f);
      }
    });
    self
  }

  /// What copying or cutting from a styled input puts on the clipboard: `f`
  /// gets the selection with its spans (offsets from its start) and returns
  /// the text to copy, such as Markdown. Without it the plain text is copied.
  #[cfg(feature = "markdown")]
  pub fn copy_format(mut self, f: impl Fn(&super::StyledText) -> String + Send + Sync + 'static) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_copy_format(f);
      }
    });
    self
  }

  /// Keeps the formatting of a styled input with kinds of paragraphs ([`Self::paragraphs`]) through the
  /// clipboard. A copy or a cut puts the selected text on the clipboard as before and keeps the Markdown of it
  /// beside it, its marks and the kinds of the paragraphs it touches. A paste whose content has Markdown beside
  /// its text ([`ClipboardContent::markdown_content`](crate::app::events::ClipboardContent::markdown_content)),
  /// or whose text reads as Markdown
  /// ([`RichText::reads_as_markdown`](super::RichText::reads_as_markdown)), is inserted with its marks and kinds
  /// as one undo step; any other is plain text, and so is every paste into a line of code. An `on_paste` handler
  /// that prevents the default still takes the paste itself. An input without kinds of paragraphs is not
  /// changed by it.
  ///
  /// The operating system's clipboard holds one text: a copy of a selection with a mark or a paragraph that is
  /// not body text gives it the Markdown, which another app or another lurq process reads as it is written (and
  /// such an input there pastes with its formatting). This process keeps the plain text beside it: while the
  /// clipboard still holds what was written, an input of the app without this option pastes the plain text.
  #[cfg(feature = "markdown")]
  /// The look of the marks of a styled input ([`Self::spans`]), in place of the theme's
  /// ([`Theme::set_text_marks`](crate::app::theme::Theme::set_text_marks)): an editor whose inline code is
  /// drawn as its recipe says.
  pub fn text_marks(mut self, marks: crate::app::theme::ThemeTextMarks) -> Self {
    self.update_node(move |node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_text_marks(Some(marks.clone()));
      }
    });
    self
  }

  /// Makes the input a document: what it shows is read. It takes no change, no focus and no caret, and a press
  /// on it places none; it is a `document` to what reads the tree. Where `selectable`, its text is one of the
  /// selectable texts of the page ([`Text::selectable`](super::Text::selectable)): a drag selects through it and
  /// the texts round it, and a copy takes them together. The links, the boxes of a checklist and the chevrons of
  /// its `<details>` blocks still take a press. What [`Markdown`](super::Markdown) is drawn as.
  #[cfg(feature = "markdown")]
  pub fn document(mut self, selectable: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_document(selectable);
      }
    });
    self.focusable(false).describe("a11y_role", "document")
  }

  /// Says which bytes of a document's text ([`Self::document`]) are how it is shown and no part of what it says:
  /// they are laid out and drawn with the text, and are in no copy of it, under no selection of it and in nothing
  /// that reads it. In the order of the text, no range over another.
  #[cfg(feature = "markdown")]
  pub(crate) fn generated(mut self, generated: Vec<std::ops::Range<usize>>) -> Self {
    self.update_node(|node| {
      let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() else {
        return;
      };
      state.set_generated(generated);
      // The node says what the text says from the start: it is the same node when it is built again with the
      // same text, and keeps its layout.
      let said = state.said_text();
      if node.text_content() != said.as_deref() {
        node.text_content.set(said);
      }
    });
    self
  }

  /// Whether a document ([`Self::document`]) is as wide as its text and no wider, at most the width it is
  /// given: its blocks of code are then as wide as their lines, where they fill the document otherwise.
  #[cfg(feature = "markdown")]
  pub fn fits_content(mut self, fits: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_document_fits(fits);
      }
    });
    self
  }

  /// Whether what a `<details>` block holds ([`ParagraphKind::Detail`](super::ParagraphKind)) is folded while the
  /// block is not open, and a press on the chevron of its summary opens and closes it for this input alone, the
  /// text left as it is: what an input that is read does. Off unless told: every block is then shown open, and
  /// a press on a chevron turns what the text says of the block, where [`Self::checks_on_press`] is on.
  #[cfg(feature = "markdown")]
  pub fn folds_details(mut self, on: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_folds_details(on);
      }
    });
    self
  }

  /// What is told that a `<details>` block is turned, by a press on the chevron of its summary or on the summary
  /// itself, with the block's place among those of the text: what holds the document turns it, by what it says
  /// of the block when it builds the input again, and the input does not turn it for itself.
  #[cfg(feature = "markdown")]
  pub(crate) fn on_details_turn(mut self, turned: impl Fn(usize) + Send + Sync + 'static) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_details_turned(Some(std::sync::Arc::new(turned)));
      }
    });
    self
  }

  /// Puts an element over the box each of the paragraphs given draws before its text (a task's), by the
  /// paragraph's place among the text's: the box is what is seen, and the element what the pointer, the focus and
  /// what reads the tree reach. The elements are children of the input, and a press on one is not the input's.
  /// Called after [`Self::objects`], which builds the input's children anew.
  #[cfg(feature = "markdown")]
  pub(crate) fn marker_elements(mut self, markers: Vec<(usize, crate::node::Element)>) -> Self {
    self.update_node(|node| {
      let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() else {
        return;
      };
      let state = state.clone();
      let mut placed = Vec::with_capacity(markers.len());
      for (paragraph, element) in markers {
        placed.push((paragraph, node.children().len()));
        node.push_child_element(element);
      }
      state.set_marker_children(placed);
    });
    self
  }

  /// Whether a press on the box of an item of a checklist ([`ParagraphKind::Checklist`](super::ParagraphKind))
  /// checks it or unchecks it, as one undo step, and leaves the caret where it was. Off unless told: an input
  /// that takes no edit leaves it off.
  #[cfg(feature = "markdown")]
  pub fn checks_on_press(mut self, on: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_checks_on_press(on);
      }
    });
    self
  }

  #[cfg(feature = "markdown")]
  pub fn rich_clipboard(mut self, on: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_rich_clipboard(on);
      }
    });
    self
  }

  /// Runs when a person clicks a link of a styled input with the platform's
  /// shortcut modifier held (Ctrl, or Cmd on macOS); the app opens the
  /// target. A plain click places the caret, as in any text.
  #[cfg(feature = "markdown")]
  pub fn on_link_click(mut self, f: impl Fn(&super::LinkClick) + Send + Sync + 'static) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.add_link_click_handler(f);
      }
    });
    self
  }

  /// How a styled input shows and follows its links ([`super::InputLinks`]): each link in the look its target
  /// has, and, where the input follows its links, a node of the input on the link's words, which a plain press and
  /// Enter follow ([`Self::on_link_click`] is told) and the pointer and the focus reach, as they reach a link of a
  /// `Markdown` paragraph. A press on such a node is the link's: it moves neither the caret nor the selection, and
  /// goes no further up the tree. It is called after [`Self::spans`] and after [`Self::objects`], which builds the
  /// input's children anew, and makes the nodes for the links the spans hold then.
  #[cfg(feature = "markdown")]
  pub(crate) fn links(mut self, links: super::InputLinks) -> Self {
    use crate::{
      app::events::{MouseButton, MouseEvent},
      components::markdown::{LinkTooltip, MarkdownLink, MarkdownLinkPresentation, TooltipKey},
      node::{CursorIcon, EventHandler, Node, NodeUpdate, inline_link::InlineLink, node_kind::NodeKind},
    };
    self.update_node(|node| {
      let NodeKind::TextInput { state, .. } = node.node_kind() else {
        return;
      };
      let state = state.clone();
      if links.presenter.is_none() && links.shown.is_none() && !links.follow {
        state.set_link_looks(Vec::new());
        return;
      }
      // The links, each as it is shown: a document found that before it built the input, and any other input's
      // are asked of what presents them here, each by its place among them.
      let shown: Vec<crate::components::styled_text::ShownLink> = match &links.shown {
        Some(shown) => shown.to_vec(),
        None => {
          let value = state.value();
          state
            .tracked_links()
            .into_iter()
            .enumerate()
            .map(|(index, (range, target, title))| {
              let words = value.get(range.clone()).unwrap_or_default();
              let link = MarkdownLink::new(target, title.as_deref().unwrap_or_default(), words, index);
              let presentation = links
                .presenter
                .as_ref()
                .map_or_else(MarkdownLinkPresentation::link, |present| present(&link));
              crate::components::styled_text::ShownLink {
                link,
                presentation,
                label: range.clone(),
                trailing: 0..0,
                target: range,
                runs: Vec::new(),
              }
            })
            .collect()
        }
      };
      let mut looks = Vec::with_capacity(shown.len());
      // How many links to each target came so far: what tells two of one target apart.
      let mut occurrences: std::collections::HashMap<std::sync::Arc<str>, usize> = std::collections::HashMap::new();
      for shown in shown {
        let crate::components::styled_text::ShownLink {
          link,
          presentation,
          label: range,
          trailing,
          target: reach,
          runs,
        } = shown;
        let (target, words) = (link.destination.clone(), link.text().to_owned());
        let words = words.as_str();
        let look = presentation.look(&links.theme);
        // The summary of a `<details>` block of a document is such a node too, which turns its block.
        let summary = target
          .strip_prefix(crate::components::styled_text::DETAILS_LINK)
          .and_then(|told| {
            let (ordinal, open) = told.split_once(':')?;
            Some((ordinal.parse::<usize>().ok()?, open == "open"))
          });
        let occurrence = {
          let count = occurrences.entry(target.clone()).or_default();
          *count += 1;
          *count - 1
        };
        // Words that draw nothing are nothing to press.
        let drawn = !presentation.as_text && !words.trim().is_empty();
        let pressed = links.follow && drawn;
        // In an input that takes changes a link that has a tooltip is a node too, for the pointer alone: it shows
        // the tooltip, and a press on it is the input's, which places its caret there.
        let hinted = !links.follow && drawn && presentation.tooltip.is_some() && links.tooltips.is_some();
        let child = (pressed || hinted).then(|| {
          let at = node.children().len();
          let inline = InlineLink {
            label: range.clone(),
            trailing,
            target: reach,
            // The looks under the pointer and with the focus are of a link that is followed.
            look: if pressed { look.clone() } else { Default::default() },
            pressed,
          };
          let mut child = Node::inline_link(inline, words).key(format!("link:{target}:{occurrence}"));
          if pressed {
            child = child.cursor(presentation.cursor.unwrap_or(CursorIcon::Pointer));
            child = if presentation.pointer_only {
              child.focusable(false)
            } else {
              child.tab_index(0)
            };
            if let Some((_, open)) = summary {
              NodeUpdate::describe(&mut child, "a11y_role".into(), "button".into());
              NodeUpdate::describe(
                &mut child,
                "a11y_expanded".into(),
                if open { "true" } else { "false" }.into(),
              );
            }
            let activate = EventHandler::new({
              let (state, aside, link, range) =
                (state.clone(), links.on_open_aside.clone(), link.clone(), range.clone());
              let (told, follow) = (links.on_activate.clone(), links.on_follow.clone());
              move |event: &MouseEvent| {
                // A summary turns its block, and is no link to follow.
                if let Some((ordinal, _)) = summary {
                  if event.button == MouseButton::Left {
                    state.turn_summary(ordinal);
                    event.stop_propagation();
                  }
                  return;
                }
                if let Some(told) = &told {
                  told(&link, event);
                }
                // Asked for beside what is open: a middle press, or a press or Enter with the platform's key or Shift.
                let beside =
                  event.button == MouseButton::Middle || crate::ui::shared::command_held(event) || event.shift;
                if let Some(aside) = aside.as_ref().filter(|_| beside) {
                  event.prevent_default();
                  event.stop_propagation();
                  aside(&link, event);
                  return;
                }
                if event.button != MouseButton::Left {
                  return;
                }
                match &follow {
                  Some(follow) => follow(&link),
                  None => state.follow_link(&super::LinkClick {
                    target: link.destination.clone(),
                    range: range.clone(),
                  }),
                }
                // The press is the link's: what is around the input is not told of it.
                event.stop_propagation();
              }
            });
            child = child
              .on_click(activate.clone())
              .on_mouse_down(|event: MouseEvent| {
                // A middle press on a link starts its middle click, not a drag of what the link is in.
                if event.button == MouseButton::Middle {
                  event.prevent_default();
                }
              })
              .on_mouse_click(MouseButton::Middle, activate);
            // Its look under the pointer and with the focus is the input's to draw again.
            let (entered, left, focused, blurred) = (state.clone(), state.clone(), state.clone(), state.clone());
            child = child
              .on_mouse_enter(move || entered.link_state_changed())
              .on_mouse_leave(move || left.link_state_changed())
              .on_focus(move || focused.link_state_changed())
              .on_blur(move || blurred.link_state_changed());
          }
          if let (Some(text), Some((hover, tooltips))) = (presentation.tooltip.clone(), &links.tooltips) {
            let key = TooltipKey::new(target.clone(), occurrence);
            let anchor = hover.anchor(&key);
            tooltips
              .lock()
              .push(LinkTooltip::new(key.clone(), anchor.clone(), text));
            let (enter, leave, enter_key) = (hover.clone(), hover.clone(), key.clone());
            child = child
              .ref_element(anchor)
              .on_mouse_enter(move || enter.enter(&enter_key))
              .on_mouse_leave(move || leave.leave(&key));
          }
          NodeUpdate::child(node, child);
          at
        });
        looks.push(super::styled_text::InputLinkLook {
          target,
          as_text: presentation.as_text,
          style: presentation.style.clone(),
          runs,
          child,
        });
      }
      state.set_link_looks(looks);
    });
    self
  }

  /// Draws runs of paragraphs of a styled input as blocks of their own ([`super::InputBlock`]): each in a look
  /// of its own, with an element over it and one under it, in the room the run keeps for them inside its fill,
  /// its paragraphs past a fold taking no room, and its text in the colors given. Each block comes with the
  /// element of its header and of its footer, where it has them: they are children of the input that the
  /// pointer and the focus reach, and a press on one is not the input's. Called after [`Self::objects`], which
  /// builds the input's children anew.
  #[cfg(feature = "markdown")]
  pub(crate) fn blocks(mut self, blocks: Vec<super::BuiltBlock>) -> Self {
    self.update_node(|node| {
      let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() else {
        return;
      };
      let state = state.clone();
      let mut built = Vec::with_capacity(blocks.len());
      for (mut block, header, footer) in blocks {
        let mut place = |room: Option<(f32, usize)>, element: Option<crate::node::Element>| {
          let ((height, _), element) = room.zip(element)?;
          let at = node.children().len();
          node.push_child_element(element);
          Some((height, at))
        };
        block.header = place(block.header, header);
        block.footer = place(block.footer, footer);
        built.push(block);
      }
      state.set_blocks(built);
    });
    self
  }

  /// Retained selection/edit control for this input; use one controller per keyed value.
  pub fn controller(mut self, controller: super::TextInputController) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        controller.bind(state);
      }
    });
    self.ref_element(controller.reference())
  }

  pub fn new(value: Signal<String>) -> Self {
    Self::from_node(crate::node::Node::text_input(value))
  }

  /// The signal it is bound to.
  pub(crate) fn value_signal(&mut self) -> Option<Signal<String>> {
    let mut value = None;
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        value = Some(state.value_signal());
      }
    });
    value
  }

  pub fn styled(value: Signal<String>, style: TextStyle) -> Self {
    Self::from_node(crate::node::Node::text_input_styled(value, style))
  }

  pub fn text_style(mut self, style: TextStyle) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_style(node, style));
    self
  }

  pub fn placeholder_style(mut self, style: TextStyle) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_placeholder_style(node, style));
    self
  }

  pub fn text_align(mut self, align: impl Into<TextAlign>) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_align(node, align));
    self
  }

  /// Extra space after every glyph of the value and placeholder, in logical
  /// pixels (negative tightens). Like `text_align`, a later `text_style` or
  /// `placeholder_style` replaces it.
  pub fn letter_spacing(mut self, letter_spacing: f32) -> Self {
    self.update_node(|node| node.set_text_input_letter_spacing(letter_spacing));
    self
  }

  /// OpenType feature settings of the value and placeholder. Like
  /// `letter_spacing`, a later `text_style` or `placeholder_style` replaces them.
  pub fn font_features(mut self, font_features: impl Into<FontFeatures>) -> Self {
    let font_features = font_features.into();
    self.update_node(|node| node.set_text_input_font_features(font_features));
    self
  }

  pub fn placeholder(mut self, placeholder: &str) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::placeholder(node, placeholder));
    self
  }

  pub fn on_input(mut self, f: impl crate::node::IntoTextInputEventHandler) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::on_input(node, f));
    self
  }

  /// Told where the caret is each time it moves or the selection changes, while the input has the focus: a click,
  /// a drag that selects, a key that moves the caret or edits, and the app's own
  /// [`select`](super::TextInputController::select). Told once as the input takes the focus, where the caret is
  /// then. It runs as the frame after the change is laid out, once however many moves came before it.
  ///
  /// ```
  /// use lurq::{components::TextInput, core::Signal};
  ///
  /// let at = Signal::new(String::new());
  /// let shown = at.clone();
  /// let script = TextInput::new(Signal::new("echo hi".to_owned()))
  ///   .multiline()
  ///   .on_caret(move |caret| shown.set(format!("Ln {}, Col {}", caret.line, caret.column)));
  /// ```
  pub fn on_caret(mut self, f: impl Fn(&super::CaretInfo) + Send + Sync + 'static) -> Self {
    let f: std::sync::Arc<dyn Fn(&super::CaretInfo) + Send + Sync> = std::sync::Arc::new(f);
    self.update_node(move |node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.add_caret_handler(f);
      }
    });
    self
  }

  pub fn off_input(mut self, f: impl crate::node::IntoTextInputEventHandler) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::off_input(node, f));
    self
  }

  pub fn caret_color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::caret_color(node, color));
    self
  }

  pub fn selection_color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::selection_color(node, color));
    self
  }

  pub fn caret_mode(mut self, mode: CaretMode) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_caret_mode(node, mode));
    self
  }

  pub fn overflow(mut self, overflow: TextInputOverflow) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_overflow(node, overflow));
    self
  }

  /// Controls which edge of overflowing single-line text is visible while
  /// the input is not focused. Focused inputs always scroll to follow the
  /// caret.
  pub fn unfocused_overflow_anchor(mut self, anchor: TextInputOverflowAnchor) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_unfocused_overflow_anchor(node, anchor));
    self
  }

  /// Masks each value character with `•` (U+2022).
  pub fn mask(mut self) -> Self {
    self.update_node(crate::node::NodeUpdate::text_input_mask);
    self
  }

  /// Uses a custom mask, such as `'\u{25cf}'` for a WinUI-style heavy dot.
  pub fn mask_char(mut self, mask: char) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_mask_char(node, mask));
    self
  }

  /// Whether the input keeps what it shows while it has the focus, when a render binds it to another signal: the
  /// text being typed is written into the new signal in place of what that signal held. For an input whose text is
  /// made anew from a value in each render, as a number's is: a render while it is typed in, which the value's
  /// change itself may cause, does not take back what is half typed (`1.`, `-`). Out of the focus it shows what its
  /// signal holds. The input needs a key or an id, so that a render finds it again with another signal.
  pub fn keep_text_while_focused(mut self, keeps: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_keeps_text_while_focused(keeps);
      }
    });
    self
  }

  /// Whether all the input's text is selected as it takes the focus, so that what is typed takes its place: a
  /// name being renamed, a cell being edited, a text edited where it stands. A press that brings the focus puts
  /// the caret where it is, as in any input.
  /// Whether its selection stays painted while another element has the focus, in a color of its own: a toolbar
  /// over the selected words that takes the focus to make them bold still shows what it acts on. The selection is
  /// kept either way; off unless told, it is painted only while the input has the focus. The color is the
  /// selection's at half its opacity unless told ([`inactive_selection_color`](Self::inactive_selection_color)).
  pub fn keep_selection(mut self, keep: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_kept_selection(keep.then_some(None));
      }
    });
    self
  }

  /// Keeps its selection painted while another element has the focus, as [`keep_selection`](Self::keep_selection)
  /// does, in `color`: a role of the palette, or a color.
  pub fn inactive_selection_color(mut self, color: impl Into<crate::node::TextColor>) -> Self {
    let color = color.into();
    self.update_node(move |node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_kept_selection(Some(Some(color.clone())));
      }
    });
    self
  }

  pub fn select_on_focus(mut self, selects: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_select_on_focus(selects);
      }
    });
    self
  }

  /// The on-screen keyboard the input asks for: digits for a number, an `@` key for an email address. It
  /// changes nothing where there is no such keyboard.
  pub fn keyboard(mut self, keyboard: crate::node::node_kind::KeyboardKind) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_keyboard(node, keyboard));
    self
  }

  /// What the on-screen keyboard's Return key says. The key sends Enter whatever it says.
  pub fn return_key(mut self, return_key: crate::node::node_kind::ReturnKey) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_return_key(node, return_key));
    self
  }

  /// When the input is scrolled into view as it takes the focus: with the on-screen keyboard unless told
  /// otherwise, so a focus the app asks for moves no scroll where there is no such keyboard. See
  /// [`RevealOnFocus`](crate::node::node_kind::RevealOnFocus).
  pub fn reveal_on_focus(mut self, reveal: crate::node::node_kind::RevealOnFocus) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_reveal_on_focus(node, reveal));
    self
  }

  /// What the input holds, for a platform that fills inputs in: a phone offers the person's email addresses,
  /// a saved password, a code that just came. See [`ContentKind`] for what an input says without it.
  pub fn content(mut self, content: ContentKind) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_content(node, content));
    self
  }

  pub fn unmask(mut self) -> Self {
    self.update_node(crate::node::NodeUpdate::text_input_unmask);
    self
  }

  pub fn single_line(mut self) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_overflow(node, TextInputOverflow::Scroll));
    self
  }

  /// Whether a multiline input's lines wrap at its width: they do unless told otherwise. One whose lines do not
  /// wrap is as wide as its longest line, for what holds it to scroll sideways: a block of code.
  pub fn wrap(mut self, wrap: bool) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_line_wrap(wrap);
      }
    });
    self
  }

  /// Draws the numbers of a multiline input's lines, and bands behind the lines picked out, where it lays them
  /// out: see [`LineGutter`].
  pub fn line_gutter(mut self, gutter: LineGutter) -> Self {
    self.update_node(|node| {
      if let crate::node::node_kind::NodeKind::TextInput { state, .. } = node.node_kind() {
        state.set_gutter(Some(std::sync::Arc::new(gutter)));
      }
    });
    self
  }

  pub fn multiline(mut self) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_overflow(node, TextInputOverflow::Multiline));
    self
  }

  pub fn textarea(mut self) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_rows(node, 2, 6));
    self
  }

  pub fn rows(mut self, min_rows: usize, max_rows: usize) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_rows(node, min_rows, max_rows));
    self
  }

  pub fn min_rows(mut self, min_rows: usize) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_min_rows(node, min_rows));
    self
  }

  pub fn max_rows(mut self, max_rows: usize) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_max_rows(node, max_rows));
    self
  }

  pub fn rows_exact(mut self, rows: usize) -> Self {
    self.update_node(|node| crate::node::NodeUpdate::text_input_rows_exact(node, rows));
    self
  }
}

impl Default for TextInput {
  fn default() -> Self {
    Self::new(Signal::new(String::new()))
  }
}
