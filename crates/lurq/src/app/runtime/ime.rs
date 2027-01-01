//! Input method (IME) composition for the focused `TextInput`.
//!
//! A shell forwards the platform's input method events through
//! [`Tree::ime`]; the winit shell does so on Windows and macOS alike. A
//! composition is shown in the focused input (see
//! `node_kind::text_input_composition`) until the input method commits it,
//! which inserts the text like typing.
//!
//! The keys of a composition belong to the input method. Windows reports each
//! key it takes as a press of `Process`, the Enter that confirms a composition
//! included, before the commit; macOS reports none of them, only the release
//! of the key that confirmed. A press of `Process` is withheld from handlers
//! and defaults. Any other press is delivered as usual, marked `composing`
//! while a composition is shown (lurq's own defaults ignore such an `Enter`),
//! so a key the input method passes on (a space after a Korean syllable) is
//! never lost and a composition the platform never ends cannot hold keys back.
//! The releases of withheld presses, of `Process`, of keys while composing and
//! of the key that confirmed a commit reach `on_key_up` handlers marked
//! `composing`.

use super::{Tree, find_node_by_id, find_node_by_path};
use crate::{
  app::events::{ImeCursorArea, ImeEvent, KeyboardEvent, TextComposer},
  core::NodeId,
  node::{
    node::Node,
    node_kind::{ContentKind, NodeKind, TextInputState},
  },
};

/// `KeyboardEvent::key` of a key the input method takes (Windows
/// `VK_PROCESSKEY`, the DOM's `"Process"`).
const PROCESS_KEY: &str = "Process";

/// Withheld presses whose releases are still to come; more than this many
/// means releases were lost (focus left the window with keys held).
const MAX_WITHHELD_KEYS: usize = 16;

/// Which key releases belong to a composition.
#[derive(Default)]
pub(super) struct ImeKeys {
  /// What the last event was for: told that its composition ended where the focus left it.
  composer: Option<TextComposer>,
  /// Codes of withheld key presses.
  withheld: Vec<String>,
  /// Set by a commit until the next key press: the next release is of the
  /// key that confirmed the composition.
  commit_release: bool,
}

/// What a phone's keyboard is told about the text input it types into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyboardTraits {
  /// The input is masked: the keyboard keeps what is typed out of its suggestions and out of recordings of
  /// the screen.
  pub secure: bool,
  pub kind: crate::node::node_kind::KeyboardKind,
  pub return_key: crate::node::node_kind::ReturnKey,
  /// What the input holds, for the platform to offer to fill in; never `Auto`.
  pub content: crate::node::node_kind::ContentKind,
}

/// The focused text input as a platform's text system sees it: what a phone's keyboard reads to suggest
/// corrections, and where it puts the caret. Offsets are bytes of `text`.
#[derive(Clone, Debug, PartialEq)]
pub struct TextInputSnapshot {
  /// The text as displayed, a composition in progress included.
  pub text: String,
  /// What is selected, the start first; empty at the caret.
  pub selection: std::ops::Range<usize>,
  /// The composition in progress, if any.
  pub composition: Option<std::ops::Range<usize>>,
  /// The caret as last painted, in logical pixels from the window's top-left corner.
  pub caret: Option<ImeCursorArea>,
  /// Where the input and its text were last painted; `None` before its first frame.
  pub geometry: Option<TextInputGeometry>,
  /// Whether it has an edit to take back, and one taken back to make again: what a platform's undo asks before it
  /// offers one.
  pub can_undo: bool,
  pub can_redo: bool,
}

/// Where a text input's characters are on the screen, in logical pixels from the window's top-left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct TextInputGeometry {
  /// The input's box: x, y, width, height.
  pub bounds: (f32, f32, f32, f32),
  /// Every place a caret can be: its byte in the text and the top-left corner of a caret there. A long text
  /// gives its first few thousand.
  pub carets: Vec<(usize, f32, f32)>,
  /// How high a caret is at each of `carets`: as the text of its row, which in a document is higher in a heading.
  pub heights: Vec<f32>,
  /// How high the text is in the row the caret is in.
  pub line_height: f32,
}

/// A place a caret can be: its byte in the text, its top-left corner, and how high it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CaretAt {
  pub(crate) index: usize,
  pub(crate) x: f32,
  pub(crate) y: f32,
  pub(crate) height: f32,
}

impl CaretAt {
  /// How far a point is above the caret or under it; nothing beside it.
  fn away(&self, y: f32) -> f32 {
    (self.y - y).max(y - self.y - self.height).max(0.0)
  }

  /// Whether both are in one row, or in rows side by side as those of a table's cells are, whose types may differ.
  fn beside(&self, other: &Self) -> bool {
    let shared = (self.y + self.height).min(other.y + other.height) - self.y.max(other.y);
    shared > self.height.min(other.height) * 0.5
  }
}

impl TextInputGeometry {
  pub(crate) fn places(&self) -> impl DoubleEndedIterator<Item = CaretAt> {
    self.carets.iter().enumerate().map(|(at, &(index, x, y))| CaretAt {
      index,
      x,
      y,
      height: self.heights.get(at).copied().unwrap_or(self.line_height),
    })
  }

  /// The place nearest to a point: in the row the point is level with, or the nearest to it, the nearest across.
  pub(crate) fn nearest(&self, x: f32, y: f32) -> Option<CaretAt> {
    let middle = |place: &CaretAt| (place.y + place.height / 2.0 - y).abs();
    let level = self
      .places()
      .min_by(|a, b| (a.away(y).total_cmp(&b.away(y))).then_with(|| middle(a).total_cmp(&middle(b))))?;
    self.nearest_in_row(&level, x)
  }

  /// The place nearest to `x` in the row of `row`, and in the rows beside it.
  fn nearest_in_row(&self, row: &CaretAt, x: f32) -> Option<CaretAt> {
    self
      .places()
      .filter(|place| place.beside(row))
      .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
  }
}

/// What a platform that draws the caret and the selection itself asks.
#[cfg(any(target_os = "ios", test))]
impl TextInputGeometry {
  /// Where a caret at the byte is: there, or at the last place before it.
  pub(crate) fn place(&self, byte: usize) -> CaretAt {
    self
      .places()
      .rev()
      .find(|place| place.index <= byte)
      .or_else(|| self.places().next())
      .unwrap_or(CaretAt {
        index: 0,
        x: self.bounds.0,
        y: self.bounds.1,
        height: self.line_height,
      })
  }

  /// The place so many rows under the one of the byte, or over it, as near across as there is. The first and the
  /// last row are the end of the way.
  pub(crate) fn rows_away(&self, byte: usize, rows: isize) -> Option<CaretAt> {
    let from = self.place(byte);
    let mut at = from;
    for _ in 0..rows.unsigned_abs() {
      let next = if rows > 0 {
        self
          .places()
          .filter(|place| place.y > at.y && !place.beside(&at))
          .min_by(|a, b| a.y.total_cmp(&b.y))
      } else {
        self
          .places()
          .filter(|place| place.y < at.y && !place.beside(&at))
          .max_by(|a, b| a.y.total_cmp(&b.y))
      };
      match next {
        Some(next) => at = next,
        None => break,
      }
    }
    self.nearest_in_row(&at, from.x)
  }

  /// What a range of bytes covers, for each row it is in: its left, its top, its width and its height.
  pub(crate) fn rows(&self, range: std::ops::Range<usize>) -> Vec<(f32, f32, f32, f32)> {
    let mut rows: Vec<(f32, f32, f32, f32)> = Vec::new();
    for place in self
      .places()
      .filter(|place| (range.start..=range.end).contains(&place.index))
    {
      match rows.iter_mut().find(|(_, top, ..)| (*top - place.y).abs() < 0.5) {
        Some((left, _, width, height)) => {
          let right = (*left + *width).max(place.x);
          *left = left.min(place.x);
          *width = right - *left;
          *height = height.max(place.height);
        }
        None => rows.push((place.x, place.y, 0.0, place.height)),
      }
    }
    rows
  }
}

/// How many caret places a snapshot carries.
const SNAPSHOT_CARETS: usize = 4096;

/// A text input the platform may fill in together with the focused one: see [`Tree::autofill_peers`].
#[derive(Clone, Debug, PartialEq)]
pub struct AutofillPeer {
  pub id: NodeId,
  pub content: ContentKind,
  /// The input hides what is typed into it.
  pub secure: bool,
  pub value: String,
}

/// Whether a press is one the input method took: no handler is told of it, one that takes every key included.
pub(super) fn is_input_methods(key: &str) -> bool {
  key == PROCESS_KEY
}

impl Tree {
  /// The focused text input's text, selection and caret; `None` when no text input has focus.
  pub fn text_input_snapshot(&self) -> Option<TextInputSnapshot> {
    let state = self.focused_text_input_state()?;
    let composition = state.composition_range();
    let text = state.composed_text().unwrap_or_else(|| state.value());
    let selection = match (state.composition_caret(), &composition) {
      (Some(caret), Some(_)) => caret..caret,
      _ => {
        let (caret, anchor) = state.controller_selection();
        let anchor = anchor.unwrap_or(caret);
        anchor.min(caret)..anchor.max(caret)
      }
    };
    let (undos, redos) = state.history_depths();
    Some(TextInputSnapshot {
      can_undo: undos > 0,
      can_redo: redos > 0,
      text,
      selection,
      composition,
      caret: self.layout_engine.ime_cursor_area(),
      geometry: self.layout_engine.text_input_frame().map(|frame| {
        let (carets, heights) = state
          .caret_table(SNAPSHOT_CARETS)
          .into_iter()
          .map(|place| {
            let (top, height) = place.band;
            let (x, y) = (frame.text_origin.0 + place.x, frame.text_origin.1 + place.y + top);
            ((place.index, x, y), height.max(1.0))
          })
          .unzip();
        TextInputGeometry {
          bounds: frame.bounds,
          carets,
          heights,
          line_height: frame.line_height,
        }
      }),
    })
  }

  /// [`Self::text_input_snapshot`] once what the edits so far changed has been built.
  #[cfg(target_os = "ios")]
  pub(crate) fn settled_text_input(&mut self) -> Option<TextInputSnapshot> {
    self.rebuild_if_dirty();
    self.text_input_snapshot()
  }

  /// Which text input has the focus, by the value it binds, and whether it has several lines.
  #[cfg(any(target_os = "android", target_os = "ios"))]
  pub(crate) fn text_input_identity(&self) -> Option<(usize, bool)> {
    let state = self.focused_text_input_state()?;
    Some((state.value_signal_id(), state.is_multiline()))
  }

  /// Replaces a range of the focused text input's value with text, as typing over a selection does: its
  /// `on_input` handlers run and may refuse the change. The caret ends after the text. An autocorrection is
  /// this: the word it corrects, replaced. Does nothing when no text input has focus or the range does not
  /// fall on characters.
  pub fn text_input_replace(&mut self, range: std::ops::Range<usize>, text: &str) {
    self.rebuild_if_dirty();
    let Some(state) = self.focused_text_input_state() else {
      return;
    };
    if !state.controller_select(range.start, range.end) {
      return;
    }
    let event = self.commit_keyboard_event(text);
    if text.is_empty() {
      // Nothing to put in the selection's place: it is deleted.
      if !range.is_empty() {
        state.backspace(&event);
      }
    } else {
      state.insert(text, &event);
    }
    self.needs_redraw = true;
    self.reset_text_input_caret_blink();
    self.apply_reactive_updates_after_event();
  }

  /// Selects a range of the focused text input's value, the caret at its end; an empty range puts the caret.
  pub fn text_input_select(&mut self, range: std::ops::Range<usize>) {
    self.rebuild_if_dirty();
    let Some(state) = self.focused_text_input_state() else {
      return;
    };
    if state.controller_select(range.start, range.end) {
      self.needs_redraw = true;
      self.reset_text_input_caret_blink();
      self.apply_reactive_updates_after_event();
    }
  }

  /// Leaves the focused text input's caret to the platform: a phone draws its own over the window, and handles
  /// to drag at a selection's ends. The input then paints no caret; the selection's highlight stays its own.
  pub fn set_native_text_selection(&mut self, native: bool) {
    self.layout_engine.set_native_text_selection(native);
    self.needs_redraw = true;
  }

  /// Where the platform shows the focused text input's selection: rectangles in the window. The
  /// input paints its highlight there while the platform draws its caret
  /// ([`set_native_text_selection`](Self::set_native_text_selection)), so that it follows a handle as it is
  /// dragged.
  pub fn set_native_selection_rects(&mut self, rects: Vec<(f32, f32, f32, f32)>) {
    self.layout_engine.set_native_selection_rects(rects);
    if let Some(state) = self.focused_text_input_state() {
      state.repaint();
    }
    self.cached_render_list = None;
    self.needs_redraw = true;
  }

  /// What the keyboard should be for the focused text input; `None` when no text input has focus, and there is
  /// nothing to type into.
  pub fn keyboard_traits(&self) -> Option<KeyboardTraits> {
    let state = self.focused_text_input_state()?;
    let (kind, return_key) = state.keyboard();
    // An input that asks for none has nothing for a keyboard on the screen to be.
    if kind == crate::node::node_kind::KeyboardKind::None {
      return None;
    }
    Some(KeyboardTraits {
      secure: state.is_masked(),
      kind,
      return_key,
      content: state.content(),
    })
  }

  /// Text from an on-screen keyboard, which gives it whole: a word of an autocorrection, an emoji with all its
  /// parts. It goes into the focused text input as committed text does; a line break in it is the Return key,
  /// which is Enter.
  pub fn keyboard_insert(&mut self, text: &str) {
    let mut lines = text.split('\n');
    if let Some(first) = lines.next()
      && !first.is_empty()
    {
      self.ime(ImeEvent::Commit(first.to_owned()));
    }
    for line in lines {
      self.key_down_with_meta("Enter".to_owned(), "Enter".to_owned(), false, false, false, false);
      self.key_up_with_meta("Enter".to_owned(), "Enter".to_owned(), false, false, false, false);
      if !line.is_empty() {
        self.ime(ImeEvent::Commit(line.to_owned()));
      }
    }
  }

  /// An editing command a platform's own text input asks for (iOS's undo of three fingers, its bar of editing
  /// commands), run as its key is on what has the focus. Whether something took it.
  pub fn keyboard_edit(&mut self, command: crate::app::events::EditCommand) -> bool {
    let taken = self.dispatch_edit(command, None, false);
    self.apply_reactive_updates_after_event();
    taken
  }

  /// The on-screen keyboard's delete key: Backspace.
  pub fn keyboard_delete_backward(&mut self) {
    self.key_down_with_meta(
      "Backspace".to_owned(),
      "Backspace".to_owned(),
      false,
      false,
      false,
      false,
    );
    self.key_up_with_meta(
      "Backspace".to_owned(),
      "Backspace".to_owned(),
      false,
      false,
      false,
      false,
    );
  }

  /// Applies an input method event to the focused text input: shows or
  /// clears the composition, or inserts the committed text (firing the
  /// input's `on_input` handlers with a `KeyboardEvent` whose `key` is the
  /// text and `composing` is set). Without a focused text input nothing
  /// changes. The winit shell calls this for winit's `Ime` window events; a
  /// custom shell or a test calls it directly.
  pub fn ime(&mut self, event: ImeEvent) {
    self.rebuild_if_dirty();
    if matches!(event, ImeEvent::Commit(_)) {
      self.ime_keys.commit_release = true;
    }
    let composer = self.focused_composer();
    if self.ime_keys.composer != composer
      && let Some(left) = std::mem::replace(&mut self.ime_keys.composer, composer.clone())
    {
      left.end();
    }
    let Some(state) = self.focused_text_input_state() else {
      if let Some(composer) = composer {
        composer.tell(event);
      }
      self.apply_reactive_updates_after_event();
      return;
    };
    state.set_typing_pause(self.typing_undo_pause());
    let changed = match event {
      // A new input method session: a composition left from an earlier one
      // (whose end the platform never reported) is stale.
      ImeEvent::Enabled => state.clear_composition(),
      ImeEvent::Preedit { text, cursor } => state.set_composition(text, cursor),
      ImeEvent::Disabled => state.clear_composition(),
      ImeEvent::Commit(text) => {
        let cleared = state.clear_composition();
        let inserted = !text.is_empty() && state.type_text(&text, &self.commit_keyboard_event(&text));
        cleared || inserted
      }
    };
    if changed {
      self.needs_redraw = true;
      self.reset_text_input_caret_blink();
    }
    self.apply_reactive_updates_after_event();
  }

  /// Whether the focused text input shows an input method composition.
  pub fn is_composing(&self) -> bool {
    match self.focused_text_input_state() {
      Some(state) => state.is_composing(),
      None => self.focused_composer().is_some_and(|composer| composer.is_composing()),
    }
  }

  /// Whether the window should let an input method compose text: a text
  /// input has focus and is not masked (password fields take no
  /// composition, as on both platforms' native fields).
  pub fn ime_allowed(&self) -> bool {
    self.ime_target().is_some()
  }

  /// Brings the focused text input into view in the next pass: a keyboard came up over it. One set never to be
  /// scrolled into view ([`RevealOnFocus::Never`](crate::node::node_kind::RevealOnFocus::Never)) stays.
  pub fn reveal_focused_input(&mut self) {
    use crate::node::node_kind::RevealOnFocus;
    if matches!(self.focused_reveal_on_focus(), None | Some(RevealOnFocus::Never)) {
      return;
    }
    if let Some(focused) = self.focused_node {
      self.request_scroll_into_view(focused);
      self.needs_redraw = true;
    }
  }

  /// The focused text input an input method composes into, if
  /// [`Tree::ime_allowed`], identified by the value signal it binds (which,
  /// unlike its node, survives re-renders). A shell resets the platform's
  /// input method when it changes, so a composition does not carry over to
  /// another input. An element with a composer is identified by the composer.
  pub(crate) fn ime_target(&self) -> Option<usize> {
    let Some(state) = self.focused_text_input_state() else {
      return self.focused_composer().map(|composer| composer.id());
    };
    (!state.is_masked()).then(|| state.value_signal_id())
  }

  /// Where the input method should show its candidate window: the focused
  /// text input's caret as last painted. `None` when [`Tree::ime_allowed`]
  /// is false or the input has not been painted yet.
  pub fn ime_cursor_area(&self) -> Option<ImeCursorArea> {
    if !self.ime_allowed() {
      return None;
    }
    match self.focused_composer() {
      Some(composer) => Some(composer.area()),
      None => self.layout_engine.ime_cursor_area(),
    }
  }

  /// Where the focused text input was last painted (x, y, width, height), in logical pixels from the window's
  /// top-left corner; `None` before its first frame.
  pub(crate) fn focused_text_input_bounds(&self) -> Option<(f32, f32, f32, f32)> {
    self.layout_engine.text_input_frame().map(|frame| frame.bounds)
  }

  /// Whether a key press is the input method's (`Process`) and is withheld,
  /// recording it so its release is recognised.
  pub(super) fn withhold_composition_key_down(&mut self, key: &str, code: &str) -> bool {
    self.ime_keys.commit_release = false;
    if key != PROCESS_KEY {
      return false;
    }
    let withheld = &mut self.ime_keys.withheld;
    if !withheld.iter().any(|existing| existing == code) {
      if withheld.len() == MAX_WITHHELD_KEYS {
        withheld.remove(0);
      }
      withheld.push(code.to_owned());
    }
    true
  }

  /// Whether a key release belongs to a composition.
  pub(super) fn is_composition_key_up(&mut self, key: &str, code: &str) -> bool {
    let withheld = match self.ime_keys.withheld.iter().position(|existing| existing == code) {
      Some(index) => {
        self.ime_keys.withheld.remove(index);
        true
      }
      None => false,
    };
    let commit_release = std::mem::take(&mut self.ime_keys.commit_release);
    withheld || commit_release || key == PROCESS_KEY || self.is_composing()
  }

  /// Whether a text input has the focus.
  pub(crate) fn focused_text_input(&self) -> bool {
    self.focused_text_input_state().is_some()
  }

  /// The other text inputs the platform may fill in together with the focused one, when that one is for a
  /// login: every input in the tree that says it is for a name to log in with or a password. A saved login is
  /// two values, and the platform looks for a field for each. An input for a code that is sent is none of a
  /// login's: the platform took one that lay next to the password's for the name's.
  pub fn autofill_peers(&self) -> Vec<AutofillPeer> {
    let credential = |content: ContentKind| {
      matches!(
        content,
        ContentKind::Username | ContentKind::Email | ContentKind::Password | ContentKind::NewPassword
      )
    };
    let Some(root) = self.root.as_ref() else {
      return Vec::new();
    };
    if !self
      .focused_text_input_state()
      .is_some_and(|state| credential(state.content()) || state.is_masked())
    {
      return Vec::new();
    }
    fn collect(
      node: &Node,
      focused: Option<NodeId>,
      credential: &dyn Fn(ContentKind) -> bool,
      out: &mut Vec<AutofillPeer>,
    ) {
      if let NodeKind::TextInput { state, .. } = node.node_kind()
        && Some(node.node_id()) != focused
        && (credential(state.content()) || state.is_masked())
      {
        out.push(AutofillPeer {
          id: node.node_id(),
          content: state.content(),
          secure: state.is_masked(),
          value: state.value(),
        });
      }
      for child in node.children() {
        collect(child, focused, credential, out);
      }
    }
    let mut peers = Vec::new();
    collect(root, self.focused_node, &credential, &mut peers);
    peers
  }

  /// The platform filled a text input in: its whole value is replaced, as typing over all of it does, and
  /// its `on_input` handlers run.
  pub fn autofill(&mut self, id: NodeId, value: &str) {
    self.rebuild_if_dirty();
    let Some(state) = self
      .root
      .as_ref()
      .and_then(|root| find_node_by_id(root, id))
      .and_then(|node| match node.node_kind() {
        NodeKind::TextInput { state, .. } => Some(state.clone()),
        _ => None,
      })
    else {
      return;
    };
    if state.value() == value {
      return;
    }
    let event = self.commit_keyboard_event(value);
    state.select_all();
    if value.is_empty() {
      state.backspace(&event);
    } else {
      state.insert(value, &event);
    }
    self.needs_redraw = true;
    self.apply_reactive_updates_after_event();
  }

  /// When the focused text input is scrolled into view as it takes the focus: none where what has the focus is no
  /// text input.
  pub(super) fn focused_reveal_on_focus(&self) -> Option<crate::node::node_kind::RevealOnFocus> {
    self.focused_text_input_state().map(|state| state.reveal_on_focus())
  }

  fn focused_text_input_state(&self) -> Option<TextInputState> {
    match self.focused_element_node()?.node_kind() {
      NodeKind::TextInput { state, .. } => Some(state.clone()),
      _ => None,
    }
  }

  /// What the focused element, where it is no text input, has an input method compose into.
  fn focused_composer(&self) -> Option<TextComposer> {
    self.focused_element_node()?.events.composer.clone()
  }

  fn focused_element_node(&self) -> Option<&Node> {
    let root = self.root.as_ref()?;
    self
      .focused_path
      .as_deref()
      .and_then(|path| find_node_by_path(root, path))
      .or_else(|| self.focused_node.and_then(|id| find_node_by_id(root, id)))
  }

  fn commit_keyboard_event(&self, text: &str) -> KeyboardEvent {
    let target = self.focused_node.unwrap_or(NodeId::UNASSIGNED);
    let mut event = KeyboardEvent::new(text, "", false, false, false, false, target);
    event.text_input_focused = true;
    event.composing = true;
    event
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Two rows of body text, 16 high and 28 apart, a heading under them 32 high, and a table's row of two cells, the
  /// second of a smaller type.
  fn geometry() -> TextInputGeometry {
    let places = [
      (0, 10.0, 100.0, 16.0),
      (1, 20.0, 100.0, 16.0),
      (2, 30.0, 100.0, 16.0),
      (3, 10.0, 128.0, 16.0),
      (4, 20.0, 128.0, 16.0),
      (5, 10.0, 156.0, 32.0),
      (6, 40.0, 156.0, 32.0),
      (7, 10.0, 200.0, 16.0),
      (8, 20.0, 200.0, 16.0),
      (9, 110.0, 202.0, 12.0),
      (10, 120.0, 202.0, 12.0),
    ];
    TextInputGeometry {
      bounds: (0.0, 90.0, 300.0, 140.0),
      carets: places.iter().map(|&(index, x, y, _)| (index, x, y)).collect(),
      heights: places.iter().map(|&(.., height)| height).collect(),
      line_height: 16.0,
    }
  }

  #[test]
  fn a_point_is_the_nearest_rows_and_there_the_nearest_across() {
    let geometry = geometry();
    for (x, y, index) in [
      (21.0, 108.0, 1),
      (29.0, 131.0, 4),
      // Between two rows it is the nearer one's, and a heading is as near as its own height says.
      (29.0, 120.0, 2),
      (29.0, 125.0, 4),
      (29.0, 153.0, 6),
      (12.0, 186.0, 5),
      (29.0, 195.0, 8),
      // Above the text and under it.
      (29.0, 0.0, 2),
      (12.0, 900.0, 7),
      // The cells of a table's row are one row, though the type of one is smaller.
      (112.0, 201.0, 9),
      (12.0, 213.5, 7),
      (118.0, 215.0, 10),
    ] {
      assert_eq!(geometry.nearest(x, y).unwrap().index, index, "({x}, {y})");
    }
  }

  #[test]
  fn up_and_down_go_by_rows_of_any_height() {
    let geometry = geometry();
    for (from, rows, to) in [
      (1, 1, 4),
      (1, 2, 5),
      (2, 3, 8),
      (6, -1, 4),
      (10, -1, 6),
      (1, -1, 1),
      (7, 1, 7),
      (4, 0, 4),
    ] {
      assert_eq!(
        geometry.rows_away(from, rows).unwrap().index,
        to,
        "{rows} rows from {from}"
      );
    }
  }

  #[test]
  fn a_range_is_a_rectangle_for_each_of_its_rows_as_high_as_the_row() {
    assert_eq!(
      geometry().rows(1..6),
      vec![
        (20.0, 100.0, 10.0, 16.0),
        (10.0, 128.0, 10.0, 16.0),
        (10.0, 156.0, 30.0, 32.0)
      ]
    );
    assert_eq!(geometry().place(6).height, 32.0);
    assert_eq!(geometry().place(99).index, 10, "past the end it is the last place");
  }
}
