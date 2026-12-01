//! A rich text editor that takes no change, where it stands in for a `Markdown` document that is read: fills behind
//! ranges of its text, links that a plain press follows and that look as their targets say, and a block of code
//! drawn as a `CodeBlock` draws it.

use std::sync::{Arc, Mutex};

use lurq::{
  app::{
    events::MouseButton,
    theme::{MarkdownInlineStyle, MarkdownLinkState, PaletteColor, ThemePalette},
  },
  components::{Column, MarkdownLinkPresentation, RichText, TextHighlight},
  core::Signal,
  layout::quad::{Quad, QuadContent},
  node::{CursorIcon, TextColor, color::Color},
  ui::{RichTextController, RichTextEditor},
};

use super::stage::Stage;

const CONTENT: &str = "editor-content";

/// An editor of a document, as `adjust` leaves it, and what it told the app.
struct Reader {
  stage: Stage,
  value: Signal<RichText>,
  editor: RichTextController,
  heard: Arc<Mutex<Vec<String>>>,
}

impl Reader {
  fn new(markdown: &str, adjust: impl Fn(RichTextEditor) -> RichTextEditor + Send + Sync + 'static) -> Self {
    Self::telling(markdown, move |editor, _| adjust(editor))
  }

  /// An editor whose `adjust` is given what the app heard, to push to.
  fn telling(
    markdown: &str,
    adjust: impl Fn(RichTextEditor, Arc<Mutex<Vec<String>>>) -> RichTextEditor + Send + Sync + 'static,
  ) -> Self {
    let value = Signal::new(RichText::from_markdown(markdown));
    let editor = RichTextController::new();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (held, handle, told) = (value.clone(), editor.clone(), heard.clone());
    let mut stage = Stage::first_frame_in(lurq::app::App::new(), 640.0, 480.0, move |ctx| {
      let editor = RichTextEditor::new(held.clone())
        .id("editor")
        .controller(&handle)
        .toolbar(false)
        .footer(false);
      let told = told.clone();
      Column::new()
        .size(640.0, 480.0)
        .on_click({
          let told = told.clone();
          move |_| told.lock().unwrap().push("around".to_owned())
        })
        .child(adjust(editor, told).mount(ctx))
        .into()
    });
    stage.pass();
    Self {
      stage,
      value,
      editor,
      heard,
    }
  }

  fn heard(&self) -> Vec<String> {
    self.heard.lock().unwrap().clone()
  }

  /// Where the caret before the byte `at` of the text stands, from the start of the text's box, and how high it is.
  fn point(&mut self, at: usize) -> (f32, f32, f32) {
    let caret = self.editor.input().caret_point(at).unwrap();
    (caret.x, caret.y, caret.height)
  }

  /// Where the text's box starts in the window: the point [`Self::point`] counts from, found by a fill known to
  /// stand at a caret.
  fn window(&mut self, at: usize, fill: &Quad) -> (f32, f32) {
    let (x, ..) = self.point(at);
    let (left, top, ..) = self.stage.bounds(CONTENT);
    assert!(fill.x - x >= left, "the text starts inside its box");
    (fill.x - x, top)
  }

  /// The middle of the first rectangle filled with `color`: where a highlight over a link puts the link.
  fn middle_of(&self, color: Color) -> (f32, f32) {
    let fills = self.filled(color);
    let fill = fills.first().expect("a fill of the color");
    (fill.x + fill.width / 2.0, fill.y + fill.height / 2.0)
  }

  /// A press and its release at a point, with a button and with Shift or the platform's key held.
  fn press(&mut self, (x, y): (f32, f32), button: MouseButton, shift: bool, command: bool) {
    let (ctrl, meta) = if cfg!(target_vendor = "apple") {
      (false, command)
    } else {
      (command, false)
    };
    self.stage.tree.mouse_move(x, y);
    self
      .stage
      .tree
      .mouse_down_with_meta(x, y, button, shift, ctrl, false, meta);
    self
      .stage
      .tree
      .mouse_up_with_meta(x, y, button, shift, ctrl, false, meta);
    self.stage.pass();
  }

  fn click(&mut self, at: (f32, f32)) {
    self.press(at, MouseButton::Left, false, false);
  }

  /// The caret and the anchor of the selection.
  fn selection(&self) -> (usize, Option<usize>) {
    let selection = self.editor.input().selection().unwrap();
    (selection.caret, selection.anchor)
  }

  /// The color the glyph of the byte `at` of the text is drawn in.
  fn ink(&self, at: usize) -> Color {
    self
      .stage
      .quads()
      .into_iter()
      .find_map(|quad| match &quad.content {
        QuadContent::DecoratedInput { layout } => layout.ink_at(at),
        _ => None,
      })
      .expect("a glyph is drawn for the byte")
  }

  /// What has the focus: its tag and its text.
  fn focused(&self) -> Option<(String, String)> {
    self.stage.tree.focused_element().map(|element| {
      (
        element.tag_name().to_owned(),
        element.text_content().unwrap_or_default().to_owned(),
      )
    })
  }

  /// The rectangles filled with `color`, in the order they are painted.
  fn filled(&self, color: Color) -> Vec<Quad> {
    self
      .stage
      .quads()
      .into_iter()
      .filter(|quad| matches!(&quad.content, QuadContent::Rect { color: fill, .. } if *fill == color))
      .collect()
  }
}

const MARK: Color = Color::new(255, 200, 0, 255);

#[test]
fn a_highlight_is_a_fill_behind_its_words_that_does_not_move_them() {
  let source = "The plan ships in March.\n\nA second paragraph.";
  let mut plain = Reader::new(source, |editor| editor.read_only(true));
  let text = plain.value.get().text;
  let at = text.find("in March").unwrap();
  let range = at..at + "in March".len();
  let (start, end) = (plain.point(range.start), plain.point(range.end));

  let marked = range.clone();
  let mut reader = Reader::new(source, move |editor| {
    editor
      .read_only(true)
      .highlights([TextHighlight::new(marked.clone(), MARK).radius(3.0)])
  });
  assert_eq!(reader.point(range.start), start, "the words stand where they stood");
  assert_eq!(reader.point(range.end), end);
  let fills = reader.filled(MARK);
  assert_eq!(fills.len(), 1, "one fill for a range on one row");
  let fill = &fills[0];
  assert!(
    (fill.width - (end.0 - start.0)).abs() < 1.0,
    "{} wide over words {} wide",
    fill.width,
    end.0 - start.0
  );
  let (left, top) = reader.window(range.start, fill);
  let (.., width, height) = reader.stage.bounds(CONTENT);
  assert!(
    left < 40.0 + reader.stage.bounds(CONTENT).0,
    "by the box's start padding"
  );
  assert!(fill.x + fill.width <= left + width && fill.y >= top && fill.y + fill.height <= top + height);
  assert!(
    (fill.height - start.2).abs() < 1.5,
    "as high as its row: {} by a caret of {}",
    fill.height,
    start.2
  );
  assert!(fill.border_radius.is_some());
  // Under the glyphs: painted before the text.
  let quads = reader.stage.quads();
  let fill_at = quads
    .iter()
    .position(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == MARK))
    .unwrap();
  let text_at = quads
    .iter()
    .position(|quad| matches!(&quad.content, QuadContent::DecoratedInput { .. }))
    .unwrap();
  assert!(fill_at < text_at, "the fill is under the glyphs");
}

#[test]
fn a_highlight_over_two_paragraphs_fills_a_row_of_each_and_is_under_the_selection() {
  let source = "First paragraph.\n\nSecond paragraph.";
  let mut reader = Reader::new(source, |editor| {
    editor.highlights([TextHighlight::new(6..24, MARK).padding(2.0, 0.0)])
  });
  let fills = reader.filled(MARK);
  assert_eq!(fills.len(), 2, "a fill for each row the range covers");
  assert!(fills[0].y < fills[1].y);
  let words = reader.point(16).0 - reader.point(6).0;
  assert!(
    (fills[0].width - (words + 4.0)).abs() < 1.0,
    "the padding reaches past the words: {} over {words}",
    fills[0].width
  );
  // A selection over the same words is painted over the fill.
  reader.stage.tree.get_element_by_id_mut(CONTENT).unwrap().focus();
  reader.stage.pass();
  assert!(reader.editor.select(0, 10));
  reader.stage.pass();
  let selection = lurq::app::theme::ThemePalette::light().get(lurq::app::theme::PaletteColor::Selection);
  let quads = reader.stage.quads();
  let fill_at = quads
    .iter()
    .position(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == MARK))
    .unwrap();
  let selection_at = quads
    .iter()
    .position(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == selection))
    .expect("the selection is painted");
  assert!(fill_at < selection_at, "the fill is under the selection");
}

#[test]
fn a_text_input_takes_highlights_by_itself() {
  use lurq::components::TextInput;
  let mut stage = Stage::first_frame(400.0, 200.0, |_| {
    TextInput::new(Signal::new("one two three".to_owned()))
      .id("plain")
      .width(300.0)
      .highlights(vec![TextHighlight::new(4..7, MARK), TextHighlight::new(100..200, MARK)])
      .into()
  });
  stage.pass();
  let fills: Vec<Quad> = stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == MARK))
    .collect();
  assert_eq!(fills.len(), 1, "a range past the text's end draws nothing");
  let (x, _, width, _) = stage.bounds("plain");
  assert!(fills[0].x > x && fills[0].x + fills[0].width < x + width);
}

/// A document with a link, and where the link's words are in its text.
const LINKED: &str = "See [the roadmap](/roadmap) for what comes next.";

fn link_range(reader: &Reader, words: &str) -> std::ops::Range<usize> {
  let text = reader.value.get().text;
  let at = text.find(words).unwrap();
  at..at + words.len()
}

/// An editor of [`LINKED`] that tells what it follows, with a fill over the link to find it by.
fn linked(adjust: impl Fn(RichTextEditor) -> RichTextEditor + Send + Sync + 'static) -> Reader {
  Reader::telling(LINKED, move |editor, told| {
    adjust(
      editor
        .highlights([TextHighlight::new(4..15, MARK)])
        .on_link_click(move |target| told.lock().unwrap().push(format!("follow {target}"))),
    )
  })
}

#[test]
fn a_plain_press_follows_a_link_of_an_editor_that_takes_no_change() {
  let mut reader = linked(|editor| editor.read_only(true));
  assert_eq!(link_range(&reader, "the roadmap"), 4..15);
  let link = reader.middle_of(MARK);
  // A press beside the link puts the caret, and is heard around the editor.
  reader.click((link.0 + 160.0, link.1));
  assert_eq!(reader.heard(), ["around"]);
  let before = reader.selection();
  assert!(before.0 > 15, "the caret is past the link: {before:?}");
  // A press on the link follows it: the caret stays, and what is around is not told.
  reader.click(link);
  assert_eq!(reader.heard(), ["around", "follow /roadmap"]);
  assert_eq!(reader.selection(), before, "the caret and the selection stay");
  // The pointer over a link is the hand, and the text's elsewhere.
  reader.stage.tree.mouse_move(link.0, link.1);
  assert_eq!(reader.stage.tree.cursor(), CursorIcon::Pointer);
  reader.stage.tree.mouse_move(link.0 + 160.0, link.1);
  assert_ne!(reader.stage.tree.cursor(), CursorIcon::Pointer);
}

#[test]
fn an_editor_that_takes_changes_keeps_the_plain_press_for_the_caret() {
  let mut reader = linked(|editor| editor);
  let link = reader.middle_of(MARK);
  reader.click(link);
  assert_eq!(reader.heard(), ["around"], "a plain press follows nothing");
  let (caret, _) = reader.selection();
  assert!((4..=15).contains(&caret), "the caret is in the link: {caret}");
  // With the platform's key the link is followed, as before.
  reader.press(link, MouseButton::Left, false, true);
  assert!(
    reader.heard().contains(&"follow /roadmap".to_owned()),
    "{:?}",
    reader.heard()
  );
}

#[test]
fn a_middle_press_or_a_press_with_a_key_asks_for_the_link_beside() {
  let mut reader = Reader::telling(LINKED, |editor, told| {
    let aside = told.clone();
    editor
      .read_only(true)
      .highlights([TextHighlight::new(4..15, MARK)])
      .on_link_click(move |target| told.lock().unwrap().push(format!("follow {target}")))
      .on_link_open_aside(move |link, press| {
        aside.lock().unwrap().push(format!(
          "aside {} {:?} shift={} words={} index={}",
          link.destination(),
          press.button,
          press.shift,
          link.text(),
          link.index()
        ))
      })
  });
  let link = reader.middle_of(MARK);
  reader.press(link, MouseButton::Middle, false, false);
  reader.press(link, MouseButton::Left, false, true);
  reader.press(link, MouseButton::Left, true, false);
  assert_eq!(
    reader.heard(),
    [
      "aside /roadmap Middle shift=false words=the roadmap index=0",
      "aside /roadmap Left shift=false words=the roadmap index=0",
      "aside /roadmap Left shift=true words=the roadmap index=0",
    ],
    "none of them follows the link, and none is heard around"
  );
  // Without the handler a middle press does nothing, and a press with a key follows.
  let mut reader = linked(|editor| editor.read_only(true));
  let link = reader.middle_of(MARK);
  reader.press(link, MouseButton::Middle, false, false);
  assert!(reader.heard().is_empty(), "{:?}", reader.heard());
  reader.press(link, MouseButton::Left, false, true);
  assert_eq!(reader.heard(), ["follow /roadmap"]);
}

#[test]
fn a_link_is_a_stop_of_tab_that_enter_follows() {
  let mut reader = Reader::telling(
    "[first](/one) and [second](/two) and [third](/three).",
    |editor, told| {
      editor
        .read_only(true)
        .on_link_click(move |target| told.lock().unwrap().push(format!("follow {target}")))
        .link_presentation(|link| match link.destination() {
          "/two" => MarkdownLinkPresentation::link().pointer_only(),
          _ => MarkdownLinkPresentation::link(),
        })
    },
  );
  reader.stage.tree.get_element_by_id_mut(CONTENT).unwrap().focus();
  reader.stage.pass();
  reader.stage.key("Tab");
  assert_eq!(reader.focused(), Some(("Link".to_owned(), "first".to_owned())));
  reader.stage.key("Enter");
  assert_eq!(reader.heard(), ["follow /one"]);
  // A link of the pointer alone is no stop.
  reader.stage.key("Tab");
  assert_eq!(reader.focused(), Some(("Link".to_owned(), "third".to_owned())));
  reader.stage.key("Enter");
  assert_eq!(reader.heard(), ["follow /one", "follow /three"]);
}

const MUTED: Color = Color::new(120, 121, 122, 255);
const HOVERED: Color = Color::new(10, 120, 200, 255);
const BEHIND: Color = Color::new(200, 230, 255, 255);

/// How the links of the tests look: one that goes nowhere muted, with a tooltip, the pointer's alone; one shown as
/// text; the others in the theme's look, in a color and over a fill of their own under the pointer.
fn presented(link: &lurq::components::MarkdownLink) -> MarkdownLinkPresentation {
  match link.destination() {
    "/deleted-page" => {
      let mut muted = MarkdownInlineStyle::new();
      muted.text.color = Some(TextColor::Color(MUTED));
      MarkdownLinkPresentation::link()
        .style(muted)
        .tooltip("This page was deleted")
        .cursor(CursorIcon::Default)
        .pointer_only()
    }
    "/plain" => MarkdownLinkPresentation::text(),
    _ => MarkdownLinkPresentation::link().hovered(MarkdownLinkState {
      color: Some(TextColor::Color(HOVERED)),
      background: Some(TextColor::Color(BEHIND)),
      ..MarkdownLinkState::default()
    }),
  }
}

const PRESENTED: &str = "[here](/roadmap) and [gone](/deleted-page) and [words](/plain).";

#[test]
fn a_link_looks_as_its_target_says() {
  let palette = ThemePalette::light();
  let (primary, foreground) = (
    palette.get(PaletteColor::Primary),
    palette.get(PaletteColor::Foreground),
  );
  for read_only in [true, false] {
    let reader = Reader::new(PRESENTED, move |editor| {
      editor.read_only(read_only).link_presentation(presented)
    });
    let text = reader.value.get().text;
    let at = |words: &str| text.find(words).unwrap();
    assert_eq!(reader.ink(at("here")), primary, "a link in the theme's look");
    assert_eq!(
      reader.ink(at("gone")),
      MUTED,
      "the look its target has, read only: {read_only}"
    );
    assert_eq!(
      reader.ink(at("words")),
      foreground,
      "a link shown as text is the text around it"
    );
    assert_eq!(reader.ink(at("and")), foreground);
  }
}

#[test]
fn a_link_under_the_pointer_takes_its_hovered_look_and_shows_its_tooltip() {
  let mut reader = Reader::telling(PRESENTED, |editor, told| {
    editor
      .read_only(true)
      .link_presentation(presented)
      .highlights([TextHighlight::new(0..4, MARK), TextHighlight::new(9..13, MARK)])
      .on_link_click(move |target| told.lock().unwrap().push(format!("follow {target}")))
  });
  let text = reader.value.get().text;
  assert_eq!((&text[0..4], &text[9..13]), ("here", "gone"));
  let fills = reader.filled(MARK);
  let middle = |fill: &Quad| (fill.x + fill.width / 2.0, fill.y + fill.height / 2.0);
  let (here, gone) = (middle(&fills[0]), middle(&fills[1]));
  assert!(reader.filled(BEHIND).is_empty());
  reader.stage.tree.mouse_move(here.0, here.1);
  reader.stage.pass();
  assert_eq!(
    reader.ink(0),
    HOVERED,
    "the words in the color of the link under the pointer"
  );
  assert_eq!(reader.filled(BEHIND).len(), 1, "a fill behind its words");
  assert!(!reader.stage.paints("This page was deleted"));
  // The link that goes nowhere: its own cursor, its tooltip, and still pressed by the pointer.
  reader.stage.tree.mouse_move(gone.0, gone.1);
  reader.stage.pass();
  // The pointer has rested on it for the theme's delay.
  reader
    .stage
    .tree
    .tick_timers_at(std::time::Instant::now() + std::time::Duration::from_secs(2));
  reader.stage.pass();
  assert_eq!(
    reader.ink(0),
    ThemePalette::light().get(PaletteColor::Primary),
    "left, it is as it was"
  );
  assert!(reader.filled(BEHIND).is_empty());
  assert_eq!(reader.stage.tree.cursor(), CursorIcon::Default);
  assert!(reader.stage.paints("This page was deleted"), "its tooltip says why");
  reader.click(gone);
  assert_eq!(reader.heard(), ["follow /deleted-page"]);
  // A link shown as text is nothing to press: the press is the text's, and is heard around.
  let words = reader.point(text.find("words").unwrap() + 2).0;
  let start = here.0 - (reader.point(0).0 + reader.point(4).0) / 2.0;
  reader.click((start + words, here.1));
  assert_eq!(reader.heard(), ["follow /deleted-page", "around"]);
}
