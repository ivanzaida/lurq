//! The room a kind of paragraph keeps between its items and round its run, the type of a number of its own, the
//! room a mark keeps round its text, and the blocks of a checklist and a divider.
use lurq::{
  app::theme::ThemeTextMarks,
  components::{
    ParagraphKind::{self, Body, Bullet, Checklist, Divider, Ordered, Quote},
    ParagraphMarker, ParagraphStyle, ParagraphStyles, SpanStyle,
  },
  core::Signal,
  node::color::Color,
};

use super::{Editor, span};
use crate::support::RenderSnapshot;

/// A row of the input's type: 14 on a line of 1.4.
const ROW: f32 = 14.0 * 1.4;
const GAP: f32 = 10.0;
const BAR: Color = Color::new(20, 200, 90, 255);
const NUMBER: Color = Color::new(30, 90, 220, 255);
const FILL: Color = Color::new(40, 40, 200, 255);
const EDGE: Color = Color::new(200, 40, 40, 255);
const LINE: Color = Color::new(30, 160, 30, 255);

const DONE: ParagraphKind = Checklist {
  checked: true,
  depth: 0,
};
const TODO: ParagraphKind = Checklist {
  checked: false,
  depth: 0,
};

fn looks() -> ParagraphStyles {
  let check = ParagraphMarker::Check {
    size: 14.0,
    gap: 8.0,
    radius: 3.0,
    edge_width: 1.0,
    edge: EDGE.into(),
    fill: FILL.into(),
    tick: Color::new(255, 255, 255, 255).into(),
    icon: None,
  };
  ParagraphStyles::new()
    .gap(GAP)
    .with(Bullet { depth: 0 }, ParagraphStyle::new().indent(24.0).item_gap(4.0))
    .with(
      Ordered { depth: 0, start: 1 },
      ParagraphStyle::new()
        .indent(40.0)
        .marker(ParagraphMarker::Number {
          gap: 6.0,
          color: NUMBER.into(),
        })
        .marker_font_size(24.0),
    )
    .with(
      Quote,
      ParagraphStyle::new()
        .indent(16.0)
        .padding_y(6.0, 8.0)
        .marker(ParagraphMarker::Bar {
          width: 3.0,
          color: BAR.into(),
        }),
    )
    .with(TODO, ParagraphStyle::new().indent(24.0).marker(check))
    .with(
      Divider,
      ParagraphStyle::new().marker(ParagraphMarker::Rule {
        thickness: 1.0,
        color: LINE.into(),
      }),
    )
}

/// An editor of `text` whose paragraphs are `kinds`, a press on a box checking it, and the signal of the kinds.
fn document(text: &str, kinds: Vec<ParagraphKind>) -> (Editor, Signal<Vec<ParagraphKind>>) {
  let kinds = Signal::new(kinds);
  let bound = kinds.clone();
  let editor = Editor::with(text, vec![], move |input| {
    input.paragraphs(bound.clone(), looks()).checks_on_press(true)
  });
  (editor, kinds)
}

/// The top of the row of the caret at `byte`.
fn top(editor: &Editor, byte: usize) -> f32 {
  editor.controller.caret_point(byte).unwrap().y
}

fn near(a: f32, b: f32) -> bool {
  (a - b).abs() < 0.6
}

/// The boxes of the items, from the top: where each is, and whether it is filled. A box's edge is drawn as a
/// rectangle of its own over its fill.
fn boxes(snapshot: &RenderSnapshot) -> Vec<(f32, f32, bool)> {
  let mut boxes: Vec<_> = snapshot
    .rects
    .iter()
    .filter(|rect| rect.stroke_color == EDGE && rect.stroke.iter().any(|side| *side > 0.0))
    .map(|edge| {
      let filled = snapshot
        .rects
        .iter()
        .any(|rect| rect.color == FILL && near(rect.x, edge.x) && near(rect.y, edge.y));
      (edge.x, edge.y, filled)
    })
    .collect();
  boxes.sort_by(|a, b| a.1.total_cmp(&b.1));
  boxes
}

#[test]
fn styled_items_of_a_list_stand_closer_than_the_blocks_round_them() {
  let (editor, _) = document("a\nb\nc\nd", vec![Body, Bullet { depth: 0 }, Bullet { depth: 0 }, Body]);
  let pitch = |from: usize, to: usize| top(&editor, to) - top(&editor, from);
  assert!(near(pitch(0, 2), ROW + GAP), "{}", pitch(0, 2));
  assert!(near(pitch(2, 4), ROW + 4.0), "between two items: {}", pitch(2, 4));
  assert!(near(pitch(4, 6), ROW + GAP), "{}", pitch(4, 6));
}

#[test]
fn styled_a_run_keeps_room_above_and_under_it_inside_its_bar() {
  let (mut editor, _) = document("a\nq1\nq2\nb", vec![Body, Quote, Quote, Body]);
  let pitch = |editor: &Editor, from: usize, to: usize| top(editor, to) - top(editor, from);
  assert!(near(pitch(&editor, 0, 2), ROW + GAP + 6.0), "{}", pitch(&editor, 0, 2));
  assert!(
    near(pitch(&editor, 2, 5), ROW + GAP),
    "none between two quotes: {}",
    pitch(&editor, 2, 5)
  );
  assert!(near(pitch(&editor, 5, 8), ROW + 8.0 + GAP), "{}", pitch(&editor, 5, 8));
  let snapshot = editor.render();
  let bar = snapshot
    .rects
    .iter()
    .find(|rect| rect.color == BAR)
    .expect("the quote's bar");
  let height = 6.0 + ROW + GAP + ROW + 8.0;
  assert!(near(bar.height, height), "the bar holds its room: {}", bar.height);
}

#[test]
fn styled_a_number_in_a_type_of_its_own_stands_on_the_items_baseline() {
  let (mut editor, _) = document("ab", vec![Ordered { depth: 0, start: 1 }]);
  let snapshot = editor.render();
  let number = snapshot
    .glyphs
    .iter()
    .filter(|glyph| glyph.color == NUMBER.to_linear_f32_array())
    .min_by(|a, b| a.x.total_cmp(&b.x))
    .expect("the number");
  let letter = snapshot
    .glyphs
    .iter()
    .filter(|glyph| glyph.color != NUMBER.to_linear_f32_array())
    .max_by(|a, b| a.x.total_cmp(&b.x))
    .expect("the item's text");
  assert!(
    number.height > letter.height * 1.3,
    "the number is the larger type: {} against {}",
    number.height,
    letter.height
  );
  let (number_foot, letter_foot) = (number.y + number.height, letter.y + letter.height);
  assert!(
    (number_foot - letter_foot).abs() < 1.5,
    "on one baseline: {number_foot} against {letter_foot}"
  );
}

#[test]
fn styled_a_press_on_the_box_of_an_item_checks_it_as_one_undo_step() {
  let (mut editor, kinds) = document("todo\ndone", vec![TODO, DONE]);
  let snapshot = editor.render();
  let drawn = boxes(&snapshot);
  assert_eq!(drawn.len(), 2, "a box before each item");
  assert!(!drawn[0].2, "an item not checked is not filled");
  assert!(drawn[1].2, "a checked one is");
  let (x, y) = (drawn[0].0 + 7.0, drawn[0].1 + 7.0);
  editor.select(7, 7);
  crate::support::pointer_click(&mut editor.tree, x, y, lurq::app::events::MouseButton::Left);
  assert_eq!(kinds.get(), vec![DONE, DONE]);
  assert_eq!(
    editor.controller.selection().unwrap().caret,
    7,
    "the caret stays where it was"
  );
  assert!(boxes(&editor.render())[0].2, "it is filled now");
  assert!(editor.controller.undo().unwrap());
  assert_eq!(kinds.get(), vec![TODO, DONE]);
  // From the controller: every item the selection touches is checked, then unchecked where all are.
  editor.select(0, 9);
  assert!(editor.controller.toggle_checks().unwrap());
  assert_eq!(kinds.get(), vec![DONE, DONE]);
  assert!(editor.controller.toggle_checks().unwrap());
  assert_eq!(kinds.get(), vec![TODO, TODO]);
}

#[test]
fn styled_a_box_is_not_checked_by_a_press_unless_the_input_says_so() {
  let kinds = Signal::new(vec![TODO]);
  let bound = kinds.clone();
  let mut editor = Editor::with("todo", vec![], move |input| input.paragraphs(bound.clone(), looks()));
  let snapshot = editor.render();
  let (x, y, _) = boxes(&snapshot)[0];
  crate::support::pointer_click(&mut editor.tree, x + 7.0, y + 7.0, lurq::app::events::MouseButton::Left);
  assert_eq!(kinds.get(), vec![TODO]);
}

#[test]
fn styled_what_an_edit_splits_off_a_checked_item_is_not_checked() {
  let (mut editor, kinds) = document("done", vec![DONE]);
  editor.select(4, 4);
  editor.key("Enter");
  assert_eq!(kinds.get(), vec![DONE, TODO]);
}

#[test]
fn styled_a_divider_is_a_line_across_the_input_and_text_typed_in_it_makes_it_body_text() {
  let (mut editor, kinds) = document("a\n\nb", vec![Body, Divider, Body]);
  let snapshot = editor.render();
  let line = snapshot
    .rects
    .iter()
    .find(|rect| rect.color == LINE)
    .expect("the divider's line");
  assert!(line.width > 300.0, "across the input: {}", line.width);
  assert!(near(line.height, 1.0));
  editor.select(2, 2);
  editor.type_text("x");
  assert_eq!(kinds.get(), vec![Body, Body, Body]);
  assert_eq!(editor.value.get(), "a\nx\nb");
}

#[test]
fn styled_a_divider_is_put_in_after_the_caret_paragraph_as_one_undo_step() {
  let (mut editor, kinds) = document("one", vec![Body]);
  editor.select(3, 3);
  assert!(editor.controller.insert_divider().unwrap());
  assert_eq!(editor.value.get(), "one\n\n");
  assert_eq!(kinds.get(), vec![Body, Divider, Body]);
  assert_eq!(
    editor.controller.selection().unwrap().caret,
    5,
    "in the paragraph after it"
  );
  assert!(editor.controller.undo().unwrap());
  assert_eq!((editor.value.get().as_str(), kinds.get()), ("one", vec![Body]));
  // An empty paragraph is made the divider.
  let (mut editor, kinds) = document("", vec![Body]);
  assert!(editor.controller.insert_divider().unwrap());
  assert_eq!(editor.value.get(), "\n");
  assert_eq!(kinds.get(), vec![Divider, Body]);
}

#[test]
fn styled_a_marks_padding_moves_the_text_beside_it() {
  let code = vec![span(2..4, SpanStyle::new().code())];
  let after = |editor: &Editor| editor.controller.caret_point(5).unwrap().x;
  let plain = Editor::new("x ab cd", code.clone());
  let mut marks = ThemeTextMarks::default();
  marks.code.padding = 5.0;
  let padded = Editor::with("x ab cd", code.clone(), move |input| input.text_marks(marks.clone()));
  assert!(
    near(after(&padded) - after(&plain), 10.0),
    "the room before and after the code: {}",
    after(&padded) - after(&plain)
  );
  // Code that starts a row keeps its room inside the row, as a document draws it: its fill starts where a row's
  // text does, and its text the room after that.
  let code = vec![span(0..2, SpanStyle::new().code())];
  let start = |editor: &Editor| editor.controller.caret_point(0).unwrap().x;
  let plain = Editor::new("ab cd", code.clone());
  let mut marks = ThemeTextMarks::default();
  marks.code.padding = 5.0;
  let padded = Editor::with("ab cd", code, move |input| input.text_marks(marks.clone()));
  assert!(
    near(start(&padded), start(&plain) + 5.0),
    "{} and {}",
    start(&padded),
    start(&plain)
  );
}

#[test]
fn styled_a_run_of_code_in_a_language_has_a_band_over_it_that_names_it() {
  use lurq::components::ParagraphHeader;
  let rust = ParagraphKind::code(Some("rust"));
  let kinds = Signal::new(vec![Body, rust, rust]);
  let bound = kinds.clone();
  let mut editor = Editor::with("a\nfn x\ny", vec![], move |input| {
    input.paragraphs(
      bound.clone(),
      ParagraphStyles::new().gap(GAP).with(
        rust,
        ParagraphStyle::new()
          .indent(12.0)
          .joined(true)
          .header(ParagraphHeader::new(28.0, 12.0).font_size(11.0).line(1.0, LINE)),
      ),
    )
  });
  // The block's first line stands under the band's 28.
  let pitch = top(&editor, 2) - top(&editor, 0);
  assert!(near(pitch, ROW + GAP + 28.0), "{pitch}");
  let snapshot = editor.render();
  let line = snapshot
    .rects
    .iter()
    .find(|rect| rect.color == LINE)
    .expect("the line under the band");
  assert!(line.width > 300.0, "across the input: {}", line.width);
  assert!(near(line.height, 1.0));
  let band_glyphs = snapshot
    .glyphs
    .iter()
    .filter(|glyph| glyph.y + glyph.height <= line.y + 0.5 && glyph.y >= line.y - 28.0)
    .count();
  assert_eq!(band_glyphs, 4, "the four letters of its name");
  // A block with no language has none.
  kinds.set(vec![
    Body,
    ParagraphKind::Code { language: None },
    ParagraphKind::Code { language: None },
  ]);
  let snapshot = editor.render();
  assert!(snapshot.rects.iter().all(|rect| rect.color != LINE), "no band");
}

#[test]
fn styled_a_band_says_the_label_it_is_given_for_its_language() {
  use lurq::components::{HeaderLabel, ParagraphHeader};
  let bash = ParagraphKind::code(Some("bash"));
  let label = HeaderLabel::new(|language| match language {
    "bash" => "Shell".to_string(),
    other => other.to_string(),
  });
  let mut editor = Editor::with("ls", vec![], move |input| {
    input.paragraphs(
      Signal::new(vec![bash]),
      ParagraphStyles::new().with(
        bash,
        ParagraphStyle::new().header(
          ParagraphHeader::new(28.0, 12.0)
            .font_size(11.0)
            .line(1.0, LINE)
            .label(label.clone()),
        ),
      ),
    )
  });
  let snapshot = editor.render();
  let line = snapshot
    .rects
    .iter()
    .find(|rect| rect.color == LINE)
    .expect("the line under the band");
  let band_glyphs = snapshot
    .glyphs
    .iter()
    .filter(|glyph| glyph.y + glyph.height <= line.y + 0.5 && glyph.y >= line.y - 28.0)
    .count();
  assert_eq!(band_glyphs, 5, "the five letters of `Shell`, not the four of `bash`");
}

#[test]
fn styled_a_run_with_an_edge_has_one_box_round_it_band_and_all() {
  use lurq::components::ParagraphHeader;
  let rust = ParagraphKind::code(Some("rust"));
  let mut editor = Editor::with("a\nfn x\ny\nb", vec![], move |input| {
    input.paragraphs(
      Signal::new(vec![Body, rust, rust, Body]),
      ParagraphStyles::new().gap(GAP).with(
        rust,
        ParagraphStyle::new()
          .indent(12.0)
          .joined(true)
          .background(FILL, 6.0)
          .edge(1.0, EDGE)
          .header(ParagraphHeader::new(28.0, 12.0).line(1.0, LINE)),
      ),
    )
  });
  let snapshot = editor.render();
  let edged: Vec<_> = snapshot.rects.iter().filter(|rect| rect.stroke_color == EDGE).collect();
  assert_eq!(edged.len(), 1, "one box round the run");
  let edge = edged[0];
  assert!(edge.stroke.iter().all(|side| near(*side, 1.0)), "{:?}", edge.stroke);
  assert!(
    edge.radii.iter().all(|radius| near(*radius, 6.0)),
    "in the fill's corners"
  );
  let fill = snapshot
    .rects
    .iter()
    .find(|rect| rect.color == FILL)
    .expect("the run's fill");
  assert!(
    near(edge.x, fill.x) && near(edge.y, fill.y) && near(edge.width, fill.width) && near(edge.height, fill.height),
    "the edge is the fill's box: {edge:?} {fill:?}"
  );
  assert!(
    near(edge.height, 28.0 + 2.0 * ROW),
    "the band and both lines: {}",
    edge.height
  );
  let line = snapshot
    .rects
    .iter()
    .find(|rect| rect.color == LINE)
    .expect("the band's line");
  assert!(edge.order > line.order, "drawn over the band");
}
