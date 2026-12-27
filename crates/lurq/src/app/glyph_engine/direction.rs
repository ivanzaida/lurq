//! The direction of a run, told to cosmic-text's cache of shaped words.
//!
//! cosmic-text keeps the glyphs of each word it shaped (`ShapeRunCache`) by the word's text and its attributes,
//! and not by the direction the word ran in (0.19.0, `shape_run_cached`). A word shaped in a run that goes right
//! to left has its glyphs in that order, and came back so for the same word of any later text where it goes left
//! to right: once `--abc \u{202e}def ghi--` was drawn anywhere, a plain `def` was drawn `fed` until the words
//! were shaped anew (#321). Punctuation that stands among the words of a right-to-left script in one text and
//! among Latin ones in another meets the same way.
//!
//! So the runs of a line that go right to left are given attributes of their own before the line is shaped: a
//! bit of the attributes' `metadata`, which is a part of the cache's key. The bit says nothing else, and what
//! reads a glyph's metadata for the span it is of takes it off ([`span_of`]).

use std::ops::Range;

use cosmic_text::{AttrsList, Buffer, BufferLine, FontSystem};
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

use super::han_fonts;

/// The bit of an attribute's metadata that says its run goes right to left.
const RIGHT_TO_LEFT: usize = 1 << (usize::BITS - 1);

/// The metadata a span was given, without what [`mark_runs`] added to it.
pub(crate) fn span_of(metadata: usize) -> usize {
  metadata & !RIGHT_TO_LEFT
}

/// Shaping that tells the direction of its runs.
pub(crate) trait ShapeMarked {
  /// `Buffer::shape_until_scroll` without pruning, after the lines it is to shape were marked ([`mark_line`]).
  fn shape_marked(&mut self, fonts: &mut FontSystem);
}

impl ShapeMarked for Buffer {
  fn shape_marked(&mut self, fonts: &mut FontSystem) {
    for line in &mut self.lines {
      mark_line(line, fonts);
    }
    self.shape_until_scroll(fonts, false);
  }
}

/// Tells the shaping of a line that is yet to be shaped what cosmic-text does not see by itself: the font of a
/// Japanese line, and the runs that go right to left. A shaped line was marked before it was.
pub(crate) fn mark_line(line: &mut BufferLine, fonts: &mut FontSystem) {
  if line.shape_opt().is_some() {
    return;
  }
  let japanese = han_fonts::is_japanese(line.text());
  if !japanese && !may_run_right_to_left(line.text()) {
    return;
  }
  let mut attrs = line.attrs_list().clone();
  let marked = japanese && han_fonts::mark_japanese(line.text(), &mut attrs, fonts);
  if mark_runs(line.text(), &mut attrs) || marked {
    line.set_attrs_list(attrs);
  }
}

/// Gives the runs of `text` that go right to left attributes of their own in `attrs`. Whether there was one.
pub(crate) fn mark_runs(text: &str, attrs: &mut AttrsList) -> bool {
  if !may_run_right_to_left(text) {
    return false;
  }
  let runs = right_to_left_runs(text);
  if runs.is_empty() {
    return false;
  }
  // Where the attributes change: a run is marked a stretch of one set of attributes at a time.
  let source = attrs.clone();
  let mut cuts: Vec<usize> = source
    .spans_iter()
    .flat_map(|(span, _)| [span.start, span.end])
    .collect();
  cuts.sort_unstable();
  cuts.dedup();
  for run in runs {
    let mut start = run.start;
    while start < run.end {
      let end = cuts
        .iter()
        .copied()
        .find(|cut| *cut > start)
        .map_or(run.end, |cut| cut.min(run.end));
      let stretch = source.get_span(start);
      let marked = stretch.metadata | RIGHT_TO_LEFT;
      attrs.add_span(start..end, &stretch.metadata(marked));
      start = end;
    }
  }
  true
}

/// Whether a run of `text` can go right to left: it holds a letter of a right-to-left script, or a control that
/// embeds, overrides or isolates to the left. Without one every level of the text is even.
fn may_run_right_to_left(text: &str) -> bool {
  use BidiClass::{AL, R, RLE, RLI, RLO};
  // The first of those is U+0590, and the lead byte of everything from U+0580 on is 0xD6 at the least.
  text.bytes().any(|byte| byte >= 0xD6)
    && text
      .chars()
      .any(|ch| matches!(bidi_class(ch), R | AL | RLE | RLO | RLI))
}

/// The ranges of `text`, in bytes, that cosmic-text shapes right to left: the runs of odd level as its
/// `ShapeLine::build` resolves them.
fn right_to_left_runs(text: &str) -> Vec<Range<usize>> {
  let bidi = BidiInfo::new(text, None);
  let mut runs: Vec<Range<usize>> = Vec::new();
  for paragraph in &bidi.paragraphs {
    let levels = adjusted_levels(&bidi, paragraph.level);
    for index in paragraph.range.clone() {
      if !levels[index].is_rtl() {
        continue;
      }
      match runs.last_mut() {
        Some(run) if run.end == index => run.end = index + 1,
        _ => runs.push(index..index + 1),
      }
    }
  }
  runs
}

/// The levels of the text with the white space that ends a line, or stands before a separator, at the
/// paragraph's: what cosmic-text makes its spans from (`ShapeLine::adjust_levels`, rule L1 of UAX #9). A level
/// that differed from its would leave a word's direction out of its key again.
fn adjusted_levels(bidi: &BidiInfo<'_>, paragraph: Level) -> Vec<Level> {
  use BidiClass::{B, BN, FSI, LRE, LRI, LRO, PDF, PDI, RLE, RLI, RLO, S, WS};
  let mut levels = bidi.levels.clone();
  let mut reset_from = Some(0);
  let mut reset_to = None;
  for (index, ch) in bidi.text.char_indices() {
    match bidi.original_classes[index] {
      RLE | LRE | RLO | LRO | PDF | BN => {}
      B | S => {
        reset_to = Some(index + ch.len_utf8());
        reset_from.get_or_insert(index);
      }
      WS | FSI | LRI | RLI | PDI => {
        reset_from.get_or_insert(index);
      }
      _ => reset_from = None,
    }
    if let (Some(from), Some(to)) = (reset_from, reset_to) {
      levels[from..to].fill(paragraph);
      reset_from = None;
      reset_to = None;
    }
  }
  if let Some(from) = reset_from {
    levels[from..].fill(paragraph);
  }
  levels
}

#[cfg(test)]
mod tests {
  use cosmic_text::{Attrs, AttrsList, Family, Metrics, Shaping};

  use super::*;
  use crate::{app::glyph_engine::GlyphEngine, layout::text_style::TextStyle};

  const OVERRIDDEN: &str = "--abc \u{202e}def ghi-- --x";
  const PLAIN: &str = "--abc def ghi-- --x";

  #[test]
  fn text_with_nothing_that_runs_right_to_left_is_left_as_it_is() {
    for text in [
      "",
      PLAIN,
      "caf\u{e9} \u{2192} na\u{ef}ve",
      "12 \u{0660}\u{0661}",
      "a \u{202d}b\u{202c} c",
    ] {
      let mut attrs = AttrsList::new(&Attrs::new());
      assert!(!mark_runs(text, &mut attrs), "{text:?}");
      assert!(attrs.spans().is_empty(), "{text:?}");
    }
  }

  #[test]
  fn the_runs_that_go_right_to_left_are_marked() {
    let marked = |text: &str| {
      let mut attrs = AttrsList::new(&Attrs::new());
      mark_runs(text, &mut attrs);
      let mut spans: Vec<_> = attrs
        .spans()
        .into_iter()
        .filter(|(_, attrs)| attrs.metadata & RIGHT_TO_LEFT != 0)
        .map(|(span, _)| (span.start, &text[span.clone()]))
        .collect();
      spans.sort_unstable();
      spans.into_iter().map(|(_, marked)| marked).collect::<String>()
    };
    // What the override reverses, the control itself aside.
    assert_eq!(marked(OVERRIDDEN), "def ghi-- --x");
    // Hebrew among Latin words, and the white space at the line's end at the paragraph's level.
    assert_eq!(marked("abc \u{5d0}\u{5d1}\u{5d2} def"), "\u{5d0}\u{5d1}\u{5d2}");
    assert_eq!(marked("abc \u{5d0}\u{5d1} "), "\u{5d0}\u{5d1}");
    // A number in a right-to-left paragraph goes left to right.
    assert_eq!(marked("\u{5d0}\u{5d1} 123 \u{5d2}"), "\u{5d0}\u{5d1}  \u{5d2}");
  }

  #[test]
  fn a_mark_keeps_the_attributes_of_what_it_marks() {
    let mut attrs = AttrsList::new(&Attrs::new());
    let bold = Attrs::new().weight(cosmic_text::Weight::BOLD).metadata(3);
    // Bold over `c def`: the override starts inside it.
    attrs.add_span(4..11, &bold);
    assert!(mark_runs(OVERRIDDEN, &mut attrs));

    let at = |index: usize| attrs.get_span(index);
    assert_eq!(
      (at(0).metadata, at(4).metadata),
      (0, 3),
      "what goes left to right is as it was"
    );
    assert_eq!(at(9).weight, cosmic_text::Weight::BOLD);
    assert_eq!(at(9).metadata, 3 | RIGHT_TO_LEFT);
    assert_eq!(span_of(at(9).metadata), 3);
    assert_eq!(at(12).weight, cosmic_text::Weight::NORMAL);
    assert_eq!(at(12).metadata, RIGHT_TO_LEFT);
  }

  /// The glyphs of `text`'s one line as the engine's fonts shape it: each one's place in the text and where it
  /// stands.
  fn shaped(engine: &mut GlyphEngine, text: &str) -> Vec<(usize, i32)> {
    shaped_with(engine, text, true)
  }

  fn shaped_with(engine: &mut GlyphEngine, text: &str, marked: bool) -> Vec<(usize, i32)> {
    let mut buffer = Buffer::new(&mut engine.font_system, Metrics::new(14.0, 18.0));
    let attrs = Attrs::new().family(Family::SansSerif);
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    if marked {
      buffer.shape_marked(&mut engine.font_system);
    } else {
      buffer.shape_until_scroll(&mut engine.font_system, false);
    }
    buffer
      .layout_runs()
      .flat_map(|run| run.glyphs.iter().map(|glyph| (glyph.start, glyph.x.round() as i32)))
      .collect()
  }

  /// #321: a word shaped under an override was drawn reversed in a later text with no override in it.
  #[test]
  fn a_word_shaped_right_to_left_is_shaped_again_where_it_goes_left_to_right() {
    let expected = shaped(&mut GlyphEngine::new(), PLAIN);
    let starts: Vec<usize> = expected.iter().map(|(start, _)| *start).collect();
    assert!(starts.is_sorted(), "plain text is shaped in its order: {starts:?}");

    let mut engine = GlyphEngine::new();
    shaped(&mut engine, OVERRIDDEN);
    assert_eq!(shaped(&mut engine, PLAIN), expected);
  }

  /// What the marks are for: without them cosmic-text gives the plain text the glyphs of the words it shaped under
  /// the override, in their order. When this fails its cache keeps a word by its direction, and the marks can go.
  #[test]
  fn without_the_marks_a_word_shaped_right_to_left_comes_back_reversed() {
    let expected = shaped_with(&mut GlyphEngine::new(), PLAIN, false);

    let mut engine = GlyphEngine::new();
    shaped_with(&mut engine, OVERRIDDEN, false);
    assert_ne!(shaped_with(&mut engine, PLAIN, false), expected);
  }

  /// The same through what a `Text` is measured and its carets are placed with.
  #[test]
  fn plain_text_is_laid_out_the_same_after_an_override_was() {
    let style = TextStyle::default();
    let carets = |engine: &mut GlyphEngine| -> Vec<(usize, i32)> {
      engine
        .caret_positions(PLAIN, &style, f32::MAX, false)
        .iter()
        .map(|caret| (caret.index, caret.x.round() as i32))
        .collect()
    };
    let expected = carets(&mut GlyphEngine::new());

    let mut engine = GlyphEngine::new();
    engine.measure_text(OVERRIDDEN, &style, f32::MAX);
    engine.caret_positions(OVERRIDDEN, &style, f32::MAX, false);
    assert_eq!(carets(&mut engine), expected);
  }
}
