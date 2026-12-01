//! A rich text editor that takes no change, where it stands in for a `Markdown` document that is read: fills behind
//! ranges of its text, links that a plain press follows and that look as their targets say, and a block of code
//! drawn as a `CodeBlock` draws it.

use std::sync::{Arc, Mutex};

use lurq::{
  components::{Column, RichText, TextHighlight},
  core::Signal,
  layout::quad::{Quad, QuadContent},
  node::color::Color,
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
