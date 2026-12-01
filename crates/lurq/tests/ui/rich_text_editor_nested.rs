//! A block in a block in a rich text editor: a list in a quote, code in a note, what an item holds. Each is text
//! of the editor that is typed in, laid out in the room the blocks round it leave, and the keys leave the
//! innermost of them first.

use lurq::{
  app::{events::MouseButton, theme::PaletteColor},
  components::{Column, Container, NoteKind, ParagraphKind, RichText},
  core::Signal,
  layout::quad::{Quad, QuadContent},
  ui::{RichTextController, RichTextEditor},
};

use super::stage::Stage;

const CONTENT: &str = "editor-content";
const ITEM: ParagraphKind = ParagraphKind::bullet();

fn within(inside: &[Container], kind: ParagraphKind) -> ParagraphKind {
  ParagraphKind::within(inside, kind)
}

/// An editor of a document in a window of 640 by 480, with the focus in it.
struct Page {
  stage: Stage,
  value: Signal<RichText>,
  editor: RichTextController,
}

impl Page {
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

  fn kinds(&self) -> Vec<ParagraphKind> {
    self.value.get().paragraphs
  }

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

  /// Where the caret before the first byte of `word` stands, from the start of the text's box.
  fn point(&mut self, word: &str) -> (f32, f32) {
    let at = self.at(word);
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

  /// The rectangles filled with a color of the palette, in the order they are painted.
  fn filled(&self, color: PaletteColor) -> Vec<Quad> {
    let color = self.stage.app.theme().palette_color(color);
    self
      .stage
      .quads()
      .into_iter()
      .filter(|quad| matches!(&quad.content, QuadContent::Rect { color: fill, .. } if *fill == color))
      .collect()
  }
}

fn near(a: f32, b: f32) -> bool {
  (a - b).abs() < 0.51
}

#[test]
fn a_list_in_a_quote_stands_in_the_quotes_room_under_one_bar() {
  let mut page = Page::new("> Before.\n>\n> - one\n> - two\n>   - inner\n\nAfter.");
  let quote = [Container::Quote];
  assert_eq!(
    page.kinds(),
    [
      ParagraphKind::Quote,
      within(&quote, ITEM),
      within(&quote, ITEM),
      within(&quote, ParagraphKind::Bullet { depth: 1 }),
      ParagraphKind::Body,
    ]
  );
  // The quote's text, its items after their dots, and the item of the list in an item further in.
  let (before, one, two, inner, after) = (
    page.point("Before."),
    page.point("one"),
    page.point("two"),
    page.point("inner"),
    page.point("After."),
  );
  assert!(before.0 > 0.0, "the quote keeps room before its text: {}", before.0);
  assert!(
    one.0 > before.0 + 8.0,
    "an item stands in from the quote's text: {} {}",
    one.0,
    before.0
  );
  assert!(
    near(one.0, two.0) && inner.0 > one.0 + 8.0,
    "{} {} {}",
    one.0,
    two.0,
    inner.0
  );
  assert!(
    near(after.0, 0.0),
    "what follows the quote stands at the start: {}",
    after.0
  );
  // One bar down the start of the quote, past its paragraphs and its list.
  let origin = page.origin();
  let bars: Vec<Quad> = page
    .filled(PaletteColor::Border)
    .into_iter()
    .filter(|bar| near(bar.x, origin.0) && bar.width < 6.0 && bar.height > 20.0)
    .collect();
  assert_eq!(bars.len(), 1, "one bar for the quote");
  let bar = &bars[0];
  assert!(
    bar.y <= origin.1 + before.1 + 1.0 && bar.y + bar.height > origin.1 + inner.1 + 8.0,
    "the bar runs from the quote's first paragraph past its last item: {} + {}, the item at {}",
    bar.y,
    bar.height,
    origin.1 + inner.1
  );
  assert!(bar.y + bar.height <= origin.1 + after.1 + 1.0);
}

#[test]
fn the_keys_leave_the_innermost_block_first() {
  let mut page = Page::new("> - one");
  let item = within(&[Container::Quote], ITEM);
  assert_eq!(page.kinds(), [item]);
  // Enter goes on in the list, in the quote.
  page.put("one", 3);
  page.key("Enter");
  page.type_text("two");
  assert_eq!(page.kinds(), [item, item]);
  assert_eq!(page.markdown(), "> - one\n> - two");
  // In an empty item it ends the list and stays in the quote; in the empty paragraph that leaves, the quote.
  page.key("Enter");
  page.key("Enter");
  assert_eq!(page.kinds(), [item, item, ParagraphKind::Quote]);
  page.type_text("said");
  assert_eq!(page.markdown(), "> - one\n> - two\n>\n> said");
  page.key("Enter");
  page.key("Enter");
  page.type_text("out");
  assert_eq!(page.kinds(), [item, item, ParagraphKind::Quote, ParagraphKind::Body]);
  // Backspace at the start of an item makes it a paragraph of the quote, and again takes it out of the quote.
  page.put("two", 0);
  page.key("Backspace");
  assert_eq!(page.kinds()[1], ParagraphKind::Quote);
  page.key("Backspace");
  assert_eq!(page.kinds()[1], ParagraphKind::Body);
}

#[test]
fn a_mark_typed_in_a_block_makes_a_block_of_it() {
  let mut page = Page::new("> said");
  page.put("said", 0);
  page.type_text("- ");
  assert_eq!(page.kinds(), [within(&[Container::Quote], ITEM)]);
  assert_eq!(page.markdown(), "> - said");
  // A heading in a note, a quote in a quote.
  let mut page = Page::new("> [!NOTE]\n> title\n>\n> words");
  page.put("title", 0);
  page.type_text("## ");
  page.put("words", 0);
  page.type_text("> ");
  let note = Container::Note(NoteKind::Note);
  assert_eq!(
    page.kinds(),
    [
      within(&[note], ParagraphKind::Heading(2)),
      within(&[note], ParagraphKind::Quote)
    ]
  );
  assert_eq!(page.markdown(), "> [!NOTE]\n> ## title\n>\n> > words");
}

#[test]
fn a_tool_of_a_list_makes_items_in_the_block_the_paragraphs_stand_in() {
  let mut page = Page::new("> one\n>\n> two");
  let all = page.text().len();
  assert!(page.editor.select(0, all));
  page.stage.pass();
  assert!(page.editor.toggle_paragraphs(ITEM));
  let item = within(&[Container::Quote], ITEM);
  assert_eq!(page.kinds(), [item, item]);
  assert_eq!(page.markdown(), "> - one\n> - two");
  // Again, they are paragraphs of the quote.
  assert!(page.editor.toggle_paragraphs(ITEM));
  assert_eq!(page.kinds(), [ParagraphKind::Quote, ParagraphKind::Quote]);
  // The quote's own tool takes them out of it.
  assert!(page.editor.toggle_paragraphs(ParagraphKind::Quote));
  assert_eq!(page.kinds(), [ParagraphKind::Body, ParagraphKind::Body]);
}

#[test]
fn code_in_a_note_is_drawn_inside_the_notes_fill() {
  let mut page = Page::new("> [!TIP]\n> Run:\n>\n> ```sh\n> make\n> ```\n\nAfter.");
  let tip = Container::Note(NoteKind::Tip);
  assert_eq!(
    page.kinds(),
    [
      ParagraphKind::Note(NoteKind::Tip),
      within(&[tip], ParagraphKind::code(Some("sh"))),
      ParagraphKind::Body
    ]
  );
  let origin = page.origin();
  let fills = page.filled(PaletteColor::SuccessMuted);
  let fill = fills.first().expect("the note's fill");
  let (run, make, after) = (page.point("Run:"), page.point("make"), page.point("After."));
  // The line of code stands under the note's text, in from it, and inside the note's fill.
  assert!(make.1 > run.1 + 16.0 && make.0 >= run.0, "{make:?} {run:?}");
  assert!(
    origin.1 + make.1 > fill.y && origin.1 + make.1 + 14.0 < fill.y + fill.height,
    "the code is in the note: {} in {} + {}",
    origin.1 + make.1,
    fill.y,
    fill.height
  );
  assert!(origin.1 + after.1 >= fill.y + fill.height);
  // Typed in, it is still code in the note.
  page.put("make", 4);
  page.key("Enter");
  page.type_text("make install");
  assert_eq!(
    page.markdown(),
    "> [!TIP]\n> Run:\n>\n> ```sh\n> make\n> make install\n> ```\n\nAfter."
  );
}

#[test]
fn what_an_item_holds_starts_where_its_text_does() {
  let mut page = Page::new("1. one\n\n   held by one\n\n2. two\n\nAfter.");
  let held = within(&[Container::Item { depth: 0 }], ParagraphKind::Body);
  assert_eq!(
    page.kinds(),
    [
      ParagraphKind::ordered(),
      held,
      ParagraphKind::ordered(),
      ParagraphKind::Body
    ]
  );
  let (one, under, two) = (page.point("one"), page.point("held by one"), page.point("two"));
  assert!(near(one.0, under.0), "{} {}", one.0, under.0);
  assert!(under.1 > one.1 + 16.0 && two.1 > under.1 + 16.0);
  assert!(near(one.0, two.0));
  // Typed in and gone on with Enter, it is still what the item holds; an empty paragraph of it leaves the item.
  page.put("held by one", 11);
  page.key("Enter");
  page.type_text("more");
  assert_eq!(page.kinds()[1..3], [held, held]);
  assert_eq!(
    page.markdown(),
    "1. one\n\n   held by one\n\n   more\n\n2. two\n\nAfter."
  );
}

#[test]
fn a_table_in_a_quote_is_edited_in_the_quote() {
  let mut page = Page::new("> | a | b |\n> | --- | --- |\n> | 1 | 2 |");
  page.put("1", 0);
  let place = page.editor.caret_cell().expect("the caret is in a cell");
  assert_eq!((place.row, place.column, place.rows, place.columns), (1, 0, 2, 2));
  // The cells stand in the quote's room, beside each other.
  let (a, b) = (page.point("a"), page.point("b"));
  assert!(a.0 > 0.0 && b.0 > a.0 + 40.0 && near(a.1, b.1), "{a:?} {b:?}");
  // Tab in the last cell adds a row, of the quote's table.
  page.put("2", 1);
  page.key("Tab");
  page.type_text("3");
  assert_eq!(page.markdown(), "> | a | b |\n> | --- | --- |\n> | 1 | 2 |\n> | 3 |  |");
  assert!(
    page
      .kinds()
      .iter()
      .all(|kind| kind.is_cell() && kind.containers() == [Container::Quote])
  );
}

#[test]
fn a_details_block_that_is_read_folds_the_list_it_holds() {
  let source = "<details>\n<summary>Steps</summary>\n\n- one\n- two\n\n</details>\n\nAfter.";
  let mut page = Page::with(source, |editor| editor.read_only(true));
  let origin = page.origin();
  let (summary, after) = (page.point("Steps"), page.point("After."));
  assert!(
    after.1 < summary.1 + 60.0,
    "what the block holds takes no room: {} after {}",
    after.1,
    summary.1
  );
  page.stage.presses_at(std::time::Duration::from_secs(1));
  page.click(origin.0 + 12.0 + 8.0, origin.1 + summary.1 + 9.0);
  let (one, opened) = (page.point("one"), page.point("After."));
  assert!(
    one.1 > summary.1 + 16.0 && opened.1 > after.1 + 40.0,
    "{one:?} {opened:?}"
  );
}
