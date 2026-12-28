//! Styled spans of a text input: kept in the app's spans signal, moved with
//! every edit, recorded in the undo history with the text, and reported to
//! the app after every change the input makes.
use std::ops::Range;

use super::*;
use crate::components::{
  InlineObject, LinkClick, ParagraphKind, ParagraphStyles, RichText, SelectionStyle, SpanStyle, StyledChange,
  StyledEdit, StyledSpan, StyledText, TextMark, styled_text as spans_ops,
};

type ChangeHandler = Arc<dyn Fn(&StyledChange) + Send + Sync>;
type CopyFormat = Arc<dyn Fn(&StyledText) -> String + Send + Sync>;
type LinkHandler = Arc<dyn Fn(&LinkClick) + Send + Sync>;

/// The spans in canonical form for one version of the value and of the
/// spans signal, so reading them copies nothing until either changes.
#[derive(Clone)]
struct SpansCache {
  value_version: u64,
  spans_version: u64,
  spans: Arc<Vec<StyledSpan>>,
}

/// What makes an input styled. Its hooks come from the builder on every
/// render; the rest is runtime state kept across renders.
#[derive(Clone, Default)]
pub(super) struct StyledState {
  spans: Option<Signal<Vec<StyledSpan>>>,
  /// The spans signal's version the input last wrote or read, to notice an
  /// app's write and lay the input out again.
  synced_version: u64,
  cache: Option<SpansCache>,
  /// What each paragraph is, where the input has kinds of paragraphs, and how each kind is drawn.
  paragraphs: Option<Signal<Vec<ParagraphKind>>>,
  paragraph_styles: Option<Arc<ParagraphStyles>>,
  /// The paragraphs signal's version the input last wrote or read.
  paragraphs_synced: u64,
  /// The things in the text that are not text, where the input has them: see [`InlineObject`].
  objects: Option<Signal<Vec<InlineObject>>>,
  /// The objects signal's version the input last wrote or read.
  objects_synced: u64,
  /// The objects the input's child nodes were built for, a child for each, in order. An edit moves the objects
  /// before the app builds the children again: until then a child is told from the others by what it shows.
  object_nodes: Arc<[InlineObject]>,
  /// The style the next typed text takes, set by the app, while the caret
  /// stays at the offset it was set at with nothing selected.
  pending: Option<(usize, SpanStyle)>,
  /// Whether an object selected alone has a handle that a drag makes it wider or narrower by.
  resizable_objects: bool,
  /// The drag of that handle in progress.
  resize: Option<ObjectResize>,
  /// Whether the pointer is on the handle.
  handle_hovered: bool,
  on_change: Vec<ChangeHandler>,
  copy_format: Option<CopyFormat>,
  /// A copy keeps the Markdown of the selection beside its text, and a paste that has Markdown is inserted with
  /// its marks and kinds.
  rich_clipboard: bool,
  on_link_click: Vec<LinkHandler>,
  /// The look of the marks of this input, in place of the theme's.
  text_marks: Option<Arc<crate::app::theme::ThemeTextMarks>>,
  /// Whether a press on the box of an item of a checklist checks it or unchecks it.
  checks_on_press: bool,
  /// Whether what a `<details>` block holds is folded while the block is not open, and a press on its summary's
  /// chevron turns it for this input alone: an input that is read. Else every block is shown open, and a press
  /// turns what the text says of it.
  folds_details: bool,
  /// The `<details>` blocks a press turned from how the text says they begin, by their place among the blocks of
  /// the text.
  turned_details: Vec<usize>,
  /// The look of each link the input was built with, in the order of its text: empty where its links are drawn
  /// as the marks they are.
  link_looks: Arc<[spans_ops::InputLinkLook]>,
  /// The runs of paragraphs drawn as blocks of their own, as the input was built: see
  /// [`spans_ops::InputBlock`].
  blocks: Arc<[spans_ops::InputBlock]>,
  /// The input is a document: read, with no focus and no caret of its own. Its selection is this state's, which
  /// the selectable texts of the page share, where the document is selectable.
  document: Option<crate::node::node_kind::TextState>,
  /// Whether a document is as wide as its text ([`TextInputState::set_document_fits`]).
  document_fits: bool,
  /// The bytes of a document's text that are how it is shown and no part of what it says
  /// ([`TextInputState::set_generated`]), in the order of the text.
  generated: Arc<[Range<usize>]>,
  /// The paragraphs whose marker is a child node of the input, each with the node's place among the input's
  /// children ([`TextInputState::set_marker_children`]).
  marker_children: Arc<[(usize, usize)]>,
  /// What is told a `<details>` block is turned, with its place among the blocks of the text, in place of the
  /// input turning it for itself ([`TextInputState::set_details_turned`]).
  details_turned: Option<Arc<dyn Fn(usize) + Send + Sync>>,
}

impl StyledState {
  pub(super) fn is_bound(&self) -> bool {
    self.spans.is_some()
  }

  /// Whether what a `<details>` block holds is folded while the block is not open.
  pub(super) fn folds(&self) -> bool {
    self.folds_details
  }

  pub(super) fn copy_runtime_state_from(&mut self, old: &Self) {
    if let (Some(new), Some(previous)) = (&self.spans, &old.spans)
      && new.id() == previous.id()
    {
      self.synced_version = old.synced_version;
      self.cache = old.cache.clone();
    }
    if let (Some(new), Some(previous)) = (&self.paragraphs, &old.paragraphs)
      && new.id() == previous.id()
    {
      self.paragraphs_synced = old.paragraphs_synced;
    }
    if let (Some(new), Some(previous)) = (&self.objects, &old.objects)
      && new.id() == previous.id()
    {
      self.objects_synced = old.objects_synced;
    }
    self.pending = old.pending.clone();
    // A drag of an object's handle goes on over the renders its own changes ask for.
    self.resize = old.resize.clone();
    self.handle_hovered = old.handle_hovered;
    // What a person opened stays open over a render.
    self.turned_details = old.turned_details.clone();
    // What is selected of a document stays selected over a render.
    if let (Some(new), Some(previous)) = (&self.document, &old.document) {
      new.copy_selection_from(previous);
    }
  }
}

/// How near the corner of an object the pointer takes its handle, and the least an object is made.
const OBJECT_HANDLE_REACH: f32 = 8.0;
const OBJECT_LEAST_WIDTH: f32 = 16.0;

/// A drag of the handle of an object: the byte of the object, where the drag began in the text and how wide the
/// object was then, the most it can be, and whether the drag changed it yet.
#[derive(Clone)]
struct ObjectResize {
  at: usize,
  from_x: f32,
  from_width: f32,
  most: f32,
  changed: bool,
}

/// The spans and the typing style captured before an edit changes the text.
pub(super) struct SpansBeforeEdit {
  spans: Arc<Vec<StyledSpan>>,
  style: SpanStyle,
  /// The kinds of the paragraphs and where each paragraph was, where the input has kinds.
  paragraphs: Option<(SnapshotParagraphs, Vec<Range<usize>>)>,
  /// The objects of the text, where the input has them.
  objects: Option<SnapshotObjects>,
}

/// The spans a snapshot of the undo history keeps, shared.
pub(super) type SnapshotSpans = Arc<Vec<StyledSpan>>;

/// The kinds of the paragraphs a snapshot of the undo history keeps, shared.
pub(super) type SnapshotParagraphs = Arc<Vec<ParagraphKind>>;

/// The objects a snapshot of the undo history keeps, shared.
pub(super) type SnapshotObjects = Arc<Vec<InlineObject>>;

/// Text inserted with its own spans, with the kinds of its paragraphs where it brings them, and with the objects
/// that are in it, their bytes counted from its start.
pub(super) struct InsertedText<'a> {
  pub(super) styled: &'a StyledText,
  pub(super) kinds: Option<&'a [ParagraphKind]>,
  pub(super) objects: &'a [InlineObject],
}

impl TextInputState {
  pub(crate) fn set_spans_signal(&self, spans: Signal<Vec<StyledSpan>>) {
    let mut inner = self.inner.lock();
    if inner
      .styled
      .spans
      .as_ref()
      .is_some_and(|bound| bound.id() == spans.id())
    {
      return;
    }
    inner.styled.synced_version = spans.version();
    inner.styled.cache = None;
    inner.styled.spans = Some(spans);
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  /// Binds the kinds of the input's paragraphs and how each kind is drawn.
  pub(crate) fn set_paragraphs(&self, kinds: Signal<Vec<ParagraphKind>>, styles: ParagraphStyles) {
    let mut inner = self.inner.lock();
    let same_signal = inner
      .styled
      .paragraphs
      .as_ref()
      .is_some_and(|bound| bound.id() == kinds.id());
    let same_styles = inner
      .styled
      .paragraph_styles
      .as_ref()
      .is_some_and(|held| **held == styles);
    if same_signal && same_styles {
      return;
    }
    if !same_signal {
      inner.styled.paragraphs_synced = kinds.version();
      inner.styled.paragraphs = Some(kinds);
    }
    if !same_styles {
      inner.styled.paragraph_styles = Some(Arc::new(styles));
    }
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  /// Binds the objects of the input's text. `built` are those its child nodes were built for, a child for each,
  /// in order.
  pub(crate) fn set_objects(&self, objects: Signal<Vec<InlineObject>>, built: Vec<InlineObject>) {
    let mut inner = self.inner.lock();
    let same_signal = inner
      .styled
      .objects
      .as_ref()
      .is_some_and(|bound| bound.id() == objects.id());
    let same_nodes = inner.styled.object_nodes.as_ref() == built.as_slice();
    if !same_signal {
      inner.styled.objects_synced = objects.version();
      inner.styled.objects = Some(objects);
    }
    if !same_nodes {
      inner.styled.object_nodes = built.into();
    }
    drop(inner);
    if !(same_signal && same_nodes) {
      self.mark_layout_dirty_keeping_scroll();
    }
  }

  /// The objects of the current text, in its order, shared; `None` for an input without objects.
  pub(crate) fn current_objects(&self) -> Option<SnapshotObjects> {
    let signal = {
      let inner = self.inner.lock();
      if inner.mask.is_some() || inner.styled.spans.is_none() {
        return None;
      }
      inner.styled.objects.clone()?
    };
    let value = self.shared_value();
    Some(Arc::new(signal.with_untracked(|objects| {
      spans_ops::normalize_objects(&value, objects.clone())
    })))
  }

  /// The objects of the text the input shows: the current ones, moved over a composition in progress.
  pub(crate) fn shown_objects(&self) -> Option<SnapshotObjects> {
    let objects = self.current_objects()?;
    let Some(composed) = self.composed_text() else {
      return Some(objects);
    };
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    let inserted = composed.len() + (end - start) - value.len();
    Some(Arc::new(spans_ops::splice_objects(&objects, start..end, inserted)))
  }

  /// For each object the input shows, in order, which of the input's child nodes was built for it: the next
  /// one, in the order they were built, that shows the same thing. `None` for an object no child was built for
  /// yet; a child no object is left for is in none.
  pub(crate) fn object_children(&self) -> Vec<Option<usize>> {
    let Some(objects) = self.shown_objects() else {
      return Vec::new();
    };
    let built = self.inner.lock().styled.object_nodes.clone();
    let mut next = 0;
    objects
      .iter()
      .map(|object| {
        let found = next + built[next..].iter().position(|node| node.same_thing(object))?;
        next = found + 1;
        Some(found)
      })
      .collect()
  }

  /// The bytes of each object of the current text: what is one thing to the caret in a styled input.
  pub(super) fn object_ranges(&self) -> Vec<Range<usize>> {
    self
      .current_objects()
      .map(|objects| objects.iter().map(InlineObject::range).collect())
      .unwrap_or_default()
  }

  /// The object whose box is at `(x, y)`, in the coordinates the caret is placed by: its bytes.
  pub(super) fn object_at_point(&self, x: f32, y: f32) -> Option<Range<usize>> {
    let objects = self.current_objects().filter(|objects| !objects.is_empty())?;
    let layout = self.token_layout()?;
    let (x, y) = {
      let inner = self.inner.lock();
      (x + inner.scroll_x, y + inner.scroll_y())
    };
    let room = layout
      .objects
      .iter()
      .find(|room| x >= room.x && x < room.x + room.width && y >= room.y && y < room.y + room.height)?;
    objects
      .iter()
      .find(|object| object.at == room.byte)
      .map(InlineObject::range)
  }

  pub(crate) fn set_resizable_objects(&self, resizable: bool) {
    self.inner.lock().styled.resizable_objects = resizable;
  }

  /// The object that has a handle: the one the selection is, where it is one object and nothing else, in an
  /// input whose objects are resized. Its box, in the coordinates the glyphs have, and its record.
  pub(crate) fn resized_object(
    &self,
  ) -> Option<(crate::app::glyph_engine::input_tokens::InputObjectBox, InlineObject)> {
    if !self.inner.lock().styled.resizable_objects {
      return None;
    }
    let (start, end) = self.selection_bounds()?;
    let objects = self.current_objects()?;
    let object = objects
      .iter()
      .find(|object| object.at == start && object.range().end == end)?
      .clone();
    // A block kept as it was written has no width of its own to give.
    if object.kind == crate::components::InlineObjectKind::Markdown {
      return None;
    }
    let layout = self.token_layout()?;
    let room = *layout.objects.iter().find(|room| room.byte == object.at)?;
    Some((room, object))
  }

  /// The object whose handle is at `(x, y)`, in the coordinates the caret is placed by.
  fn object_handle_at(
    &self,
    x: f32,
    y: f32,
  ) -> Option<(crate::app::glyph_engine::input_tokens::InputObjectBox, InlineObject)> {
    let (room, object) = self.resized_object()?;
    let (x, y) = {
      let inner = self.inner.lock();
      (x + inner.scroll_x, y + inner.scroll_y())
    };
    let near = |point: f32, corner: f32| (point - corner).abs() <= OBJECT_HANDLE_REACH;
    (near(x, room.x + room.width) && near(y, room.y + room.height)).then_some((room, object))
  }

  /// Starts a drag of the handle at `(x, y)`: `false` where there is none there.
  pub(super) fn begin_object_resize(&self, x: f32, y: f32) -> bool {
    self.inner.lock().styled.resize = None;
    let Some((room, object)) = self.object_handle_at(x, y) else {
      return false;
    };
    let most = self
      .token_layout()
      .map(|layout| layout.config.width)
      .filter(|width| width.is_finite() && *width < 100_000.0)
      .unwrap_or(f32::MAX);
    let mut inner = self.inner.lock();
    inner.styled.resize = Some(ObjectResize {
      at: object.at,
      from_x: x + inner.scroll_x,
      from_width: room.width,
      most,
      changed: false,
    });
    true
  }

  /// Moves a drag of a handle to `x`: the object is as much wider as the pointer went. `false` where no drag
  /// is in progress.
  pub(super) fn drag_object_resize(&self, x: f32) -> bool {
    let (resize, scroll_x) = {
      let inner = self.inner.lock();
      let Some(resize) = inner.styled.resize.clone() else {
        return false;
      };
      (resize, inner.scroll_x)
    };
    let least = OBJECT_LEAST_WIDTH.min(resize.most);
    let width = (resize.from_width + x + scroll_x - resize.from_x).clamp(least, resize.most.max(least));
    let width = width.round() as u32;
    let Some(objects) = self.current_objects() else {
      return true;
    };
    let Some(index) = objects.iter().position(|object| object.at == resize.at) else {
      return true;
    };
    // An object with no width of its own is as wide as it was laid out until the drag moves it.
    let held = objects[index].width.unwrap_or(resize.from_width.round() as u32);
    if held == width {
      return true;
    }
    if !resize.changed {
      self.push_undo_snapshot();
      if let Some(resize) = self.inner.lock().styled.resize.as_mut() {
        resize.changed = true;
      }
    }
    let mut changed = objects.to_vec();
    changed[index].width = Some(width);
    self.write_objects(changed);
    self.mark_layout_dirty_keeping_scroll();
    true
  }

  /// Ends a drag of a handle: what it changed is reported, once.
  pub(crate) fn end_object_resize(&self) {
    let Some(resize) = self.inner.lock().styled.resize.take() else {
      return;
    };
    if !resize.changed {
      return;
    }
    if let Some(spans) = self.current_spans() {
      let range = resize.at..resize.at + crate::components::OBJECT_CHARACTER.len_utf8();
      self.commit_spans(spans.to_vec(), StyledEdit::Style { range });
    }
  }

  /// Notes whether the pointer, at `point` in the coordinates the caret is placed by, is on a handle.
  pub(super) fn hover_object_handle(&self, point: Option<(f32, f32)>) {
    let on = point.is_some_and(|(x, y)| self.object_handle_at(x, y).is_some());
    self.inner.lock().styled.handle_hovered = on;
  }

  /// Whether the pointer is on the handle of an object, or drags it: what the cursor says.
  pub(crate) fn object_handle_hovered(&self) -> bool {
    let inner = self.inner.lock();
    inner.styled.handle_hovered || inner.styled.resize.is_some()
  }

  /// Writes the objects, without a report.
  fn write_objects(&self, objects: Vec<InlineObject>) {
    let Some(signal) = self.inner.lock().styled.objects.clone() else {
      return;
    };
    if signal.with_untracked(|current| *current != objects) {
      signal.set(objects);
    }
    self.inner.lock().styled.objects_synced = signal.version();
  }

  /// Puts back the objects of an undo snapshot. The spans are put back after them, which reports the change.
  pub(super) fn restore_objects(&self, objects: SnapshotObjects) {
    self.write_objects(objects.to_vec());
  }

  /// Moves the objects over an edit that replaced `range` with `inserted` bytes, among them `added`, whose
  /// bytes are counted from the start of what was inserted: before the spans are committed and the change is
  /// reported.
  fn splice_objects(&self, edit: &SpansBeforeEdit, range: &Range<usize>, inserted: usize, added: &[InlineObject]) {
    let Some(objects) = &edit.objects else {
      return;
    };
    let moved = spans_ops::splice_objects(objects, range.clone(), inserted);
    let moved = spans_ops::place_objects(moved, range.start, added);
    self.write_objects(spans_ops::normalize_objects(&self.shared_value(), moved));
  }

  /// Puts an object in place of the selection, as one undo step. `false` for an input without objects, and
  /// where an `on_input` handler refused the edit.
  pub(crate) fn insert_object(&self, object: &InlineObject, keyboard: &KeyboardEvent) -> bool {
    if self.current_objects().is_none() {
      return false;
    }
    let text = StyledText::plain(crate::components::OBJECT_CHARACTER.to_string());
    let object = InlineObject {
      at: 0,
      ..object.clone()
    };
    let insert = InsertedText {
      styled: &text,
      kinds: None,
      objects: std::slice::from_ref(&object),
    };
    self.replace_selection_inserting(&insert, keyboard)
  }

  /// The kinds of the paragraphs of the current text, one for each, shared;
  /// `None` for an input without kinds of paragraphs.
  pub(crate) fn current_paragraphs(&self) -> Option<SnapshotParagraphs> {
    let signal = {
      let inner = self.inner.lock();
      if inner.mask.is_some() || inner.styled.spans.is_none() {
        return None;
      }
      inner.styled.paragraphs.clone()?
    };
    let count = spans_ops::paragraph_ranges(&self.shared_value()).len();
    Some(Arc::new(
      signal.with_untracked(|kinds| spans_ops::normalize_kinds(kinds.clone(), count)),
    ))
  }

  /// What the input draws its paragraphs as: the kind of each paragraph of
  /// the text it shows (with a composition in progress), and the styles of
  /// the kinds.
  pub(crate) fn paragraph_display(&self) -> Option<(SnapshotParagraphs, Arc<ParagraphStyles>)> {
    let styles = self.inner.lock().styled.paragraph_styles.clone()?;
    let kinds = self.current_paragraphs()?;
    // A `<details>` block a press turned is shown as it was turned, where the input folds them.
    let kinds = {
      let inner = self.inner.lock();
      let turned = &inner.styled.turned_details;
      if inner.styled.folds_details && !turned.is_empty() {
        let mut shown = kinds.to_vec();
        let summaries = shown
          .iter_mut()
          .filter(|kind| matches!(kind.leaf(), ParagraphKind::Summary { .. }));
        for (ordinal, kind) in summaries.enumerate() {
          if let ParagraphKind::Summary { open } = kind.leaf()
            && turned.contains(&ordinal)
          {
            *kind = kind.with_leaf(ParagraphKind::Summary { open: !open });
          }
        }
        Arc::new(shown)
      } else {
        kinds
      }
    };
    let Some(composed) = self.composed_text() else {
      return Some((kinds, styles));
    };
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    let inserted = composed.len() + (end - start) - value.len();
    let shown = spans_ops::splice_kinds(
      &kinds,
      &spans_ops::paragraph_ranges(&value),
      &spans_ops::paragraph_ranges(&composed),
      start..end,
      inserted,
    );
    Some((Arc::new(shown), styles))
  }

  /// Writes the kinds of the paragraphs, without a report.
  fn write_paragraphs(&self, kinds: Vec<ParagraphKind>) {
    let Some(signal) = self.inner.lock().styled.paragraphs.clone() else {
      return;
    };
    if signal.with_untracked(|current| *current != kinds) {
      signal.set(kinds);
    }
    self.inner.lock().styled.paragraphs_synced = signal.version();
  }

  /// Puts back the kinds of an undo snapshot. The spans are put back after
  /// them, which reports the change.
  pub(super) fn restore_paragraphs(&self, kinds: SnapshotParagraphs) {
    self.write_paragraphs(kinds.to_vec());
  }

  /// The paragraphs the selection touches, or the one the caret is in: their
  /// indices, and where each paragraph of the text is.
  fn selected_paragraph_range(&self) -> (Range<usize>, Vec<Range<usize>>) {
    let value = self.shared_value();
    let ranges = spans_ops::paragraph_ranges(&value);
    let (start, end) = self.selection_or_caret(&value);
    let first = spans_ops::paragraph_of(&ranges, start);
    let last = spans_ops::paragraph_of(&ranges, end);
    (first..last + 1, ranges)
  }

  /// The kinds of the paragraphs the selection touches, in order.
  pub(crate) fn selected_paragraphs(&self) -> Option<Vec<ParagraphKind>> {
    let kinds = self.current_paragraphs()?;
    let (range, _) = self.selected_paragraph_range();
    Some(kinds[range].to_vec())
  }

  /// The paragraph the caret is in: its index, its kind and where its text is.
  pub(crate) fn caret_paragraph(&self) -> Option<(usize, ParagraphKind, Range<usize>)> {
    let kinds = self.current_paragraphs()?;
    let value = self.shared_value();
    let ranges = spans_ops::paragraph_ranges(&value);
    let caret = clamp_to_char_boundary(&value, self.inner.lock().caret);
    let index = spans_ops::paragraph_of(&ranges, caret);
    Some((index, kinds[index], ranges[index].clone()))
  }

  /// Makes every paragraph the selection touches a `kind`, as one undo
  /// step. `false` where they all are already, and for an input without
  /// kinds of paragraphs.
  pub(crate) fn set_paragraph_kind(&self, kind: ParagraphKind) -> bool {
    self.set_paragraph_kinds(kind, false)
  }

  /// Makes every paragraph the selection touches a `kind` in the blocks it stands in
  /// ([`ParagraphKind::with_leaf`]), as one undo step: an item of a list in a quote stays in the quote.
  pub(crate) fn set_paragraph_leaf(&self, kind: ParagraphKind) -> bool {
    self.set_paragraph_kinds(kind, true)
  }

  fn set_paragraph_kinds(&self, kind: ParagraphKind, held_blocks: bool) -> bool {
    let Some(kinds) = self.current_paragraphs() else {
      return false;
    };
    let kind = kind.canonical();
    // A table is made as a table ([`Self::insert_table`]), not a paragraph at a time.
    if kind.is_cell() {
      return false;
    }
    let (range, _) = self.selected_paragraph_range();
    // An item made an item of another list stays as deep as it was, and a cell stays a cell of its table.
    let made = |held: ParagraphKind| {
      let kind = if kind.is_item() && held.is_item() && kind.depth() == 0 {
        kind.with_depth(held.depth())
      } else {
        kind
      };
      if held.is_cell() {
        held
      } else if held_blocks {
        held.with_leaf(kind)
      } else {
        kind
      }
    };
    if kinds[range.clone()].iter().all(|held| *held == made(*held)) {
      return false;
    }
    let mut changed = kinds.to_vec();
    for held in &mut changed[range.clone()] {
      *held = made(*held);
    }
    self.push_undo_snapshot();
    self.write_paragraphs(changed);
    if let Some(spans) = self.current_spans() {
      self.commit_spans(spans.to_vec(), StyledEdit::Paragraphs { range });
    }
    self.mark_layout_dirty();
    true
  }

  /// Moves the kinds of the paragraphs over an edit, before its spans are
  /// committed and the change is reported.
  fn splice_paragraphs(&self, edit: &SpansBeforeEdit, range: &Range<usize>, inserted: usize) {
    let Some((kinds, before)) = &edit.paragraphs else {
      return;
    };
    let after = spans_ops::paragraph_ranges(&self.shared_value());
    let mut kinds = spans_ops::splice_kinds(kinds, before, &after, range.clone(), inserted);
    // A divider holds no text: one an edit put text in is body text.
    for (kind, paragraph) in kinds.iter_mut().zip(&after) {
      if kind.leaf() == ParagraphKind::Divider && !paragraph.is_empty() {
        *kind = kind.with_leaf(ParagraphKind::Body);
      }
    }
    self.write_paragraphs(kinds);
  }

  pub(crate) fn add_styled_change_handler(&self, handler: impl Fn(&StyledChange) + Send + Sync + 'static) {
    self.inner.lock().styled.on_change.push(Arc::new(handler));
  }

  pub(crate) fn set_copy_format(&self, format: impl Fn(&StyledText) -> String + Send + Sync + 'static) {
    self.inner.lock().styled.copy_format = Some(Arc::new(format));
  }

  pub(crate) fn add_link_click_handler(&self, handler: impl Fn(&LinkClick) + Send + Sync + 'static) {
    self.inner.lock().styled.on_link_click.push(Arc::new(handler));
  }

  /// Whether the input edits styled text: it has a spans signal and is not
  /// masked.
  pub(crate) fn is_styled(&self) -> bool {
    let inner = self.inner.lock();
    inner.styled.spans.is_some() && inner.mask.is_none()
  }

  /// The value. A copy: the value signal's own allocation is never shared,
  /// since `Signal::update` writes it in place.
  fn shared_value(&self) -> String {
    self.value()
  }

  /// The spans of the current text in canonical form, shared; `None` for a
  /// plain input. They are normalized again only after the value or the
  /// spans signal changed.
  pub(crate) fn current_spans(&self) -> Option<SnapshotSpans> {
    let (signal, cache) = {
      let inner = self.inner.lock();
      if inner.mask.is_some() {
        return None;
      }
      (inner.styled.spans.clone()?, inner.styled.cache.clone())
    };
    let versions = (self.value.version(), signal.version());
    if let Some(cache) = cache.filter(|cache| (cache.value_version, cache.spans_version) == versions) {
      return Some(cache.spans);
    }
    let value = self.shared_value();
    let spans = Arc::new(signal.with_untracked(|spans| spans_ops::normalize(&value, spans.clone())));
    self.inner.lock().styled.cache = Some(SpansCache {
      value_version: versions.0,
      spans_version: versions.1,
      spans: spans.clone(),
    });
    Some(spans)
  }

  pub(crate) fn styled_text(&self) -> Option<StyledText> {
    let spans = self.current_spans()?;
    Some(StyledText {
      text: self.value(),
      spans: spans.to_vec(),
    })
  }

  /// What the input draws: the text, with a composition in progress in the
  /// style typing would give it, and its spans. `None` for a plain input
  /// and for an empty one showing its placeholder, unless `empty` asks for that one too: an input whose kinds
  /// of paragraphs are drawn lays its one empty paragraph out as what it is, and its placeholder in it.
  pub(crate) fn styled_display(&self, empty: bool) -> Option<(Arc<str>, SnapshotSpans)> {
    let spans = self.current_spans()?;
    let Some(composed) = self.composed_text() else {
      if self.is_showing_placeholder() && !(empty && self.current_paragraphs().is_some()) {
        return None;
      }
      return Some((self.shared_value().into(), spans));
    };
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    let inserted = composed.len() + (end - start) - value.len();
    let style = self.typing_style_for(&value, &spans);
    let spans = spans_ops::splice(&spans, start..end, inserted, &style);
    Some((composed.into(), Arc::new(spans)))
  }

  /// Notices an app's write of the objects signal: the input lays out again.
  fn sync_external_objects(&self) {
    let mut inner = self.inner.lock();
    let Some(version) = inner.styled.objects.as_ref().map(Signal::version) else {
      return;
    };
    if version == inner.styled.objects_synced {
      return;
    }
    inner.styled.objects_synced = version;
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  /// Notices an app's write of the spans signal: the input lays out again
  /// and drops a pending typing style.
  pub(super) fn sync_external_spans(&self) {
    self.sync_external_paragraphs();
    self.sync_external_objects();
    let mut inner = self.inner.lock();
    let Some(version) = inner.styled.spans.as_ref().map(Signal::version) else {
      return;
    };
    if version == inner.styled.synced_version {
      return;
    }
    inner.styled.synced_version = version;
    inner.styled.pending = None;
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  /// Notices an app's write of the paragraphs signal: the input lays out again.
  fn sync_external_paragraphs(&self) {
    let mut inner = self.inner.lock();
    let Some(version) = inner.styled.paragraphs.as_ref().map(Signal::version) else {
      return;
    };
    if version == inner.styled.paragraphs_synced {
      return;
    }
    inner.styled.paragraphs_synced = version;
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  /// Captures what an edit needs before it changes the text.
  pub(super) fn styled_before_edit(&self) -> Option<SpansBeforeEdit> {
    let spans = self.current_spans()?;
    let value = self.shared_value();
    let style = self.typing_style_for(&value, &spans);
    let paragraphs = self
      .current_paragraphs()
      .map(|kinds| (kinds, spans_ops::paragraph_ranges(&value)));
    Some(SpansBeforeEdit {
      spans,
      style,
      paragraphs,
      objects: self.current_objects(),
    })
  }

  /// Moves the spans over an edit that replaced `range` with `inserted`
  /// bytes typed in the captured style, and reports the change.
  pub(super) fn styled_after_edit(&self, edit: Option<SpansBeforeEdit>, range: Range<usize>, inserted: usize) {
    let Some(edit) = edit else {
      return;
    };
    self.splice_paragraphs(&edit, &range, inserted);
    self.splice_objects(&edit, &range, inserted, &[]);
    let spans = spans_ops::splice(&edit.spans, range.clone(), inserted, &edit.style);
    self.commit_spans(
      spans,
      StyledEdit::Text {
        replaced: range,
        inserted,
      },
    );
  }

  /// Like [`Self::styled_after_edit`] for inserted text that brings its own
  /// spans, relative to its start.
  pub(super) fn styled_after_insert(
    &self,
    edit: Option<SpansBeforeEdit>,
    range: Range<usize>,
    inserted: &InsertedText<'_>,
  ) {
    let Some(edit) = edit else {
      return;
    };
    let (inserted, pasted, objects) = (inserted.styled, inserted.kinds, inserted.objects);
    self.splice_paragraphs(&edit, &range, inserted.text.len());
    self.splice_objects(&edit, &range, inserted.text.len(), objects);
    if let (Some(pasted), Some(kinds)) = (pasted, self.current_paragraphs()) {
      let after = spans_ops::paragraph_ranges(&self.shared_value());
      self.write_paragraphs(spans_ops::place_kinds(
        kinds.to_vec(),
        &after,
        range.start,
        inserted.text.len(),
        pasted,
      ));
    }
    let start = range.start;
    let mut spans = spans_ops::splice(&edit.spans, range.clone(), inserted.text.len(), &SpanStyle::default());
    spans.extend(
      inserted
        .spans
        .iter()
        .map(|span| StyledSpan::new(span.range.start + start..span.range.end + start, span.style.clone())),
    );
    let spans = spans_ops::normalize(&self.shared_value(), spans);
    self.commit_spans(
      spans,
      StyledEdit::Text {
        replaced: range,
        inserted: inserted.text.len(),
      },
    );
  }

  /// Puts back the spans of an undo snapshot.
  pub(super) fn restore_spans(&self, spans: SnapshotSpans) {
    self.commit_spans(spans.to_vec(), StyledEdit::Replaced);
  }

  /// Writes `spans` for the current text and reports the change to the
  /// app's change handlers, sharing the spans with them.
  fn commit_spans(&self, spans: Vec<StyledSpan>, edit: StyledEdit) {
    let (signal, handlers) = {
      let mut inner = self.inner.lock();
      let Some(signal) = inner.styled.spans.clone() else {
        return;
      };
      inner.styled.pending = None;
      (signal, inner.styled.on_change.clone())
    };
    let shared = Arc::new(spans);
    if signal.with_untracked(|current| current != shared.as_ref()) {
      signal.set(shared.to_vec());
    }
    {
      let mut inner = self.inner.lock();
      inner.styled.synced_version = signal.version();
      inner.styled.cache = Some(SpansCache {
        value_version: self.value.version(),
        spans_version: signal.version(),
        spans: shared.clone(),
      });
    }
    if handlers.is_empty() {
      return;
    }
    let change = StyledChange {
      value: self.value.clone(),
      spans: shared,
      paragraphs: self.current_paragraphs(),
      objects: self.current_objects(),
      edit,
    };
    for handler in handlers {
      handler(&change);
    }
  }

  /// The marks over the selection, or of the next typed text.
  pub(crate) fn selection_style(&self) -> Option<SelectionStyle> {
    let spans = self.current_spans()?;
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    if start < end {
      return Some(spans_ops::summarize(&spans, value.len(), start..end));
    }
    Some(SelectionStyle::of_style(&self.typing_style_for(&value, &spans)))
  }

  /// Turns `mark` on over the selection unless all of it has it, then off;
  /// with nothing selected, for the next typed text. `false` for a plain
  /// input.
  pub(crate) fn toggle_mark(&self, mark: TextMark) -> bool {
    let Some(style) = self.selection_style() else {
      return false;
    };
    let on = style.mark(mark) != crate::components::MarkPresence::All;
    self.set_mark(mark, on)
  }

  pub(crate) fn set_mark(&self, mark: TextMark, on: bool) -> bool {
    self.restyle_selection(|style| *style = std::mem::take(style).with(mark, on))
  }

  /// Links the selection to `target`, or unlinks it with `None`. With
  /// nothing selected it changes the link the caret is in, else the next
  /// typed text.
  pub(crate) fn set_link(&self, target: Option<Arc<str>>) -> bool {
    let Some(spans) = self.current_spans() else {
      return false;
    };
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    if start == end
      && let Some(range) = link_range(&spans, start).filter(|range| range.start < start && start < range.end)
    {
      return self.restyle_range(&spans, range, |style| style.link = target.clone());
    }
    self.restyle_selection(|style| style.link = target.clone())
  }

  /// Sets the style the next typed text takes at the caret; `None` goes
  /// back to the style of the text before the caret.
  pub(crate) fn set_pending_style(&self, style: Option<SpanStyle>) -> bool {
    if !self.is_styled() {
      return false;
    }
    let mut inner = self.inner.lock();
    inner.styled.pending = style.map(|style| (inner.caret, style));
    true
  }

  /// The selection with its spans, offsets from its start.
  pub(crate) fn selected_styled_text(&self) -> Option<StyledText> {
    let spans = self.current_spans()?;
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    Some(StyledText {
      text: value[start..end].to_owned(),
      spans: spans_ops::slice(&spans, start..end),
    })
  }

  /// The objects in the selection, their bytes counted from its start.
  fn selected_objects(&self) -> Vec<InlineObject> {
    let Some(objects) = self.current_objects() else {
      return Vec::new();
    };
    let (start, end) = self.selection_or_caret(&self.shared_value());
    spans_ops::slice_objects(&objects, start..end)
  }

  /// What copying the selection puts on the clipboard: the app's format of
  /// the styled selection when it gave one, else the selected text, with
  /// the label of an object in its place. Nothing while the input is
  /// masked, as a password field copies nothing.
  pub(crate) fn clipboard_selection(&self) -> Option<String> {
    if self.is_masked() {
      return None;
    }
    let selected = self.selected_text()?;
    let format = self.inner.lock().styled.copy_format.clone();
    match (format, self.selected_styled_text()) {
      (Some(format), Some(styled)) => Some(format(&styled)),
      _ => Some(spans_ops::text_with_labels(&selected, &self.selected_objects())),
    }
  }

  pub(crate) fn set_rich_clipboard(&self, on: bool) {
    self.inner.lock().styled.rich_clipboard = on;
  }

  /// The Markdown of the selection, which a copy keeps beside its text: its marks and the kinds of the
  /// paragraphs it touches. Only an input with kinds of paragraphs that keeps its formatting through the
  /// clipboard has one, and never while it is masked.
  pub(crate) fn clipboard_markdown(&self) -> Option<String> {
    if !self.inner.lock().styled.rich_clipboard || self.is_masked() {
      return None;
    }
    let kinds = self.current_paragraphs()?;
    let selected = self.selected_styled_text()?;
    if selected.text.is_empty() {
      return None;
    }
    let (range, _) = self.selected_paragraph_range();
    let rich =
      RichText::new(selected.text, selected.spans, kinds[range].to_vec()).with_objects(self.selected_objects());
    Some(rich.to_markdown())
  }

  /// Pastes formatted text into an input that keeps its formatting through the clipboard: the `markdown` beside
  /// the text, or the text itself where it reads as Markdown with block marks. `None` where the paste is plain
  /// text: an input without kinds of paragraphs, a caret in a line of code, a text that is not Markdown.
  pub(crate) fn paste_rich(&self, text: &str, markdown: Option<&str>, keyboard: &KeyboardEvent) -> Option<bool> {
    if !self.inner.lock().styled.rich_clipboard || self.is_masked() {
      return None;
    }
    let kinds = self.current_paragraphs()?;
    // Code is pasted into code as it is written.
    let (touched, _) = self.selected_paragraph_range();
    if kinds[touched.start].is_verbatim() {
      return None;
    }
    let source = match markdown {
      Some(markdown) => markdown,
      None if RichText::reads_as_markdown(text) => text,
      None => return None,
    };
    let rich = RichText::from_markdown(source);
    if rich.is_empty() {
      return None;
    }
    Some(self.replace_selection_rich(&rich, keyboard))
  }

  pub(crate) fn set_text_marks(&self, marks: Option<crate::app::theme::ThemeTextMarks>) {
    self.inner.lock().styled.text_marks = marks.map(Arc::new);
  }

  /// The look of the marks of this input where it has one of its own.
  pub(crate) fn text_marks(&self) -> Option<Arc<crate::app::theme::ThemeTextMarks>> {
    self.inner.lock().styled.text_marks.clone()
  }

  /// Sets the runs of paragraphs that are drawn as blocks of their own.
  pub(crate) fn set_blocks(&self, blocks: Vec<spans_ops::InputBlock>) {
    let mut inner = self.inner.lock();
    if inner.styled.blocks.as_ref() == blocks.as_slice() {
      return;
    }
    inner.styled.blocks = blocks.into();
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  pub(crate) fn blocks(&self) -> Arc<[spans_ops::InputBlock]> {
    self.inner.lock().styled.blocks.clone()
  }

  /// Sets the look of each link of the text the input was built with, in its order.
  pub(crate) fn set_link_looks(&self, looks: Vec<spans_ops::InputLinkLook>) {
    let mut inner = self.inner.lock();
    if inner.styled.link_looks.as_ref() == looks.as_slice() {
      return;
    }
    inner.styled.link_looks = looks.into();
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  pub(crate) fn link_looks(&self) -> Arc<[spans_ops::InputLinkLook]> {
    self.inner.lock().styled.link_looks.clone()
  }

  /// The links of the text as it is now, in its order: the bytes of each, its target and its title.
  pub(crate) fn current_links(&self) -> Vec<spans_ops::FoundLink> {
    self
      .current_spans()
      .map(|spans| spans_ops::link_ranges(&spans))
      .unwrap_or_default()
  }

  /// The links of the text, read so that what is being rendered is rendered again when the app writes the spans.
  pub(crate) fn tracked_links(&self) -> Vec<spans_ops::FoundLink> {
    let spans = self.inner.lock().styled.spans.clone();
    if let Some(spans) = spans {
      spans.with(|_| ());
    }
    self.current_links()
  }

  /// A link's node came under the pointer or left it, or took the focus or lost it: the link is drawn again in
  /// the look of its state, which is painted over the text as it is laid out
  /// (`LayoutEngine::input_link_ink`). Nothing is laid out again.
  pub(crate) fn link_state_changed(&self) {}

  /// Tells the input's link handlers that `click`'s link is followed.
  pub(crate) fn follow_link(&self, click: &LinkClick) {
    let handlers = self.inner.lock().styled.on_link_click.clone();
    for handler in handlers {
      handler(click);
    }
  }

  pub(crate) fn set_checks_on_press(&self, on: bool) {
    self.inner.lock().styled.checks_on_press = on;
  }

  /// Whether what a `<details>` block holds is folded while the block is not open: see
  /// [`Self::set_folds_details`].
  pub(crate) fn folds_details(&self) -> bool {
    self.inner.lock().styled.folds_details
  }

  /// Sets whether what a `<details>` block holds is folded while the block is not open, a press on the chevron
  /// of its summary turning it for this input alone. Off, every block is shown open, and a press on a chevron
  /// turns what the text says of the block, where the input lets a press check a box.
  pub(crate) fn set_folds_details(&self, on: bool) {
    let mut inner = self.inner.lock();
    if inner.styled.folds_details == on {
      return;
    }
    inner.styled.folds_details = on;
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  /// Makes the input a document: what it shows is read, it takes no focus and no caret, and where `selectable`
  /// its text is one of the selectable texts of the page, selected through with the texts round it and copied
  /// with them. Its selection is drawn while it is not focused, which it never is.
  pub(crate) fn set_document(&self, selectable: bool) {
    let text = crate::node::node_kind::TextState::new();
    text.set_selectable(selectable);
    // The byte at a point is the input's to say: it knows its rows, its boxes and its tables. Held weakly, as
    // the state of the text is the input's own.
    let (value, inner, dirty, subscribers) = (
      self.value.clone(),
      Arc::downgrade(&self.inner),
      self.layout_dirty.clone(),
      self.layout_subscribers.clone(),
    );
    text.set_locator(Some(Arc::new(move |x, y| {
      let state = TextInputState {
        value: value.clone(),
        inner: inner.upgrade()?,
        on_input: Arc::default(),
        layout_dirty: dirty.clone(),
        layout_subscribers: subscribers.clone(),
      };
      Some(state.closest_caret_to_point(x, y))
    })));
    let mut inner = self.inner.lock();
    inner.styled.document = Some(text);
    // In the selection's own color: what is selected of a document is never the selection of a field left behind.
    inner.kept_selection = Some(Some(crate::node::TextColor::Palette(
      crate::app::theme::PaletteColor::Selection,
    )));
  }

  /// Whether a document is as wide as its text and no wider: its blocks of code are then as wide as their own
  /// lines, where they fill the document's width otherwise.
  pub(crate) fn set_document_fits(&self, fits: bool) {
    self.inner.lock().styled.document_fits = fits;
  }

  pub(crate) fn document_fits(&self) -> bool {
    self.inner.lock().styled.document_fits
  }

  /// Says which bytes of a document's text are how it is shown and no part of what it says: the marks that keep
  /// a link's words in their order, and what the document shows after them (a host, an address). They are laid
  /// out and drawn with the text, and are in no copy of it, under no selection of it and in nothing that reads
  /// it. `generated` is in the order of the text, no range over another.
  pub(crate) fn set_generated(&self, generated: Vec<Range<usize>>) {
    let mut inner = self.inner.lock();
    if inner.styled.generated.as_ref() != generated.as_slice() {
      inner.styled.generated = generated.into();
    }
  }

  /// The parts of the bytes `range` that the text says: `range` without what is only shown
  /// ([`Self::set_generated`]).
  pub(crate) fn said(&self, range: Range<usize>) -> Vec<Range<usize>> {
    let generated = self.inner.lock().styled.generated.clone();
    let mut said = Vec::new();
    let mut from = range.start;
    for shown in generated.iter() {
      if shown.end <= from {
        continue;
      }
      if shown.start >= range.end {
        break;
      }
      if from < shown.start {
        said.push(from..shown.start);
      }
      from = from.max(shown.end);
    }
    if from < range.end {
      said.push(from..range.end);
    }
    said
  }

  /// The text as it is read by what is not shown it: an element's text, a tool that inspects it. What a
  /// document only shows ([`Self::set_generated`]) is left out.
  pub(crate) fn said_text(&self) -> Option<String> {
    let text = self.rendered_text()?;
    if self.inner.lock().styled.generated.is_empty() || self.value().len() != text.len() {
      return Some(text);
    }
    Some(
      self
        .said(0..text.len())
        .into_iter()
        .filter_map(|range| text.get(range))
        .collect(),
    )
  }

  /// Whether the input is a document ([`Self::set_document`]).
  pub(crate) fn is_document(&self) -> bool {
    self.inner.lock().styled.document.is_some()
  }

  /// The state of a document's selection, where the document is selectable: what the page's selection of texts
  /// reads and writes.
  pub(crate) fn document_text(&self) -> Option<crate::node::node_kind::TextState> {
    self
      .inner
      .lock()
      .styled
      .document
      .clone()
      .filter(|text| text.selectable())
  }

  /// The bytes `range` of a document as a copy takes them: each paragraph on a line of its own, an item of a list
  /// and a footnote that is copied from its start after what marks it (`- `, `1. `), the cells of a table's row
  /// on one line, each object as its label and a block of code as its language and its code.
  pub(crate) fn document_copy(&self, range: Range<usize>) -> String {
    let value = self.value();
    let objects = self.shown_objects().unwrap_or_default();
    let kinds = self.current_paragraphs();
    let kind_at = |index: usize| {
      kinds
        .as_ref()
        .and_then(|kinds| kinds.get(index).copied())
        .unwrap_or_default()
    };
    let mut out = String::new();
    // The number of the last item of each numbered list the paragraphs so far stand in, by its depth.
    let mut numbers: Vec<u32> = Vec::new();
    for (index, paragraph) in spans_ops::paragraph_ranges(&value).into_iter().enumerate() {
      let kind = kind_at(index);
      let leaf = kind.leaf();
      let depth = usize::from(leaf.depth());
      let number = match leaf {
        ParagraphKind::Ordered { start, .. } => {
          numbers.truncate(depth + 1);
          let next = numbers.get(depth).map_or(start, |last| last.saturating_add(1));
          numbers.resize(depth, 0);
          numbers.push(next);
          Some(next)
        }
        leaf if leaf.is_item() => {
          numbers.truncate(depth);
          None
        }
        ParagraphKind::Line { .. } => None,
        _ => {
          numbers.clear();
          None
        }
      };
      let (start, end) = (range.start.max(paragraph.start), range.end.min(paragraph.end));
      // What the document only shows is not copied.
      let said = if start < end { self.said(start..end) } else { Vec::new() };
      // An empty paragraph between what is copied is an empty line of it.
      let inside = if paragraph.is_empty() {
        range.start < paragraph.start && paragraph.end < range.end
      } else {
        !said.is_empty()
      };
      if !inside {
        continue;
      }
      if !out.is_empty() {
        // The cells of a row stand on one line.
        let beside = matches!(leaf, ParagraphKind::Cell { column, .. } if column > 0);
        out.push(if beside { ' ' } else { '\n' });
      }
      // What stands before a paragraph and is read is copied before it: the number of an item, `-` for the
      // dot of one, the mark of a footnote. The box of a task is no word, and is not copied.
      if start == paragraph.start {
        match (leaf, number) {
          (_, Some(number)) => out.push_str(&format!("{number}. ")),
          (ParagraphKind::Bullet { .. }, _) => out.push_str("- "),
          (ParagraphKind::Footnote { label }, _) if kind.containers().is_empty() => {
            out.push_str(label);
            out.push(' ');
          }
          _ => {}
        }
      }
      for piece in said {
        let held = spans_ops::slice_objects(&objects, piece.clone());
        // A block of code is copied as it is read: the language its bar names on a line, and its code.
        match held.as_slice() {
          [code] if code.kind == spans_ops::InlineObjectKind::Code && piece.len() == code.range().len() => {
            if !code.label.is_empty() {
              out.push_str(&code.label);
              out.push('\n');
            }
            out.push_str(&code.source);
          }
          // What an app draws in place of a list is copied as what it says.
          [view] if view.kind == spans_ops::InlineObjectKind::View && piece.len() == view.range().len() => {
            out.push_str(&view.source);
          }
          _ => out.push_str(&spans_ops::text_with_labels(&value[piece], &held)),
        }
      }
    }
    out
  }

  /// Where in a document's text each child node of the input stands that stands for something of the text: the
  /// node's place among the input's children, and the byte of the object it is, or of the paragraph it is the
  /// marker of. What walks a document's stops in the order it is read goes by it; a link's node says its own
  /// bytes.
  pub(crate) fn document_children(&self) -> Vec<(usize, usize)> {
    let mut placed = Vec::new();
    if let Some(objects) = self.shown_objects() {
      placed.extend(
        objects
          .iter()
          .zip(self.object_children())
          .filter_map(|(object, child)| Some((child?, object.at))),
      );
    }
    let markers = self.marker_children();
    if !markers.is_empty() {
      let ranges = spans_ops::paragraph_ranges(&self.shared_value());
      placed.extend(
        markers
          .iter()
          .filter_map(|(paragraph, child)| Some((*child, ranges.get(*paragraph)?.start))),
      );
    }
    placed
  }

  /// The stretches of a document's text that stay selected beside the one that is made: those a press with the
  /// platform's key held kept.
  pub(super) fn document_kept(&self, value: &str) -> Vec<Range<usize>> {
    let text = self.inner.lock().styled.document.clone();
    text.map_or_else(Vec::new, |text| text.kept_ranges(value))
  }

  /// Takes the selection the page made in a document as the input's own, which is what it draws.
  pub(super) fn sync_document_selection(&self) {
    let Some(text) = self.inner.lock().styled.document.clone() else {
      return;
    };
    let (caret, anchor) = text.selection_ends();
    let mut inner = self.inner.lock();
    (inner.caret, inner.selection_anchor) = (caret, anchor);
  }

  /// Where the paragraph starts whose box is under a point of the content box, the box of an item of a
  /// checklist or the chevron of a summary, where the input lets a press on it do something.
  fn check_under(&self, x: f32, y: f32) -> Option<usize> {
    let (checks, folds) = {
      let inner = self.inner.lock();
      (inner.styled.checks_on_press, inner.styled.folds_details)
    };
    if !checks && !folds {
      return None;
    }
    let layout = self.token_layout()?;
    let (x, y) = {
      let inner = self.inner.lock();
      (x + inner.scroll_x, y + inner.scroll_y())
    };
    let start = layout.check_at(x, y)?;
    // An input that only folds takes a press on a chevron, and none on a box.
    (checks || self.summary_at(start).is_some()).then_some(start)
  }

  /// The `<details>` block whose summary is the paragraph that starts at the byte `start`: its paragraph, and
  /// its place among the blocks of the text.
  fn summary_at(&self, start: usize) -> Option<(usize, usize)> {
    let kinds = self.current_paragraphs()?;
    let ranges = spans_ops::paragraph_ranges(&self.shared_value());
    let index = spans_ops::paragraph_of(&ranges, start);
    let summary = |kind: &ParagraphKind| matches!(kind.leaf(), ParagraphKind::Summary { .. });
    summary(kinds.get(index)?).then(|| (index, kinds[..index].iter().filter(|kind| summary(kind)).count()))
  }

  /// Says which paragraphs have a child node of the input over the box they draw before their text (a task's):
  /// the paragraph's place among the text's, and the node's among the input's children.
  pub(crate) fn set_marker_children(&self, children: Vec<(usize, usize)>) {
    let mut inner = self.inner.lock();
    if inner.styled.marker_children.as_ref() == children.as_slice() {
      return;
    }
    inner.styled.marker_children = children.into();
    drop(inner);
    self.mark_layout_dirty_keeping_scroll();
  }

  pub(crate) fn marker_children(&self) -> Arc<[(usize, usize)]> {
    self.inner.lock().styled.marker_children.clone()
  }

  /// Sets what is told that a `<details>` block is turned, with the block's place among those of the text: what
  /// holds the document turns it, and the input does not turn it for itself.
  pub(crate) fn set_details_turned(&self, turned: Option<Arc<dyn Fn(usize) + Send + Sync>>) {
    self.inner.lock().styled.details_turned = turned;
  }

  /// Turns the `ordinal`-th `<details>` block of the text, as a press on the chevron of its summary does.
  pub(crate) fn turn_summary(&self, ordinal: usize) -> bool {
    let Some(kinds) = self.current_paragraphs() else {
      return false;
    };
    let index = kinds
      .iter()
      .enumerate()
      .filter(|(_, kind)| matches!(kind.leaf(), ParagraphKind::Summary { .. }))
      .nth(ordinal)
      .map(|(index, _)| index);
    index.is_some_and(|index| self.turn_details(index, ordinal))
  }

  /// Turns the `<details>` block whose summary is the paragraph `index`, the `ordinal`-th of the text: for this
  /// input alone where it folds them, and else in the text, as one undo step.
  fn turn_details(&self, index: usize, ordinal: usize) -> bool {
    let told = self.inner.lock().styled.details_turned.clone();
    if let Some(told) = told {
      told(ordinal);
      return true;
    }
    if self.folds_details() {
      let mut inner = self.inner.lock();
      let turned = &mut inner.styled.turned_details;
      match turned.iter().position(|at| *at == ordinal) {
        Some(at) => {
          turned.remove(at);
        }
        None => turned.push(ordinal),
      }
      drop(inner);
      self.mark_layout_dirty_keeping_scroll();
      return true;
    }
    let Some(kinds) = self.current_paragraphs() else {
      return false;
    };
    let mut changed = kinds.to_vec();
    let Some(ParagraphKind::Summary { open }) = changed.get(index).map(|kind| kind.leaf()) else {
      return false;
    };
    changed[index] = changed[index].with_leaf(ParagraphKind::Summary { open: !open });
    self.push_undo_snapshot();
    self.write_paragraphs(changed);
    if let Some(spans) = self.current_spans() {
      self.commit_spans(
        spans.to_vec(),
        StyledEdit::Paragraphs {
          range: index..index + 1,
        },
      );
    }
    self.mark_layout_dirty_keeping_scroll();
    true
  }

  /// Whether a press at a point of the content box is on the box of a checklist's item that it checks.
  pub(crate) fn check_at_point(&self, x: f32, y: f32) -> bool {
    self.check_under(x, y).is_some()
  }

  /// Checks or unchecks the item of a checklist whose box is under a point of the content box, as one undo step,
  /// where the input lets a press do it. `false` where no box is there.
  pub(crate) fn press_check_at_point(&self, x: f32, y: f32) -> bool {
    let Some(start) = self.check_under(x, y) else {
      return false;
    };
    if let Some((index, ordinal)) = self.summary_at(start) {
      return self.turn_details(index, ordinal);
    }
    let ranges = spans_ops::paragraph_ranges(&self.shared_value());
    let index = spans_ops::paragraph_of(&ranges, start);
    self.toggle_checks(index..index + 1)
  }

  /// Checks the items of a checklist the selection touches, or unchecks them where they all are checked, as one
  /// undo step. `false` where it touches none.
  /// Moves the items of lists the selection touches (the one the caret is in with nothing selected) `by` lists in,
  /// or out where it is less than none, as one undo step: an item goes at most one list deeper than the item
  /// before it, and never less deep than the outermost list. `false` where none moves.
  pub(crate) fn shift_selected_items(&self, by: i8) -> bool {
    let Some(kinds) = self.current_paragraphs() else {
      return false;
    };
    let (range, _) = self.selected_paragraph_range();
    let range = range.start.min(kinds.len())..range.end.min(kinds.len());
    let mut changed = kinds.to_vec();
    for index in range.clone() {
      let held = changed[index];
      if !held.is_item() {
        continue;
      }
      // The deepest it may go: one list in from the item before it.
      let deepest = index
        .checked_sub(1)
        .map(|before| changed[before])
        .filter(|before| before.is_item() && before.same_blocks(held))
        .map_or(0, |before| before.depth().saturating_add(1));
      let depth = (i16::from(held.depth()) + i16::from(by)).clamp(0, i16::from(deepest.min(ParagraphKind::MAX_DEPTH)));
      changed[index] = held.with_depth(u8::try_from(depth).unwrap_or(0));
    }
    if changed == *kinds {
      return false;
    }
    self.push_undo_snapshot();
    self.write_paragraphs(changed);
    if let Some(spans) = self.current_spans() {
      self.commit_spans(spans.to_vec(), StyledEdit::Paragraphs { range });
    }
    self.mark_layout_dirty();
    true
  }

  pub(crate) fn toggle_selected_checks(&self) -> bool {
    let (range, _) = self.selected_paragraph_range();
    self.toggle_checks(range)
  }

  /// Checks the items of a checklist among the paragraphs `range`, or unchecks them where they all are checked.
  fn toggle_checks(&self, range: Range<usize>) -> bool {
    let Some(kinds) = self.current_paragraphs() else {
      return false;
    };
    let range = range.start.min(kinds.len())..range.end.min(kinds.len());
    let items: Vec<usize> = range
      .clone()
      .filter(|index| matches!(kinds[*index].leaf(), ParagraphKind::Checklist { .. }))
      .collect();
    if items.is_empty() {
      return false;
    }
    let checked = !items
      .iter()
      .all(|index| matches!(kinds[*index].leaf(), ParagraphKind::Checklist { checked: true, .. }));
    let mut changed = kinds.to_vec();
    for index in items {
      changed[index] = kinds[index].with_leaf(ParagraphKind::Checklist {
        checked,
        depth: kinds[index].depth(),
      });
    }
    self.push_undo_snapshot();
    self.write_paragraphs(changed);
    if let Some(spans) = self.current_spans() {
      self.commit_spans(spans.to_vec(), StyledEdit::Paragraphs { range });
    }
    self.mark_layout_dirty();
    true
  }

  /// Puts a divider after the paragraph the caret is in, or makes that paragraph one where it is empty body text,
  /// with a paragraph of body text after it that the caret is put in, as one undo step. `false` in an input
  /// without kinds of paragraphs.
  pub(crate) fn insert_divider(&self, keyboard: &KeyboardEvent) -> bool {
    let Some((index, kind, range)) = self.caret_paragraph() else {
      return false;
    };
    // A cell holds one paragraph: no divider goes into a table.
    if kind.is_cell() {
      return false;
    }
    let empty = range.is_empty() && kind == ParagraphKind::Body;
    let (at, text, divider) = if empty {
      (range.start, "\n", index)
    } else {
      (range.end, "\n\n", index + 1)
    };
    let len = self.shared_value().len();
    if !self.controller_select(at.min(len), at.min(len)) {
      return false;
    }
    if !self.replace_selection_text(text, keyboard) {
      return false;
    }
    // The edit is the undo step: the kinds it leaves are made what they are to be without another.
    let Some(kinds) = self.current_paragraphs() else {
      return true;
    };
    let mut changed = kinds.to_vec();
    if divider + 1 < changed.len() {
      // The divider stands in the blocks the paragraph does, and so does what follows it.
      changed[divider] = kind.with_leaf(ParagraphKind::Divider);
      changed[divider + 1] = kind.with_leaf(ParagraphKind::Body);
    }
    self.write_paragraphs(changed);
    if let Some(spans) = self.current_spans() {
      self.commit_spans(
        spans.to_vec(),
        StyledEdit::Paragraphs {
          range: divider..divider + 2,
        },
      );
    }
    self.mark_layout_dirty();
    true
  }

  /// Whether the text has a table in it: what an edit asks before it looks at what it touches.
  fn has_tables(&self) -> bool {
    let Some(signal) = self.inner.lock().styled.paragraphs.clone() else {
      return false;
    };
    signal.with_untracked(|kinds| kinds.iter().any(|kind| kind.is_cell()))
  }

  /// What of `range`, bytes that end at the caret (`backward`) or start at it, is in the caret's own paragraph,
  /// where the range goes out of a cell of a table, into one or over one; else all of it.
  pub(super) fn short_of_cells(&self, range: Range<usize>, backward: bool) -> Range<usize> {
    if !self.has_tables() {
      return range;
    }
    let Some(kinds) = self.current_paragraphs() else {
      return range;
    };
    let paragraphs = spans_ops::paragraph_ranges(&self.shared_value());
    let first = spans_ops::paragraph_of(&paragraphs, range.start);
    let last = spans_ops::paragraph_of(&paragraphs, range.end);
    let crosses_cell = first != last
      && kinds
        .get(first..=last)
        .is_some_and(|kinds| kinds.iter().any(|kind| kind.is_cell()));
    match (crosses_cell, backward) {
      (false, _) => range,
      (true, true) => paragraphs[last].start..range.end,
      (true, false) => range.start..paragraphs[first].end,
    }
  }

  /// Makes the edit that puts `text` in place of the bytes `range` where it touches a table, as the table lets
  /// it be ([`spans_ops::keep_tables`]): the cells stay, what the edit covers of them cleared, and the breaks
  /// between them are neither removed nor typed. `None` where the edit touches no table and is to be made as any
  /// edit; else whether it was made, which it was not where an `on_input` handler refused it. An edit that
  /// leaves the text as it is (Backspace at the start of a cell) moves the caret alone. `stepped` is whether
  /// what calls made the step of the undo and told the handlers already.
  pub(super) fn table_edit(
    &self,
    range: Range<usize>,
    text: &str,
    insert: Option<&InsertedText<'_>>,
    keyboard: &KeyboardEvent,
    stepped: bool,
  ) -> Option<bool> {
    if !self.has_tables() {
      return None;
    }
    let kinds = self.current_paragraphs()?;
    let value = self.shared_value();
    let paragraphs = spans_ops::paragraph_ranges(&value);
    let kept = spans_ops::keep_tables(&kinds, &paragraphs, range.clone(), text)?;
    let caret = range.start + kept.caret;
    if value[range.clone()] == kept.text {
      let mut inner = self.inner.lock();
      inner.caret = caret;
      inner.selection_anchor = None;
      inner.token_affinity = None;
      inner.typing = None;
      drop(inner);
      self.mark_layout_dirty();
      return Some(true);
    }
    if !stepped {
      let told = self.fire_input(keyboard, || {
        let mut value = value.clone();
        value.replace_range(range.clone(), &kept.text);
        value
      });
      if !told {
        return Some(false);
      }
      self.push_undo_snapshot();
    }
    let edit = self.styled_before_edit();
    self
      .value
      .update(|value| value.replace_range(range.clone(), &kept.text));
    let value = self.value();
    {
      let mut inner = self.inner.lock();
      inner.last_value = value.clone();
      inner.token_affinity = None;
      inner.caret = caret;
      inner.selection_anchor = None;
    }
    if let Some(edit) = edit {
      let inserted = kept.text.len();
      let count = spans_ops::paragraph_ranges(&value).len();
      self.write_paragraphs(spans_ops::normalize_kinds(kept.kinds, count));
      self.splice_objects(&edit, &range, inserted, insert.map_or(&[], |insert| insert.objects));
      // What was put in is in the style of what is typed, or brings its own; the breaks put back are plain.
      let typed = match insert {
        Some(_) => SpanStyle::default(),
        None => edit.style.clone(),
      };
      let mut spans = spans_ops::splice(&edit.spans, range.clone(), kept.caret, &typed);
      if let Some(insert) = insert {
        spans.extend(insert.styled.spans.iter().map(|span| {
          StyledSpan::new(
            span.range.start + range.start..span.range.end + range.start,
            span.style.clone(),
          )
        }));
        spans = spans_ops::normalize(&value, spans);
      }
      let spans = spans_ops::splice(&spans, caret..caret, inserted - kept.caret, &SpanStyle::default());
      self.commit_spans(
        spans_ops::normalize(&value, spans),
        StyledEdit::Text {
          replaced: range,
          inserted,
        },
      );
    }
    self.mark_layout_dirty();
    Some(true)
  }

  /// Where the caret is in a table: `None` where the paragraph it is in is no cell.
  pub(crate) fn caret_cell(&self) -> Option<crate::components::TablePlace> {
    let (index, kind, _) = self.caret_paragraph()?;
    let ParagraphKind::Cell { align, .. } = kind.leaf() else {
      return None;
    };
    let kinds = self.current_paragraphs()?;
    let table = spans_ops::table_at(&kinds, index)?;
    let (row, column) = table.place(index);
    Some(crate::components::TablePlace {
      row,
      column,
      rows: table.rows(),
      columns: table.columns,
      align,
    })
  }

  /// Changes the table the caret is in, as one undo step. `false` where the caret is in no cell, where nothing
  /// changes, and where an `on_input` handler refused the edit.
  pub(crate) fn change_table(&self, change: crate::components::TableChange, keyboard: &KeyboardEvent) -> bool {
    self.plan_table(keyboard, |kinds, paragraphs, at| {
      spans_ops::change_table(kinds, paragraphs, at, change)
    })
  }

  /// Moves the caret in the table it is in as a key does ([`spans_ops::TableStep`]). `false` where the caret is
  /// in no cell: the key is then any text's.
  pub(crate) fn step_in_table(&self, step: spans_ops::TableStep, keyboard: &KeyboardEvent) -> bool {
    if self.caret_cell().is_none() {
      return false;
    }
    self.plan_table(keyboard, |kinds, paragraphs, at| {
      spans_ops::step_in_table(kinds, paragraphs, at, step)
    });
    true
  }

  /// Puts a table of `rows` rows, its head among them, and `columns` columns after the paragraph the caret is
  /// in, or in its place where it is empty body text, and the caret in its first cell, as one undo step. `false`
  /// in a cell, and in an input without kinds of paragraphs.
  pub(crate) fn insert_table(&self, rows: usize, columns: usize, keyboard: &KeyboardEvent) -> bool {
    self.plan_table(keyboard, |kinds, paragraphs, at| {
      spans_ops::insert_table(kinds, paragraphs, at, rows, columns)
    })
  }

  /// Makes what `plan` says of the kinds and the paragraphs of the text and the paragraph the caret is in.
  fn plan_table(
    &self,
    keyboard: &KeyboardEvent,
    plan: impl FnOnce(&[ParagraphKind], &[Range<usize>], usize) -> Option<spans_ops::TablePlan>,
  ) -> bool {
    self.sync_external_value();
    let Some(kinds) = self.current_paragraphs() else {
      return false;
    };
    let value = self.shared_value();
    let paragraphs = spans_ops::paragraph_ranges(&value);
    let caret = clamp_to_char_boundary(&value, self.inner.lock().caret);
    let Some(plan) = plan(&kinds, &paragraphs, spans_ops::paragraph_of(&paragraphs, caret)) else {
      return false;
    };
    let place = |paragraphs: &[Range<usize>], caret: Option<spans_ops::TableCaret>| {
      let (caret, anchor) = match caret? {
        spans_ops::TableCaret::Start(at) => (paragraphs.get(at)?.start, None),
        spans_ops::TableCaret::All(at) => {
          let range = paragraphs.get(at)?;
          (range.end, (!range.is_empty()).then_some(range.start))
        }
      };
      let mut inner = self.inner.lock();
      let moved = inner.caret != caret || inner.selection_anchor != anchor;
      inner.caret = caret;
      inner.selection_anchor = anchor;
      inner.token_affinity = None;
      inner.typing = None;
      Some(moved)
    };
    if plan.edits.is_empty() && plan.kinds == **kinds {
      // The caret moves, and nothing else.
      let moved = place(&paragraphs, plan.caret).unwrap_or(false);
      self.mark_layout_dirty();
      return moved;
    }
    let after = |value: &mut String| {
      for (range, text) in plan.edits.iter().rev() {
        value.replace_range(range.clone(), text);
      }
    };
    if !plan.edits.is_empty()
      && !self.fire_input(keyboard, || {
        let mut value = value.clone();
        after(&mut value);
        value
      })
    {
      return false;
    }
    // The plan is for the text it was made of: an `on_input` that wrote another has made the edit its own.
    if !plan.edits.is_empty() && self.value() != value {
      return false;
    }
    self.push_undo_snapshot();
    let mut spans = self.current_spans().map(|spans| spans.to_vec());
    let mut objects = self.current_objects().map(|objects| objects.to_vec());
    let mut is_planned = true;
    self.value.update(|now| {
      is_planned = *now == value;
      if is_planned {
        after(now);
      }
    });
    if !is_planned {
      return false;
    }
    for (range, text) in plan.edits.iter().rev() {
      spans = spans.map(|spans| spans_ops::splice(&spans, range.clone(), text.len(), &SpanStyle::default()));
      objects = objects.map(|objects| spans_ops::splice_objects(&objects, range.clone(), text.len()));
    }
    let value = self.value();
    {
      let mut inner = self.inner.lock();
      inner.last_value = value.clone();
    }
    let paragraphs = spans_ops::paragraph_ranges(&value);
    let touched = 0..paragraphs.len();
    self.write_paragraphs(spans_ops::normalize_kinds(plan.kinds, paragraphs.len()));
    if let Some(objects) = objects {
      self.write_objects(spans_ops::normalize_objects(&value, objects));
    }
    place(&paragraphs, plan.caret);
    if let Some(spans) = spans {
      let edit = if plan.edits.is_empty() {
        StyledEdit::Paragraphs { range: touched }
      } else {
        StyledEdit::Replaced
      };
      self.commit_spans(spans_ops::normalize(&value, spans), edit);
    }
    self.mark_layout_dirty();
    true
  }

  /// Reports the link under a point of the content box to the input's link
  /// handlers. `false` when no handler or no link is there.
  pub(crate) fn click_link_at_point(&self, x: f32, y: f32) -> bool {
    let handlers = self.inner.lock().styled.on_link_click.clone();
    if handlers.is_empty() {
      return false;
    }
    let Some(click) = self.link_at_point(x, y) else {
      return false;
    };
    for handler in handlers {
      handler(&click);
    }
    true
  }

  /// The link drawn under a point of the content box.
  fn link_at_point(&self, x: f32, y: f32) -> Option<LinkClick> {
    let spans = self.current_spans()?;
    let layout = self.token_layout()?;
    let (scroll_x, scroll_y) = {
      let inner = self.inner.lock();
      (inner.scroll_x, inner.scroll_y())
    };
    let cluster = layout.cluster_at(x + scroll_x, y + scroll_y)?;
    let range = link_range(&spans, cluster.start)?;
    let target = spans_ops::style_at(&spans, cluster.start).link?;
    Some(LinkClick { target, range })
  }

  fn restyle_selection(&self, change: impl Fn(&mut SpanStyle)) -> bool {
    let Some(spans) = self.current_spans() else {
      return false;
    };
    let value = self.shared_value();
    let (start, end) = self.selection_or_caret(&value);
    if start == end {
      let mut style = self.typing_style_for(&value, &spans);
      change(&mut style);
      let mut inner = self.inner.lock();
      inner.styled.pending = Some((inner.caret, style));
      return true;
    }
    self.restyle_range(&spans, start..end, change)
  }

  fn restyle_range(&self, spans: &[StyledSpan], range: Range<usize>, change: impl Fn(&mut SpanStyle)) -> bool {
    let restyled = spans_ops::restyle(spans, self.shared_value().len(), range.clone(), change);
    if restyled.as_slice() == spans {
      return false;
    }
    self.push_undo_snapshot();
    self.commit_spans(restyled, StyledEdit::Style { range });
    self.mark_layout_dirty();
    true
  }

  /// The style typed text takes over the selection or at the caret.
  fn typing_style_for(&self, value: &str, spans: &[StyledSpan]) -> SpanStyle {
    let (start, end) = self.selection_or_caret(value);
    let inner = self.inner.lock();
    if let Some((caret, style)) = &inner.styled.pending
      && start == end
      && *caret == start
    {
      return style.clone();
    }
    drop(inner);
    spans_ops::insertion_style(value, spans, start, end)
  }

  fn selection_or_caret(&self, value: &str) -> (usize, usize) {
    let inner = self.inner.lock();
    selection_range_indices(value, inner.selection_anchor, inner.caret).unwrap_or_else(|| {
      let caret = clamp_to_char_boundary(value, inner.caret);
      (caret, caret)
    })
  }
}

/// The whole link around `offset`: the spans next to each other that carry
/// the link of the span at `offset` (or ending there).
fn link_range(spans: &[StyledSpan], offset: usize) -> Option<Range<usize>> {
  let index = spans
    .iter()
    .position(|span| span.range.start <= offset && offset < span.range.end && span.style.link.is_some())
    .or_else(|| {
      spans
        .iter()
        .position(|span| span.range.end == offset && span.style.link.is_some())
    })?;
  let target = spans[index].style.link.clone();
  let mut first = index;
  while first > 0 && spans[first - 1].range.end == spans[first].range.start && spans[first - 1].style.link == target {
    first -= 1;
  }
  let mut last = index;
  while last + 1 < spans.len()
    && spans[last + 1].range.start == spans[last].range.end
    && spans[last + 1].style.link == target
  {
    last += 1;
  }
  Some(spans[first].range.start..spans[last].range.end)
}
