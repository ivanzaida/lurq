//! A text is as high as its lines together, however deep each line's baseline lies in it: that depends on the font
//! and its size, and a line with no letters has it in its middle (issue #542). The weight-probe face has an ascent
//! of 0.8 and a descent of 0.2, and "a" advances half its size.

use super::GlyphEngine;
use crate::{
  components::OBJECT_CHARACTER,
  layout::{
    quad::RichTextSpan,
    text_style::{TextStyle, VerticalAlign},
  },
};

const REGULAR: &[u8] = include_bytes!("../../../tests/assets/weight_probe/LurqWeightProbe-Regular.ttf");
const LINE: f32 = 21.0;

fn engine() -> GlyphEngine {
  let mut engine = GlyphEngine::new();
  engine.load_font(REGULAR.to_vec());
  engine
}

/// Letters of `size` in a line [`LINE`] high.
fn letters(size: f32) -> TextStyle {
  TextStyle {
    font_family: "Lurq Weight Probe".into(),
    font_size: size,
    line_height: LINE / size,
    ..TextStyle::default()
  }
}

fn spans(parts: &[(&str, f32)]) -> Vec<RichTextSpan> {
  parts
    .iter()
    .map(|(text, size)| RichTextSpan::new(*text, letters(*size)))
    .collect()
}

#[track_caller]
fn assert_height(actual: f32, expected: f32, what: &str) {
  assert!(
    (actual - expected).abs() < 0.01,
    "{what}: {actual} high where {expected} was expected"
  );
}

#[test]
fn a_rich_text_is_as_high_as_its_lines() {
  let object = OBJECT_CHARACTER.to_string();
  let cases: &[(&[(&str, f32)], f32, f32)] = &[
    // Letters of other sizes in the first and the last line.
    (&[("aa\n", 14.0), ("aa", 1.0)], f32::MAX, 2.0),
    (&[("aa\n", 1.0), ("aa", 14.0)], f32::MAX, 2.0),
    (&[("aa\n", 14.0), ("aa\n", 1.0), ("aa", 14.0)], f32::MAX, 3.0),
    // Words, and nothing but an object's placeholder in the last line.
    (&[("aa\n", 14.0), (&object, 1.0)], f32::MAX, 2.0),
    // The line breaks by itself: "aaaa" is 28 wide.
    (&[("aaaa ", 14.0), ("aa", 1.0)], 28.0, 2.0),
    (&[("aaaa aaaa ", 14.0), ("a", 8.0)], 28.0, 3.0),
    // A line with no letters.
    (&[("aa\n", 14.0), ("\n", 14.0)], f32::MAX, 2.0),
    (&[("\n", 14.0), ("aa", 14.0)], f32::MAX, 2.0),
    // What was right.
    (&[("aa ", 14.0), ("aa", 1.0)], f32::MAX, 1.0),
    (&[("aa\n", 14.0), ("aa", 14.0)], f32::MAX, 2.0),
    (&[("aa", 14.0), ("aa\n", 14.0)], f32::MAX, 1.0),
    (&[("", 14.0), ("", 14.0)], f32::MAX, 1.0),
  ];
  let mut engine = engine();
  for (parts, width, lines) in cases {
    for scale in [1.0, 1.5] {
      let size = engine.measure_rich_text(&spans(parts), scale, width * scale);
      assert_height(size.height, lines * LINE * scale, &format!("{parts:?} at {scale}"));
    }
  }
}

#[test]
fn a_rich_text_whose_lines_are_not_equally_high_is_as_high_as_all_of_them() {
  let mut engine = engine();
  let tall = TextStyle {
    line_height: 2.0,
    ..letters(20.0)
  };
  for (first, last) in [(letters(14.0), tall.clone()), (tall, letters(14.0))] {
    let spans = [RichTextSpan::new("aa\n", first), RichTextSpan::new("aa", last)];
    let height = engine.measure_rich_text(&spans, 1.0, f32::MAX).height;
    assert_height(height, LINE + 40.0, "21 and 40");
  }
}

#[test]
fn a_plain_text_is_as_high_as_its_lines() {
  let mut engine = engine();
  let style = letters(14.0);
  let trimmed = TextStyle {
    trim_line_box: true,
    ..style.clone()
  };
  for (text, width, lines) in [
    // A line with no letters, first and last.
    ("\naa", f32::MAX, 2.0),
    ("aa\n\n", f32::MAX, 2.0),
    ("aa\n\n\n", f32::MAX, 3.0),
    // What was right.
    ("", f32::MAX, 1.0),
    ("aa", f32::MAX, 1.0),
    ("aa\n", f32::MAX, 1.0),
    ("aa\n\naa", f32::MAX, 3.0),
    ("aaaa aaaa", 28.0, 2.0),
  ] {
    let height = engine.measure_text(text, &style, width).height;
    assert_height(height, lines * LINE, &format!("{text:?}"));
    let height = engine.measure_text(text, &trimmed, width).height;
    assert_height(height, lines * LINE - 7.0, &format!("{text:?}, trimmed"));
  }
}

/// Letters another font draws lie at another depth than those of the text's own.
#[test]
fn a_plain_text_is_as_high_as_its_lines_whatever_fonts_draw_them() {
  let mut engine = engine();
  let style = letters(14.0);
  for text in ["aa\n漢字", "漢字\naa", "aa\nกำ", "aa\n😀"] {
    let height = engine.measure_text(text, &style, f32::MAX).height;
    assert_height(height, 2.0 * LINE, &format!("{text:?}"));
  }
}

/// The lines, the carets and the glyphs of a rich text are where its height says: from its top down, in a box as high
/// as it is and in the middle of a higher one.
#[test]
fn a_rich_text_is_drawn_in_the_height_it_is_measured() {
  let mut engine = engine();
  for (first, last) in [(14.0, 4.0), (4.0, 14.0), (14.0, 14.0)] {
    let spans = spans(&[("aa\n", first), ("aa", last)]);
    let what = format!("{first} over {last}");
    let (size, boxes) = engine.rich_text_span_boxes(&spans, f32::MAX, false);
    assert_height(size.height, 2.0 * LINE, &what);
    assert_eq!(boxes.len(), 2, "{what}");
    for (line, (span, size)) in boxes.iter().zip([first, last]).enumerate() {
      let top = line as f32 * LINE;
      assert_eq!((span.top, span.height), (top, LINE), "{what}: line {line}");
      let baseline = top + LINE / 2.0 + 0.3 * size;
      assert!((span.baseline - baseline).abs() < 0.01, "{what}: line {line}");
    }

    let carets = engine.rich_text_caret_positions(&spans, 1.0, f32::MAX, false);
    let mut rows: Vec<f32> = carets.iter().map(|caret| caret.y).collect();
    rows.dedup();
    assert_eq!(rows, [0.0, LINE], "{what}: carets");

    for (align, height, top) in [
      (VerticalAlign::Center, 42.0, 0.0),
      (VerticalAlign::Center, 62.0, 10.0),
      (VerticalAlign::Bottom, 62.0, 20.0),
    ] {
      let offset = engine.rich_text_vertical_align_offset(&spans, 1.0, f32::MAX, false, align, height);
      assert!((offset - top).abs() < 0.01, "{what}: at {offset} in {height}");
    }

    let mut glyphs = Vec::new();
    engine.rasterize_rich_text_with_wrap_into(&spans, f32::MAX, false, 0.0, 0.0, &mut glyphs);
    assert_eq!(glyphs.len(), 4, "{what}");
    for (at, glyph) in glyphs.iter().enumerate() {
      let top = (at / 2) as f32 * LINE;
      assert!(
        glyph.y >= top && glyph.y + glyph.height <= top + LINE,
        "{what}: the letter {at} is in its line, at {} and {} high",
        glyph.y,
        glyph.height
      );
    }
  }
}
