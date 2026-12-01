//! A table of a document is its cells, a paragraph each, which an editor edits; it is written back as a table of
//! Markdown, and as its source wrote it while no one changed it.
use super::*;
use crate::components::styled_text::{CellAlign, ParagraphKind, SpanStyle};

fn cell(column: u8, header: bool) -> ParagraphKind {
  ParagraphKind::cell(column, header)
}

fn aligned(column: u8, header: bool, align: CellAlign) -> ParagraphKind {
  ParagraphKind::Cell { column, header, align }
}

/// The document a source says, checked to be written back as a source that reads as it.
fn read(source: &str) -> RichText {
  let document = RichText::from_markdown(source);
  assert!(
    RichText::keeps(source),
    "{source:?} was written back as {:?}",
    document.to_markdown()
  );
  document
}

#[test]
fn a_table_is_read_as_its_cells_and_written_back_as_it_was() {
  let source = "Before.\n\n| A | B |\n|---|---|\n| `x` | y |\n\nAfter.";
  let document = read(source);
  assert_eq!(document.text, "Before.\nA\nB\nx\ny\nAfter.");
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Body,
      cell(0, true),
      cell(1, true),
      cell(0, false),
      cell(1, false),
      ParagraphKind::Body
    ]
  );
  assert!(document.objects.is_empty(), "no block kept as written");
  assert_eq!(document.spans, [StyledSpan::new(12..13, SpanStyle::new().code())]);
  // No one changed it: its bars and its dashes are where its source put them.
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_changed_table_is_written_in_the_inputs_own_form() {
  let document = read("| A | B |\n|:--|--:|\n| 1 | 2 |");
  assert_eq!(
    document.paragraphs,
    [
      aligned(0, true, CellAlign::Left),
      aligned(1, true, CellAlign::Right),
      aligned(0, false, CellAlign::Left),
      aligned(1, false, CellAlign::Right),
    ]
  );
  // The cell that held 1 holds 10.
  let changed = RichText::new(
    document.text.replace('1', "10"),
    document.spans.clone(),
    document.paragraphs.clone(),
  );
  let written = changed.to_markdown();
  assert_eq!(written, "| A | B |\n| :-- | --: |\n| 10 | 2 |");
  assert_eq!(RichText::from_markdown(&written), changed);
}

#[test]
fn a_bar_in_a_cell_is_the_cells_and_a_row_left_short_is_filled() {
  let document = read("| a \\| b | c |\n|---|:-:|\n| d | e |");
  assert_eq!(document.text, "a | b\nc\nd\ne");
  assert!(document.to_markdown().contains("a \\| b"));
  // An edit left a row with one cell: it is written with an empty one after it.
  let short = RichText::new("h\ni\nj", vec![], vec![cell(0, true), cell(1, true), cell(0, false)]);
  assert_eq!(short.to_markdown(), "| h | i |\n| --- | --- |\n| j |  |");
  assert_eq!(RichText::from_markdown(&short.to_markdown()).text, "h\ni\nj\n");
}

#[test]
fn the_cells_after_a_head_are_counted_into_its_rows() {
  // Whatever columns the cells say, they are rows of the head's length, in its alignments.
  let document = RichText::new(
    "a\nb\nc\nd\ne\nf",
    vec![],
    vec![
      aligned(0, true, CellAlign::Center),
      cell(1, true),
      cell(7, false),
      cell(7, false),
      cell(0, false),
      cell(3, true),
    ],
  );
  assert_eq!(
    document.paragraphs,
    [
      aligned(0, true, CellAlign::Center),
      cell(1, true),
      aligned(0, false, CellAlign::Center),
      cell(1, false),
      aligned(0, false, CellAlign::Center),
      cell(1, false),
    ]
  );
}

#[test]
fn two_tables_one_after_the_other_stay_two() {
  let source = "| A |\n|---|\n| 1 |\n\n| B | C |\n|---|---|\n| 2 | 3 |";
  let document = read(source);
  assert_eq!(
    document.paragraphs,
    [
      cell(0, true),
      cell(0, false),
      cell(0, true),
      cell(1, true),
      cell(0, false),
      cell(1, false)
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn marks_a_link_and_an_empty_cell_stay_in_their_cells() {
  let source = "| Name | Notes |\n|---|---|\n| **api** | see [docs](/docs) |\n|  | *later* |";
  let document = read(source);
  assert_eq!(document.text, "Name\nNotes\napi\nsee docs\n\nlater");
  assert_eq!(document.paragraphs.len(), 6);
  assert_eq!(document.to_markdown(), source);
}
