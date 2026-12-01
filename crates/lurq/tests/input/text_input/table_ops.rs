//! What an edit is made for a table to stay whole, and what a command on a table changes: told the kinds and the
//! paragraphs of a text, each says the text and the kinds it leaves.
use std::ops::Range;

use super::*;
use crate::components::styled_text::{RichText, normalize_kinds, paragraph_ranges};

/// A paragraph, a table of a head and two rows, a paragraph.
const DOCUMENT: &str = "Before.\n\n| A | Z |\n|---|---|\n| one | two |\n| three | four |\n\nAfter.";

fn read(markdown: &str) -> (String, Vec<ParagraphKind>) {
  let document = RichText::from_markdown(markdown);
  (document.text, document.paragraphs)
}

/// The kinds, a letter each: `p` body text, `H` a cell of a head and `c` a cell under it, a bar before the cell
/// that starts a row.
fn shape(kinds: &[ParagraphKind]) -> String {
  kinds
    .iter()
    .map(|kind| match kind {
      ParagraphKind::Cell { column, header, .. } => {
        format!(
          "{}{}",
          if *column == 0 { "|" } else { "" },
          if *header { 'H' } else { 'c' }
        )
      }
      ParagraphKind::Body => "p".to_owned(),
      _ => "?".to_owned(),
    })
    .collect()
}

/// The text and the kinds the edit that puts `text` in place of `range` leaves, and where it leaves the caret.
/// An edit the tables leave as it is, is made as it is.
fn edited(markdown: &str, range: impl Fn(&str) -> Range<usize>, text: &str) -> (String, String, usize) {
  let (mut value, kinds) = read(markdown);
  let (range, paragraphs) = (range(&value), paragraph_ranges(&value));
  let Some(kept) = keep_tables(&kinds, &paragraphs, range.clone(), text) else {
    value.replace_range(range.clone(), text);
    let after = paragraph_ranges(&value);
    let kinds = crate::components::styled_text::splice_kinds(&kinds, &paragraphs, &after, range.clone(), text.len());
    return (value, shape(&kinds), range.start + text.len());
  };
  value.replace_range(range.clone(), &kept.text);
  let kinds = normalize_kinds(kept.kinds, paragraph_ranges(&value).len());
  (value, shape(&kinds), range.start + kept.caret)
}

/// The text and the kinds a plan leaves, and the paragraph it puts the caret in.
fn planned(
  markdown: &str,
  at: &str,
  plan: impl Fn(&[ParagraphKind], &[Range<usize>], usize) -> Option<TablePlan>,
) -> Option<(String, String, Option<TableCaret>)> {
  let (mut value, kinds) = read(markdown);
  let paragraphs = paragraph_ranges(&value);
  let paragraph = paragraph_of(&paragraphs, value.find(at).expect("the text is there"));
  let plan = plan(&kinds, &paragraphs, paragraph)?;
  for (range, text) in plan.edits.iter().rev() {
    value.replace_range(range.clone(), text);
  }
  let kinds = normalize_kinds(plan.kinds, paragraph_ranges(&value).len());
  Some((value, shape(&kinds), plan.caret))
}

fn changed(markdown: &str, at: &str, change: TableChange) -> (String, String, Option<TableCaret>) {
  planned(markdown, at, |kinds, paragraphs, paragraph| {
    change_table(kinds, paragraphs, paragraph, change)
  })
  .expect("the caret is in a cell")
}

#[test]
fn the_document_is_read_as_a_table_between_two_paragraphs() {
  let (text, kinds) = read(DOCUMENT);
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\nthree\nfour\nAfter.");
  assert_eq!(shape(&kinds), "p|HH|cc|ccp");
  let table = table_at(&kinds, 4).unwrap();
  assert_eq!((table.first, table.end, table.columns, table.rows()), (1, 7, 2, 3));
  assert_eq!(table.place(4), (1, 1));
  assert_eq!(table_at(&kinds, 0), None);
}

#[test]
fn typing_in_a_cell_is_any_typing_and_a_line_break_in_it_is_a_space() {
  let (text, kinds) = read(DOCUMENT);
  let (paragraphs, at) = (paragraph_ranges(&text), text.find("ne").unwrap());
  assert_eq!(keep_tables(&kinds, &paragraphs, at..at, "x"), None);
  assert_eq!(keep_tables(&kinds, &paragraphs, at..at + 1, ""), None);
  // Outside a table nothing is the table's.
  assert_eq!(keep_tables(&kinds, &paragraphs, 0..3, "x\ny"), None);

  let (text, kinds, caret) = edited(DOCUMENT, |text| text.find("ne").map(|at| at..at).unwrap(), "x\ny");
  assert_eq!(text, "Before.\nA\nZ\nox yne\ntwo\nthree\nfour\nAfter.");
  assert_eq!(kinds, "p|HH|cc|ccp");
  assert_eq!(caret, text.find("ne").unwrap());
}

#[test]
fn the_break_between_two_cells_is_not_removed() {
  // Backspace at the start of `two`: nothing goes, and the caret is at the end of `one`.
  let before = |text: &str| text.find("two").map(|at| at - 1..at).unwrap();
  let (text, kinds, caret) = edited(DOCUMENT, before, "");
  assert_eq!(text, read(DOCUMENT).0);
  assert_eq!(kinds, "p|HH|cc|ccp");
  assert_eq!(caret, text.find("one").unwrap() + 3);
  // Nor the break before a table, by Delete at the end of the paragraph over it, nor the one after it.
  for word in ["A", "After."] {
    let (text, kinds, _) = edited(DOCUMENT, |text| text.find(word).map(|at| at - 1..at).unwrap(), "");
    assert_eq!((text, kinds.as_str()), (read(DOCUMENT).0, "p|HH|cc|ccp"), "{word}");
  }
}

#[test]
fn a_selection_through_cells_clears_them_and_keeps_them() {
  let range = |text: &str| text.find("ne").unwrap()..text.find("ur").unwrap();
  let (text, kinds, caret) = edited(DOCUMENT, range, "x\n");
  assert_eq!(text, "Before.\nA\nZ\nox \n\n\nur\nAfter.");
  assert_eq!(kinds, "p|HH|cc|ccp");
  assert_eq!(caret, text.find("ox ").unwrap() + 3);
}

#[test]
fn a_selection_into_a_table_and_one_out_of_it_keep_its_cells() {
  // From the paragraph over the table into its head.
  let range = |text: &str| 3..text.find('Z').unwrap();
  let (text, kinds, caret) = edited(DOCUMENT, range, "!");
  assert_eq!(text, "Bef!\n\nZ\none\ntwo\nthree\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|cc|ccp", 4));
  // From a cell to the paragraph under the table: what is left of it is a paragraph of its own.
  let range = |text: &str| text.find("ree").unwrap()..text.find("ter.").unwrap();
  let (text, kinds, _) = edited(DOCUMENT, range, "");
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\nth\n\nter.");
  assert_eq!(kinds, "p|HH|cc|ccp");
}

#[test]
fn a_table_covered_whole_goes_with_the_selection() {
  let whole = |text: &str| text.find('A').unwrap()..text.find("four").unwrap() + 4;
  let (text, kinds, _) = edited(DOCUMENT, whole, "x");
  assert_eq!((text.as_str(), kinds.as_str()), ("Before.\nx\nAfter.", "ppp"));
  // And with everything round it.
  let (text, kinds, _) = edited(DOCUMENT, |text| 0..text.len(), "");
  assert_eq!((text.as_str(), kinds.as_str()), ("", "p"));
  // A table that starts the text, selected with what follows it.
  let alone = "| A |\n|---|\n| 1 |\n\nAfter.";
  let (text, kinds, _) = edited(alone, |text| 0..text.len(), "");
  assert_eq!((text.as_str(), kinds.as_str()), ("", "p"));
}

#[test]
fn a_row_is_added_over_and_under_the_carets() {
  let (text, kinds, caret) = changed(DOCUMENT, "one", TableChange::RowBelow);
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\n\n\nthree\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|cc|cc|ccp", Some(TableCaret::Start(5))));
  let (text, kinds, caret) = changed(DOCUMENT, "three", TableChange::RowAbove);
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\n\n\nthree\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|cc|cc|ccp", Some(TableCaret::Start(5))));
  // Under the last row, and over the head: the head is then a row.
  let (text, kinds, _) = changed(DOCUMENT, "four", TableChange::RowBelow);
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\nthree\nfour\n\n\nAfter.");
  assert_eq!(kinds, "p|HH|cc|cc|ccp");
  let (text, kinds, caret) = changed(DOCUMENT, "Z", TableChange::RowAbove);
  assert_eq!(text, "Before.\n\n\nA\nZ\none\ntwo\nthree\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|cc|cc|ccp", Some(TableCaret::Start(1))));
}

#[test]
fn a_column_is_added_before_and_after_the_carets() {
  let (text, kinds, caret) = changed(DOCUMENT, "one", TableChange::ColumnAfter);
  assert_eq!(text, "Before.\nA\n\nZ\none\n\ntwo\nthree\n\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HHH|ccc|cccp", Some(TableCaret::Start(5))));
  let (text, kinds, caret) = changed(DOCUMENT, "one", TableChange::ColumnBefore);
  assert_eq!(text, "Before.\n\nA\nZ\n\none\ntwo\n\nthree\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HHH|ccc|cccp", Some(TableCaret::Start(4))));
  let (text, kinds, _) = changed(DOCUMENT, "four", TableChange::ColumnAfter);
  assert_eq!(text, "Before.\nA\nZ\n\none\ntwo\n\nthree\nfour\n\nAfter.");
  assert_eq!(kinds, "p|HHH|ccc|cccp");
}

#[test]
fn a_row_and_a_column_are_removed() {
  let (text, kinds, caret) = changed(DOCUMENT, "two", TableChange::RemoveRow);
  assert_eq!(text, "Before.\nA\nZ\nthree\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|ccp", Some(TableCaret::Start(4))));
  // The last row, and the head: the row under it is the head then.
  let (text, kinds, caret) = changed(DOCUMENT, "three", TableChange::RemoveRow);
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|ccp", Some(TableCaret::Start(3))));
  let (text, kinds, _) = changed(DOCUMENT, "A", TableChange::RemoveRow);
  assert_eq!(
    (text.as_str(), kinds.as_str()),
    ("Before.\none\ntwo\nthree\nfour\nAfter.", "p|HH|ccp")
  );

  let (text, kinds, caret) = changed(DOCUMENT, "one", TableChange::RemoveColumn);
  assert_eq!(text, "Before.\nZ\ntwo\nfour\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|H|c|cp", Some(TableCaret::Start(2))));
  let (text, kinds, caret) = changed(DOCUMENT, "four", TableChange::RemoveColumn);
  assert_eq!(text, "Before.\nA\none\nthree\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|H|c|cp", Some(TableCaret::Start(3))));
}

#[test]
fn the_only_row_the_only_column_and_the_table_leave_a_paragraph() {
  let small = "| A |\n|---|\n\nAfter.";
  for change in [TableChange::RemoveRow, TableChange::RemoveColumn, TableChange::Remove] {
    let (text, kinds, caret) = changed(small, "A", change);
    assert_eq!((text.as_str(), kinds.as_str()), ("\nAfter.", "pp"), "{change:?}");
    assert_eq!(caret, Some(TableCaret::Start(0)));
  }
  let (text, kinds, _) = changed(DOCUMENT, "two", TableChange::Remove);
  assert_eq!((text.as_str(), kinds.as_str()), ("Before.\n\nAfter.", "ppp"));
}

#[test]
fn a_column_is_aligned_in_every_row() {
  let (text, kinds) = read(DOCUMENT);
  let paragraphs = paragraph_ranges(&text);
  let plan = change_table(&kinds, &paragraphs, 4, TableChange::Align(CellAlign::Right)).unwrap();
  assert!(plan.edits.is_empty());
  let aligns: Vec<CellAlign> = plan
    .kinds
    .iter()
    .filter_map(|kind| match kind {
      ParagraphKind::Cell { align, .. } => Some(*align),
      _ => None,
    })
    .collect();
  let (start, right) = (CellAlign::Start, CellAlign::Right);
  assert_eq!(aligns, [start, right, start, right, start, right]);
  assert_eq!(change_table(&kinds, &paragraphs, 0, TableChange::RowBelow), None);
}

#[test]
fn tab_goes_through_the_cells_and_adds_a_row_after_the_last() {
  let step = |at: &str, step| {
    planned(DOCUMENT, at, |kinds, paragraphs, paragraph| {
      step_in_table(kinds, paragraphs, paragraph, step)
    })
    .unwrap()
  };
  assert_eq!(step("one", TableStep::Next).2, Some(TableCaret::All(4)));
  assert_eq!(step("one", TableStep::Previous).2, Some(TableCaret::All(2)));
  assert_eq!(step("A", TableStep::Previous).2, None);
  let (text, kinds, caret) = step("four", TableStep::Next);
  assert_eq!(text, "Before.\nA\nZ\none\ntwo\nthree\nfour\n\n\nAfter.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|cc|cc|ccp", Some(TableCaret::Start(7))));
}

#[test]
fn enter_goes_down_the_column_and_out_of_the_last_row() {
  let step = |markdown: &str, at: &str| {
    planned(markdown, at, |kinds, paragraphs, paragraph| {
      step_in_table(kinds, paragraphs, paragraph, TableStep::Down)
    })
    .unwrap()
  };
  assert_eq!(step(DOCUMENT, "Z").2, Some(TableCaret::All(4)));
  // To the paragraph after the table, where there is one.
  let (text, _, caret) = step(DOCUMENT, "three");
  assert_eq!((text, caret), (read(DOCUMENT).0, Some(TableCaret::Start(7))));
  // A table that ends the text is given one.
  let (text, kinds, caret) = step("| A |\n|---|\n| 1 |", "1");
  assert_eq!((text.as_str(), kinds.as_str()), ("A\n1\n", "|H|cp"));
  assert_eq!(caret, Some(TableCaret::Start(2)));
}

#[test]
fn a_table_is_put_after_the_carets_paragraph_or_in_its_place() {
  let put = |markdown: &str, at: &str| {
    planned(markdown, at, |kinds, paragraphs, paragraph| {
      insert_table(kinds, paragraphs, paragraph, 2, 2)
    })
  };
  // After a paragraph with text, and before what follows it.
  let (text, kinds, caret) = put("First.\n\nSecond.", "First").unwrap();
  assert_eq!(text, "First.\n\n\n\n\nSecond.");
  assert_eq!((kinds.as_str(), caret), ("p|HH|ccp", Some(TableCaret::Start(1))));
  // At the end of the text: with a paragraph after it.
  let (text, kinds, _) = put("First.", "First").unwrap();
  assert_eq!((text.as_str(), kinds.as_str()), ("First.\n\n\n\n\n", "p|HH|ccp"));
  // In the place of an empty paragraph.
  let (text, kinds, caret) = put("", "").unwrap();
  assert_eq!((text.as_str(), kinds.as_str()), ("\n\n\n\n", "|HH|ccp"));
  assert_eq!(caret, Some(TableCaret::Start(0)));
  // Not in a cell.
  assert_eq!(put(DOCUMENT, "one"), None);
}
