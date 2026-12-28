//! A table in a rich text editor: its cells stand beside each other and are typed in, the keys go through them,
//! and whatever is done the table stays a table.

use lurq::{
  app::events::MouseButton,
  components::{CellAlign, Column, ParagraphKind, RichText, TableChange, TablePlace},
  core::Signal,
  layout::quad::QuadContent,
  ui::{RichTextController, RichTextEditor},
};

use super::stage::Stage;

const CONTENT: &str = "editor-content";

/// A paragraph, a table of a head and two rows, a paragraph.
const DOCUMENT: &str = "Before.\n\n| Name | Role |\n|---|---|\n| Ada | Engineer |\n| Grace | Admiral |\n\nAfter.";

/// An editor of a document in a window of 640 by 480, with the focus in it.
struct Sheet {
  stage: Stage,
  value: Signal<RichText>,
  editor: RichTextController,
}

impl Sheet {
  fn new(markdown: &str) -> Self {
    Self::with(markdown, |editor| editor)
  }

  fn with(markdown: &str, adjust: impl Fn(RichTextEditor) -> RichTextEditor + Send + Sync + 'static) -> Self {
    let value = Signal::new(RichText::from_markdown(markdown));
    let editor = RichTextController::new();
    let (held, handle) = (value.clone(), editor.clone());
    let mut stage = Stage::first_frame_in(lurq::app::App::new(), 640.0, 480.0, move |ctx| {
      let editor = RichTextEditor::new(held.clone())
        .id("editor")
        .controller(&handle)
        .toolbar(false)
        .footer(false);
      Column::new().size(640.0, 480.0).child(adjust(editor).mount(ctx)).into()
    });
    stage.pass();
    stage.tree.get_element_by_id_mut(CONTENT).unwrap().focus();
    stage.pass();
    Self { stage, value, editor }
  }

  fn text(&self) -> String {
    self.value.get().text
  }

  fn markdown(&self) -> String {
    self.value.get().to_markdown()
  }

  /// The paragraphs of the document, as text.
  fn paragraphs(&self) -> Vec<String> {
    self.text().split('\n').map(str::to_owned).collect()
  }

  /// How many of the document's paragraphs are cells.
  fn cell_count(&self) -> usize {
    self.value.get().paragraphs.iter().filter(|kind| kind.is_cell()).count()
  }

  /// Where `word` starts in the text.
  fn at(&self, word: &str) -> usize {
    self
      .text()
      .find(word)
      .unwrap_or_else(|| panic!("{word:?} is in the text"))
  }

  /// Puts the caret `into` bytes into `word`.
  fn put(&mut self, word: &str, into: usize) {
    let at = self.at(word) + into;
    assert!(self.editor.select(at, at));
    self.stage.pass();
  }

  /// The caret and the anchor of the selection.
  fn selection(&self) -> (usize, Option<usize>) {
    let selection = self.editor.input().selection().unwrap();
    (selection.caret, selection.anchor)
  }

  /// The word the caret is in or beside, whatever is selected.
  fn caret_in(&self, word: &str) -> bool {
    let (caret, at) = (self.selection().0, self.at(word));
    (at..=at + word.len()).contains(&caret)
  }

  fn type_text(&mut self, text: &str) {
    for character in text.chars() {
      let key = character.to_string();
      self.stage.tree.key_down(key.clone(), "Key".into(), false, false, false);
      self.stage.tree.key_up(key, "Key".into(), false, false, false);
    }
    self.stage.pass();
  }

  fn key(&mut self, key: &str) {
    self.stage.key(key);
  }

  fn shift_key(&mut self, key: &str) {
    self.stage.tree.key_down(key.into(), key.into(), true, false, false);
    self.stage.tree.key_up(key.into(), key.into(), true, false, false);
    self.stage.pass();
  }

  /// The boxes of the cells, in the order of the text: x, y, width and height from the start of the text's box.
  fn cells(&self) -> Vec<(f32, f32, f32, f32)> {
    self
      .stage
      .quads()
      .into_iter()
      .find_map(|quad| match &quad.content {
        QuadContent::DecoratedInput { layout, .. } => Some(
          layout
            .cells()
            .iter()
            .map(|cell| (cell.x, cell.y, cell.width, cell.height))
            .collect(),
        ),
        _ => None,
      })
      .expect("the editor's text is drawn")
  }

  /// Where the caret before the byte `at` stands, from the start of the text's box.
  fn point(&mut self, at: usize) -> (f32, f32) {
    let caret = self.editor.input().caret_point(at).unwrap();
    (caret.x, caret.y)
  }

  /// Where the text's box starts in the window: the content's box inside its padding of 18 by 16.
  fn origin(&mut self) -> (f32, f32) {
    let (left, top, ..) = self.stage.bounds(CONTENT);
    (left + 18.0, top + 16.0)
  }

  fn click(&mut self, x: f32, y: f32) {
    self.stage.tree.mouse_move(x, y);
    self
      .stage
      .tree
      .mouse_down_with_meta(x, y, MouseButton::Left, false, false, false, false);
    self
      .stage
      .tree
      .mouse_up_with_meta(x, y, MouseButton::Left, false, false, false, false);
    self.stage.pass();
  }
}

fn near(a: f32, b: f32) -> bool {
  (a - b).abs() < 0.51
}

#[test]
fn the_cells_of_a_row_stand_beside_each_other_in_columns_of_one_width() {
  let mut sheet = Sheet::new(DOCUMENT);
  assert_eq!(
    sheet.paragraphs(),
    [
      "Before.", "Name", "Role", "Ada", "Engineer", "Grace", "Admiral", "After."
    ]
  );
  let cells = sheet.cells();
  assert_eq!(cells.len(), 6);
  let (_, _, content, _) = sheet.stage.bounds(CONTENT);
  for row in cells.chunks(2) {
    let (first, second) = (row[0], row[1]);
    assert!(near(first.0, 0.0), "a row starts where the text does: {first:?}");
    assert!(
      near(second.0, first.2),
      "the second cell stands after the first: {row:?}"
    );
    assert!(near(first.1, second.1) && near(first.3, second.3), "one row: {row:?}");
    assert!(near(first.2, second.2), "columns of one width: {row:?}");
    assert!(
      near(first.2 * 2.0, content - 36.0),
      "the table fills the text's width: {row:?}"
    );
  }
  for (over, under) in [(cells[0], cells[2]), (cells[2], cells[4])] {
    assert!(
      near(under.1, over.1 + over.3),
      "a row stands under the row before: {over:?} {under:?}"
    );
  }
  // The text of a cell is in its cell, and what follows the table under it.
  for (word, cell) in [("Name", 0), ("Role", 1), ("Engineer", 3), ("Grace", 4)] {
    let at = sheet.at(word);
    let (x, y) = sheet.point(at);
    let (left, top, width, height) = cells[cell];
    assert!(
      x > left && x < left + width,
      "{word} is across its cell: {x} in {left}+{width}"
    );
    assert!(
      y >= top && y < top + height,
      "{word} is down its cell: {y} in {top}+{height}"
    );
  }
  let (table, after) = (cells[5].1 + cells[5].3, sheet.at("After."));
  assert!(sheet.point(after).1 >= table, "the paragraph after is under the table");
  let before = sheet.point(0).1;
  assert!(before < cells[0].1, "the paragraph before is over the table");
}

#[test]
fn a_table_no_one_changed_is_written_as_it_was_and_a_cell_is_typed_in() {
  let mut sheet = Sheet::new(DOCUMENT);
  assert_eq!(sheet.markdown(), DOCUMENT);
  sheet.put("Ada", 3);
  sheet.type_text("!");
  assert_eq!(sheet.paragraphs()[3], "Ada!");
  assert_eq!(sheet.cell_count(), 6);
  assert!(sheet.markdown().contains("| Ada! | Engineer |"), "{}", sheet.markdown());
  // The cells did not move for it.
  let cells = sheet.cells();
  assert!(near(cells[3].0, cells[2].2));
}

#[test]
fn tab_goes_to_the_next_cell_and_adds_a_row_after_the_last() {
  let mut sheet = Sheet::new(DOCUMENT);
  sheet.put("Ada", 1);
  sheet.key("Tab");
  let role = sheet.at("Engineer");
  assert_eq!(
    sheet.selection(),
    (role + 8, Some(role)),
    "the next cell, its text selected"
  );
  sheet.key("Tab");
  assert!(sheet.caret_in("Grace"));
  sheet.shift_key("Tab");
  assert!(sheet.caret_in("Engineer"));
  // What is typed takes the place of the cell's text.
  sheet.type_text("Pilot");
  assert_eq!(sheet.paragraphs()[4], "Pilot");

  sheet.put("Admiral", 0);
  sheet.key("Tab");
  assert_eq!(sheet.cell_count(), 8, "a row after the last");
  sheet.type_text("Linus");
  sheet.key("Tab");
  sheet.type_text("Hacker");
  assert_eq!(
    sheet.paragraphs(),
    [
      "Before.", "Name", "Role", "Ada", "Pilot", "Grace", "Admiral", "Linus", "Hacker", "After."
    ]
  );
  assert!(
    sheet.markdown().ends_with("| Linus | Hacker |\n\nAfter."),
    "{}",
    sheet.markdown()
  );
  // The focus stayed in the editor through all of it.
  assert_eq!(
    sheet.stage.tree.focused_element().and_then(|element| element.id()),
    Some(CONTENT)
  );
}

#[test]
fn enter_goes_down_the_column_and_out_of_the_last_row() {
  let mut sheet = Sheet::new(DOCUMENT);
  let before = sheet.text();
  sheet.put("Role", 2);
  sheet.key("Enter");
  assert!(sheet.caret_in("Engineer"));
  sheet.key("Enter");
  assert!(sheet.caret_in("Admiral"));
  sheet.key("Enter");
  assert_eq!(sheet.selection(), (sheet.at("After."), None), "out of the table");
  assert_eq!(sheet.text(), before, "no key broke a line");
  // Shift+Enter breaks none in a cell either.
  sheet.put("Ada", 1);
  sheet.shift_key("Enter");
  assert_eq!(sheet.text(), before);

  // A table that ends the document: Enter in its last row makes the paragraph after it.
  let mut last = Sheet::new("| A |\n|---|\n| 1 |");
  last.put("1", 1);
  last.key("Enter");
  last.type_text("x");
  assert_eq!(last.paragraphs(), ["A", "1", "x"]);
  assert_eq!(last.cell_count(), 2);
}

#[test]
fn the_break_between_two_cells_is_not_removed_or_typed() {
  let mut sheet = Sheet::new(DOCUMENT);
  let before = sheet.text();
  sheet.put("Engineer", 0);
  sheet.key("Backspace");
  assert_eq!(sheet.text(), before);
  assert_eq!(
    sheet.selection(),
    (sheet.at("Ada") + 3, None),
    "the caret is at the end of the cell before"
  );
  sheet.key("Delete");
  assert_eq!(sheet.text(), before);
  // Nor the break before the table and the one after it.
  sheet.put("Name", 0);
  sheet.key("Backspace");
  sheet.put("After.", 0);
  sheet.key("Backspace");
  assert_eq!(sheet.text(), before);
  assert_eq!(sheet.cell_count(), 6);
  // In a cell Backspace removes a character, as anywhere.
  sheet.put("Ada", 3);
  sheet.key("Backspace");
  assert_eq!(sheet.paragraphs()[3], "Ad");
}

#[test]
fn a_deletion_of_a_word_stays_in_the_cell() {
  let word = |sheet: &mut Sheet, key: &str| {
    crate::support::word_key(&mut sheet.stage.tree, key, false);
    sheet.stage.pass();
  };
  let mut sheet = Sheet::new(DOCUMENT);
  let before = sheet.text();
  // At the edge of a cell it does what Backspace and Delete do: the word of the cell beside it stays.
  sheet.put("Engineer", 0);
  word(&mut sheet, "Backspace");
  assert_eq!(sheet.selection(), (sheet.at("Ada") + 3, None));
  word(&mut sheet, "Delete");
  for (edge, into, key) in [
    ("Name", 0, "Backspace"),
    ("After.", 0, "Backspace"),
    ("Before.", 7, "Delete"),
    ("Admiral", 7, "Delete"),
  ] {
    sheet.put(edge, into);
    word(&mut sheet, key);
    assert_eq!(sheet.text(), before, "{key} at {edge}");
  }
  // In a cell the word goes, and no more than it.
  sheet.put("Engineer", 8);
  word(&mut sheet, "Backspace");
  sheet.put("Grace", 0);
  word(&mut sheet, "Delete");
  assert_eq!(
    sheet.paragraphs(),
    ["Before.", "Name", "Role", "Ada", "", "", "Admiral", "After."]
  );
  assert_eq!(sheet.cell_count(), 6);
  // Nor does it go over cells that are empty.
  sheet.put("Admiral", 0);
  word(&mut sheet, "Backspace");
  word(&mut sheet, "Backspace");
  assert_eq!(sheet.paragraphs()[3], "Ada");
  sheet.stage.shortcut("z");
  sheet.stage.shortcut("z");
  assert_eq!(sheet.markdown(), DOCUMENT, "each word a step of the undo");
}

#[test]
fn a_selection_through_cells_clears_them_and_a_table_covered_whole_goes() {
  let mut sheet = Sheet::new(DOCUMENT);
  let (from, to) = (sheet.at("Ada") + 1, sheet.at("Admiral") + 2);
  assert!(sheet.editor.select(from, to));
  sheet.stage.pass();
  sheet.key("Backspace");
  assert_eq!(
    sheet.paragraphs(),
    ["Before.", "Name", "Role", "A", "", "", "miral", "After."]
  );
  assert_eq!(sheet.cell_count(), 6);
  assert_eq!(sheet.selection(), (sheet.at("A\n") + 1, None));
  sheet.stage.shortcut("z");
  assert_eq!(sheet.markdown(), DOCUMENT, "one step of the undo");

  // From the table's first byte to its last, typed over: a paragraph in its place.
  let (from, to) = (sheet.at("Name"), sheet.at("Admiral") + 7);
  assert!(sheet.editor.select(from, to));
  sheet.stage.pass();
  sheet.type_text("x");
  assert_eq!(sheet.paragraphs(), ["Before.", "x", "After."]);
  assert_eq!(sheet.cell_count(), 0);
}

#[test]
fn a_press_in_a_cell_puts_the_caret_in_it_and_the_arrows_stay_in_the_column() {
  let mut sheet = Sheet::new(DOCUMENT);
  let (cells, origin) = (sheet.cells(), sheet.origin());
  // The far end of the cell that holds `Engineer`, under its text: the caret is at the end of the word.
  let (left, top, width, height) = cells[3];
  sheet.click(origin.0 + left + width - 4.0, origin.1 + top + height - 2.0);
  assert_eq!(sheet.selection(), (sheet.at("Engineer") + 8, None));
  // The near end of the cell under it.
  let (left, top, _, height) = cells[5];
  sheet.click(origin.0 + left + 2.0, origin.1 + top + height / 2.0);
  assert_eq!(sheet.selection(), (sheet.at("Admiral"), None));

  sheet.put("Role", 1);
  sheet.key("ArrowDown");
  assert!(sheet.caret_in("Engineer"), "{:?}", sheet.selection());
  sheet.key("ArrowDown");
  assert!(sheet.caret_in("Admiral"), "{:?}", sheet.selection());
  sheet.key("ArrowUp");
  assert!(sheet.caret_in("Engineer"), "{:?}", sheet.selection());
  sheet.key("ArrowUp");
  sheet.key("ArrowUp");
  assert!(sheet.caret_in("Before."), "{:?}", sheet.selection());
  // Down from over the table into its first column, and out under it.
  sheet.put("Before.", 1);
  for word in ["Name", "Ada", "Grace", "After."] {
    sheet.key("ArrowDown");
    assert!(sheet.caret_in(word), "{word}: {:?}", sheet.selection());
  }
}

#[test]
fn the_editor_puts_a_table_in_and_changes_it() {
  let mut sheet = Sheet::new("");
  assert!(sheet.editor.insert_table(2, 3));
  sheet.stage.pass();
  assert_eq!(sheet.cell_count(), 6);
  assert_eq!(sheet.cells().len(), 6);
  let place = |row, column, rows, columns| {
    Some(TablePlace {
      row,
      column,
      rows,
      columns,
      align: CellAlign::Start,
    })
  };
  assert_eq!(sheet.editor.caret_cell(), place(0, 0, 2, 3));
  assert!(!sheet.editor.insert_table(2, 2), "a table holds no table");
  sheet.type_text("a");
  sheet.key("Tab");
  sheet.type_text("b");
  assert!(sheet.editor.change_table(TableChange::ColumnAfter));
  sheet.stage.pass();
  assert_eq!(sheet.editor.caret_cell(), place(0, 2, 2, 4));
  sheet.type_text("c");
  assert!(sheet.editor.change_table(TableChange::RowBelow));
  sheet.stage.pass();
  sheet.type_text("d");
  assert_eq!(sheet.editor.caret_cell(), place(1, 0, 3, 4));
  assert_eq!(sheet.cells().len(), 12);
  assert!(sheet.editor.change_table(TableChange::Align(CellAlign::Center)));
  assert!(sheet.editor.change_table(TableChange::RemoveColumn));
  sheet.stage.pass();
  assert_eq!(sheet.cell_count(), 9);
  assert_eq!(sheet.paragraphs()[..4], ["b", "c", "", ""]);
  assert!(sheet.editor.change_table(TableChange::Remove));
  sheet.stage.pass();
  assert_eq!((sheet.cell_count(), sheet.editor.caret_cell()), (0, None));
  // Each was a step of the undo.
  sheet.stage.shortcut("z");
  assert_eq!(sheet.cell_count(), 9);
  // The style of a paragraph is no cell's to take: the table stays one.
  sheet.put("b", 0);
  assert!(!sheet.editor.set_paragraphs(ParagraphKind::Heading(1)));
  assert!(!sheet.editor.insert_divider());
  assert_eq!(sheet.cell_count(), 9);
}

#[test]
fn a_table_pasted_into_a_line_stands_in_paragraphs_of_its_own() {
  let mut sheet = Sheet::new("Before and after.");
  sheet.put("and", 0);
  let table = RichText::from_markdown("| A | B |\n|---|---|\n| 1 | 2 |");
  assert!(sheet.editor.input().replace_selection_rich(&table).unwrap());
  sheet.stage.pass();
  assert_eq!(sheet.paragraphs(), ["Before ", "A", "B", "1", "2", "and after."]);
  assert_eq!(sheet.cell_count(), 4);
  assert_eq!(sheet.cells().len(), 4);
  // Into a cell it is that cell's text: a table holds no table.
  sheet.put("1", 1);
  assert!(sheet.editor.input().replace_selection_rich(&table).unwrap());
  sheet.stage.pass();
  assert_eq!(sheet.cell_count(), 4);
  assert_eq!(sheet.paragraphs()[3], "1 A B 1 2");
}

#[test]
fn a_table_has_its_edge_and_its_columns_are_aligned() {
  let mut sheet = Sheet::new("| Left | Right |\n|:--|--:|\n| a | b |");
  let (cells, origin) = (sheet.cells(), sheet.origin());
  let table = (cells[0].2 * 2.0, cells[0].3 + cells[2].3);
  let edged = sheet.stage.quads().into_iter().any(|quad| {
    quad.border.is_some()
      && near(quad.x, origin.0)
      && near(quad.y, origin.1)
      && near(quad.width, table.0)
      && near(quad.height, table.1)
  });
  assert!(edged, "an edge round the table");
  // Text aligned to the end of its column ends where the cell's room does, 12 before its edge.
  let at = sheet.at("b");
  let (x, _) = sheet.point(at + 1);
  let (left, _, width, _) = cells[3];
  assert!(near(x, left + width - 12.0), "{x} at the end of {left}+{width}");
  let (x, _) = sheet.point(sheet.at("a"));
  assert!(near(x, 12.0), "{x} at the start of the first column");
}

#[test]
fn a_document_that_is_read_draws_its_table_the_same() {
  let mut edited = Sheet::new(DOCUMENT);
  let mut read = Sheet::with(DOCUMENT, |editor| editor.read_only(true));
  assert_eq!(edited.cells(), read.cells());
  let at = edited.at("Admiral");
  assert_eq!(edited.point(at), read.point(at));
  // And takes no key.
  read.put("Ada", 1);
  read.key("Tab");
  read.type_text("x");
  assert_eq!(read.markdown(), DOCUMENT);
}
