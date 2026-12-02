//! The tables of a text whose paragraphs have kinds. A table is a run of paragraphs that are cells
//! ([`ParagraphKind::Cell`]): its head, then its rows, each as many cells as the head has. What is here is told
//! the kinds and the paragraphs of a text and says what an edit is to be for its tables to stay whole, and what a
//! command on a table changes: it changes nothing itself.
use std::ops::Range;

use super::{CellAlign, ParagraphKind, paragraph_of};

/// A table among the paragraphs of a text: its cells are the paragraphs `first..end`, `columns` of them a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TableSpan {
  pub(crate) first: usize,
  pub(crate) end: usize,
  pub(crate) columns: usize,
}

impl TableSpan {
  pub(crate) fn rows(&self) -> usize {
    (self.end - self.first).div_ceil(self.columns.max(1))
  }

  /// The row and the column of the cell that is the paragraph `paragraph`.
  pub(crate) fn place(&self, paragraph: usize) -> (usize, usize) {
    let at = paragraph.saturating_sub(self.first);
    (at / self.columns.max(1), at % self.columns.max(1))
  }

  /// The paragraph that is the cell at `column` of `row`.
  fn cell(&self, row: usize, column: usize) -> usize {
    self.first + row * self.columns + column
  }
}

/// The table the paragraph `paragraph` is a cell of. `kinds` are as an input keeps them
/// ([`super::normalize_kinds`]).
pub(crate) fn table_at(kinds: &[ParagraphKind], paragraph: usize) -> Option<TableSpan> {
  if !kinds.get(paragraph)?.is_cell() {
    return None;
  }
  // A table is a run of cells in the same blocks.
  let home = kinds[paragraph];
  let of_table = |kind: ParagraphKind| kind.is_cell() && kind.same_blocks(home);
  let mut first = paragraph;
  while first > 0 && !kinds[first].starts_table() && of_table(kinds[first - 1]) {
    first -= 1;
  }
  let mut end = paragraph + 1;
  while end < kinds.len() && of_table(kinds[end]) && !kinds[end].starts_table() {
    end += 1;
  }
  let columns = kinds[first..end]
    .iter()
    .take_while(|kind| matches!(kind.leaf(), ParagraphKind::Cell { header: true, .. }))
    .count()
    .max(1);
  Some(TableSpan { first, end, columns })
}

/// What an edit is made for the tables of the text to stay whole.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeptEdit {
  /// What takes the place of the bytes the edit replaces.
  pub(crate) text: String,
  /// Where the caret is left, in bytes from the start of what was replaced.
  pub(crate) caret: usize,
  /// The kinds of the paragraphs the edit leaves.
  pub(crate) kinds: Vec<ParagraphKind>,
}

/// What an edit that puts `text` in place of the bytes `range` is to be for the tables it touches to stay
/// whole, in a text whose paragraphs are at `paragraphs` and of `kinds`. `None` where it is to be as it is: it
/// touches no cell, or stays inside one and breaks no line in it.
///
/// A table that the range covers whole goes with it. Of a table it covers in part, what it covers of each cell is
/// cleared and the cells stay: the breaks between them are put back. Text put into a cell is one paragraph, a
/// line break in it a space.
pub(crate) fn keep_tables(
  kinds: &[ParagraphKind],
  paragraphs: &[Range<usize>],
  range: Range<usize>,
  text: &str,
) -> Option<KeptEdit> {
  if kinds.len() != paragraphs.len() {
    return None;
  }
  let (a, b) = (
    paragraph_of(paragraphs, range.start),
    paragraph_of(paragraphs, range.end),
  );
  let (in_a, in_b) = (table_at(kinds, a), table_at(kinds, b));
  if in_a.is_none() && in_b.is_none() {
    return None;
  }
  let breaks = |text: &str| super::paragraph_ranges(text).len() - 1;
  if a == b && breaks(text) == 0 {
    return None;
  }
  let covered = |table: &TableSpan| {
    !range.is_empty() && range.start <= paragraphs[table.first].start && range.end >= paragraphs[table.end - 1].end
  };
  // The tables the range covers in part, at its start and at its end.
  let (part_a, part_b) = (
    in_a.filter(|table| !covered(table)),
    in_b.filter(|table| !covered(table)),
  );
  let flat = || text.replace(['\n', '\r'], " ");
  // What is no cell any more is body text in the blocks the table stands in.
  let plain = |kind: ParagraphKind| {
    if kind.is_cell() {
      kind.with_leaf(ParagraphKind::Body)
    } else {
      kind
    }
  };
  let mut out = String::new();
  let mut left = kinds[..a].to_vec();
  let caret;
  match (part_a, part_b) {
    // Inside one table: the cells from the first to the last stay, with what is typed in the first.
    (Some(first), Some(last)) if first.first == last.first => {
      out.push_str(&flat());
      caret = out.len();
      out.extend(std::iter::repeat_n('\n', b - a));
      left.extend_from_slice(&kinds[a..=b]);
    }
    _ => {
      match part_a {
        // The rest of the table the range starts in stays, cleared.
        Some(table) => {
          out.push_str(&flat());
          caret = out.len();
          out.extend(std::iter::repeat_n('\n', table.end - 1 - a));
          left.extend_from_slice(&kinds[a..table.end]);
        }
        // What is put in is as it is: a table covered whole leaves a paragraph of body text for it.
        None => {
          out.push_str(text);
          caret = out.len();
          let kind = plain(kinds[a]);
          left.push(kind);
          left.extend(std::iter::repeat_n(kind.split_off(), breaks(text)));
        }
      }
      match (part_a, part_b) {
        // The cells of the table the range ends in stay, those before its end cleared.
        (_, Some(table)) => {
          out.extend(std::iter::repeat_n('\n', 1 + b - table.first));
          left.extend_from_slice(&kinds[table.first..=b]);
        }
        // What follows the range is a paragraph of its own after the table: it is not a cell's.
        (Some(table), None) => {
          out.push('\n');
          left.push(kinds.get(table.end).copied().map_or(ParagraphKind::Body, plain));
        }
        (None, None) => {}
      }
    }
  }
  left.extend_from_slice(&kinds[b + 1..]);
  Some(KeptEdit {
    text: out,
    caret,
    kinds: left,
  })
}

/// A change of a table by the cell the caret is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableChange {
  /// A row of empty cells over the caret's row. Over the head, it is the head, and the head a row under it.
  RowAbove,
  /// A row of empty cells under the caret's row.
  RowBelow,
  /// A column of empty cells before the caret's column.
  ColumnBefore,
  /// A column of empty cells after the caret's column.
  ColumnAfter,
  /// The caret's row goes. Without its head, a table's next row is its head; its only row takes the table with it.
  RemoveRow,
  /// The caret's column goes; its only column takes the table with it.
  RemoveColumn,
  /// The table goes, and a paragraph of body text is left for it.
  Remove,
  /// How the text of the caret's column is aligned.
  Align(CellAlign),
}

/// Where a key that moves in a table goes from the cell the caret is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableStep {
  /// The next cell, a row added for it after the last (Tab).
  Next,
  /// The cell before (Shift+Tab).
  Previous,
  /// The cell under, and from the last row the paragraph after the table, made where there is none (Enter).
  Down,
}

/// What a change of a table is made of: the edits of the text (apart from each other, in its order), the kinds of
/// the paragraphs they leave, and the paragraph the caret is put in, where it moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TablePlan {
  pub(crate) edits: Vec<(Range<usize>, String)>,
  pub(crate) kinds: Vec<ParagraphKind>,
  pub(crate) caret: Option<TableCaret>,
}

/// Where the caret is in a table: the row and the column of its cell, from 0, the head the row 0, and how many
/// rows and columns the table has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TablePlace {
  pub row: usize,
  pub column: usize,
  pub rows: usize,
  pub columns: usize,
  /// How the text of the cell's column is aligned.
  pub align: CellAlign,
}

/// Where a change of a table leaves the caret: in a paragraph of the text it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableCaret {
  /// At the start of the paragraph.
  Start(usize),
  /// The paragraph's text selected, the caret at its end: what Tab leaves in the cell it goes to.
  All(usize),
}

fn breaks(count: usize) -> String {
  "\n".repeat(count)
}

/// The cells of a row of `table`, as `kinds` say its head's columns are aligned, in the blocks it stands in.
fn row_of(kinds: &[ParagraphKind], table: &TableSpan, header: bool) -> Vec<ParagraphKind> {
  let home = kinds[table.first];
  (0..table.columns)
    .map(|column| {
      home.with_leaf(ParagraphKind::Cell {
        column: column as u8,
        header,
        align: match kinds.get(table.first + column).map(|kind| kind.leaf()) {
          Some(ParagraphKind::Cell { align, .. }) => align,
          _ => CellAlign::Start,
        },
      })
    })
    .collect()
}

/// Changes what a cell says of itself (its column, whether it is of the head, its alignment), in the blocks it
/// stands in. What is no cell stays what it is.
fn recell(kind: &mut ParagraphKind, change: impl FnOnce(&mut u8, &mut bool, &mut CellAlign)) {
  if let ParagraphKind::Cell {
    mut column,
    mut header,
    mut align,
  } = kind.leaf()
  {
    change(&mut column, &mut header, &mut align);
    *kind = kind.with_leaf(ParagraphKind::Cell { column, header, align });
  }
}

/// What `change` makes of the table the paragraph `paragraph` is a cell of. `None` where it is no cell, and
/// where the table has as many columns as it may ([`ParagraphKind::MAX_COLUMNS`]).
pub(crate) fn change_table(
  kinds: &[ParagraphKind],
  paragraphs: &[Range<usize>],
  paragraph: usize,
  change: TableChange,
) -> Option<TablePlan> {
  if kinds.len() != paragraphs.len() {
    return None;
  }
  let table = table_at(kinds, paragraph)?;
  let (row, column) = table.place(paragraph);
  let (rows, columns) = (table.rows(), table.columns);
  let mut out = kinds.to_vec();
  let mut plan = TablePlan::default();
  // The bytes of the paragraphs `from..to` with a line break beside them: the one after, or before the last's.
  let with_break = |from: usize, to: usize| {
    if to < paragraphs.len() {
      paragraphs[from].start..paragraphs[to].start
    } else {
      paragraphs[from.saturating_sub(1)].end.min(paragraphs[from].start)..paragraphs[to - 1].end
    }
  };
  match change {
    TableChange::RowAbove | TableChange::RowBelow => {
      let over_head = change == TableChange::RowAbove && row == 0;
      // The row the new one stands after: none for a row over the head.
      let after = match change {
        TableChange::RowAbove => row.checked_sub(1),
        _ => Some(row),
      };
      let at = after.map_or(table.first, |after| table.cell(after + 1, 0).min(table.end));
      let byte = match after {
        Some(_) => paragraphs[at - 1].end,
        None => paragraphs[table.first].start,
      };
      plan.edits.push((byte..byte, breaks(columns)));
      if over_head {
        for kind in &mut out[table.first..table.first + columns.min(table.end - table.first)] {
          recell(kind, |_, header, _| *header = false);
        }
      }
      out.splice(at..at, row_of(kinds, &table, over_head));
      plan.caret = Some(TableCaret::Start(at));
    }
    TableChange::ColumnBefore | TableChange::ColumnAfter => {
      if columns >= usize::from(ParagraphKind::MAX_COLUMNS) {
        return None;
      }
      let after = change == TableChange::ColumnAfter;
      for held in 0..rows {
        let cell = table.cell(held, column);
        if cell >= table.end {
          break;
        }
        let byte = if after {
          paragraphs[cell].end
        } else {
          paragraphs[cell].start
        };
        plan.edits.push((byte..byte, breaks(1)));
      }
      // The kinds of the wider table, a row at a time: the cells are counted into its rows again.
      let mut wider = Vec::with_capacity(table.end - table.first + rows);
      for (at, kind) in kinds[table.first..table.end].iter().enumerate() {
        let (held, place) = (at / columns, at % columns);
        let new = kinds[table.first].with_leaf(ParagraphKind::cell(0, held == 0));
        if place == column && !after {
          wider.push(new);
        }
        wider.push(*kind);
        if place == column && after {
          wider.push(new);
        }
      }
      // The cells of the head are numbered again: one at column 0 past the first would start a table.
      for (at, kind) in wider.iter_mut().enumerate() {
        recell(kind, |column, header, _| {
          if *header {
            *column = at.min(usize::from(ParagraphKind::MAX_COLUMNS)) as u8;
          }
        });
      }
      out.splice(table.first..table.end, wider);
      plan.caret = Some(TableCaret::Start(
        table.first + row * (columns + 1) + column + usize::from(after),
      ));
    }
    TableChange::RemoveRow if rows > 1 => {
      let (from, to) = (table.cell(row, 0), table.cell(row + 1, 0).min(table.end));
      plan.edits.push((with_break(from, to), String::new()));
      out.drain(from..to);
      if row == 0 {
        for kind in out.iter_mut().skip(from).take(columns) {
          recell(kind, |_, header, _| *header = true);
        }
      }
      let left = table.end - (to - from);
      plan.caret = Some(TableCaret::Start(
        (table.first + row.min(rows - 2) * columns + column).min(left - 1),
      ));
    }
    TableChange::RemoveColumn if columns > 1 => {
      for held in 0..rows {
        let cell = table.cell(held, column);
        if cell >= table.end {
          break;
        }
        // A row's last cell goes with the break before it, any other with the one after: the row's other cells
        // stay its own.
        let range = if column + 1 < columns && cell + 1 < table.end {
          paragraphs[cell].start..paragraphs[cell + 1].start
        } else {
          paragraphs[cell - 1].end..paragraphs[cell].end
        };
        plan.edits.push((range, String::new()));
      }
      let mut narrower: Vec<ParagraphKind> = kinds[table.first..table.end]
        .iter()
        .enumerate()
        .filter(|(at, _)| at % columns != column)
        .map(|(_, kind)| *kind)
        .collect();
      for (at, kind) in narrower.iter_mut().enumerate() {
        recell(kind, |column, header, _| {
          if *header {
            *column = at as u8;
          }
        });
      }
      out.splice(table.first..table.end, narrower);
      plan.caret = Some(TableCaret::Start(
        table.first + row * (columns - 1) + column.min(columns - 2),
      ));
    }
    TableChange::RemoveRow | TableChange::RemoveColumn | TableChange::Remove => {
      plan.edits.push((
        paragraphs[table.first].start..paragraphs[table.end - 1].end,
        String::new(),
      ));
      out.splice(
        table.first..table.end,
        [kinds[table.first].with_leaf(ParagraphKind::Body)],
      );
      plan.caret = Some(TableCaret::Start(table.first));
    }
    TableChange::Align(align) => {
      for (at, kind) in out[table.first..table.end].iter_mut().enumerate() {
        if at % columns == column {
          recell(kind, |_, _, held| *held = align);
        }
      }
    }
  }
  plan.kinds = out;
  Some(plan)
}

/// What a key that moves in a table does from the cell that is the paragraph `paragraph`: the caret in another
/// cell, and for it a row under the last, or a paragraph after the table. `None` where the paragraph is no cell.
pub(crate) fn step_in_table(
  kinds: &[ParagraphKind],
  paragraphs: &[Range<usize>],
  paragraph: usize,
  step: TableStep,
) -> Option<TablePlan> {
  if kinds.len() != paragraphs.len() {
    return None;
  }
  let table = table_at(kinds, paragraph)?;
  let stay = |caret| {
    Some(TablePlan {
      edits: Vec::new(),
      kinds: kinds.to_vec(),
      caret,
    })
  };
  match step {
    TableStep::Next if paragraph + 1 < table.end => stay(Some(TableCaret::All(paragraph + 1))),
    // Tab in the last cell: a row under it.
    TableStep::Next => change_table(kinds, paragraphs, paragraph, TableChange::RowBelow),
    TableStep::Previous if paragraph > table.first => stay(Some(TableCaret::All(paragraph - 1))),
    TableStep::Previous => stay(None),
    TableStep::Down if paragraph + table.columns < table.end => stay(Some(TableCaret::All(paragraph + table.columns))),
    // Enter in the last row: out of the table, to the paragraph after it.
    TableStep::Down if kinds.get(table.end).is_some_and(|next| !next.is_cell()) => {
      stay(Some(TableCaret::Start(table.end)))
    }
    TableStep::Down => {
      let byte = paragraphs[table.end - 1].end;
      let mut out = kinds.to_vec();
      out.insert(table.end, kinds[table.first].with_leaf(ParagraphKind::Body));
      Some(TablePlan {
        edits: vec![(byte..byte, breaks(1))],
        kinds: out,
        caret: Some(TableCaret::Start(table.end)),
      })
    }
  }
}

/// What puts a table of `rows` rows, its head among them, and `columns` columns at the paragraph `paragraph`: in
/// its place where it is empty body text, and after it otherwise, with a paragraph of body text after the table
/// where the text would end with it. `None` in a cell: a table holds no table.
pub(crate) fn insert_table(
  kinds: &[ParagraphKind],
  paragraphs: &[Range<usize>],
  paragraph: usize,
  rows: usize,
  columns: usize,
) -> Option<TablePlan> {
  if kinds.len() != paragraphs.len() || kinds.get(paragraph)?.is_cell() {
    return None;
  }
  let columns = columns.clamp(1, usize::from(ParagraphKind::MAX_COLUMNS));
  let rows = rows.clamp(1, 512);
  // The table stands in the blocks the paragraph does: in a quote, a table of the quote.
  let home = kinds[paragraph];
  let cells: Vec<ParagraphKind> = (0..rows * columns)
    .map(|at| home.with_leaf(ParagraphKind::cell((at % columns) as u8, at < columns)))
    .collect();
  let empty = paragraphs[paragraph].is_empty() && home.leaf() == ParagraphKind::Body;
  let mut out = kinds.to_vec();
  // The table is the paragraphs from `first`; what the text gains for them, and for the paragraph after.
  let (first, byte, mut added) = if empty {
    out.splice(paragraph..=paragraph, cells.iter().copied());
    (paragraph, paragraphs[paragraph].start, cells.len() - 1)
  } else {
    out.splice(paragraph + 1..paragraph + 1, cells.iter().copied());
    (paragraph + 1, paragraphs[paragraph].end, cells.len())
  };
  if first + cells.len() == out.len() {
    out.push(ParagraphKind::Body);
    added += 1;
  }
  Some(TablePlan {
    edits: vec![(byte..byte, breaks(added))],
    kinds: out,
    caret: Some(TableCaret::Start(first)),
  })
}

#[cfg(test)]
#[path = "../../../tests/input/text_input/table_ops.rs"]
mod tests;
