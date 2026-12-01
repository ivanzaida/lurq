//! A block in a block is paragraphs of a document an editor edits: each says the blocks it stands in beside what
//! it is, and is written back as Markdown writes it.
use super::*;
use crate::components::styled_text::{Container, NoteKind, ParagraphKind};

const ITEM: ParagraphKind = ParagraphKind::bullet();

fn within(inside: &[Container], kind: ParagraphKind) -> ParagraphKind {
  ParagraphKind::within(inside, kind)
}

/// The document a source says, checked to be read whole and written back as a source that reads as it.
fn read(source: &str) -> RichText {
  let document = RichText::from_markdown(source);
  assert!(
    RichText::keeps(source),
    "{source:?} was written back as {:?}",
    document.to_markdown()
  );
  assert!(document.objects.is_empty(), "{:?}", document.paragraphs);
  document
}

#[test]
fn a_paragraph_in_blocks_has_one_form() {
  assert_eq!(within(&[], ITEM), ITEM);
  assert_eq!(within(&[Container::Quote], ParagraphKind::Body), ParagraphKind::Quote);
  assert_eq!(
    within(&[Container::Note(NoteKind::Tip)], ParagraphKind::Body),
    ParagraphKind::Note(NoteKind::Tip)
  );
  assert_eq!(
    within(&[Container::Details], ParagraphKind::Body),
    ParagraphKind::Detail
  );
  // A block round a block: the kind inside says the innermost by itself.
  let nested = within(&[Container::Quote], ParagraphKind::Quote);
  assert_eq!(
    nested,
    within(&[Container::Quote, Container::Quote], ParagraphKind::Body)
  );
  assert_eq!(nested.containers(), [Container::Quote, Container::Quote]);
  assert_eq!(nested.leaf(), ParagraphKind::Body);
  // What is in a kind in blocks is put in them.
  let item = within(&[Container::Quote], within(&[Container::Details], ITEM));
  assert_eq!(item.containers(), [Container::Quote, Container::Details]);
  assert_eq!(item.leaf(), ITEM);
  assert!(item.is_item() && item.is_like(ITEM) && item.is_like(ParagraphKind::Quote));
  // A line goes on its paragraph and says no blocks.
  assert_eq!(
    within(&[Container::Quote], ParagraphKind::line()),
    ParagraphKind::line()
  );
  // The same blocks and the same kind are one value.
  assert_eq!(item, within(&[Container::Quote, Container::Details], ITEM));
}

#[test]
fn a_paragraph_leaves_the_innermost_of_what_it_is_in() {
  let item = within(&[Container::Quote], ParagraphKind::Bullet { depth: 1 });
  assert_eq!(item.outer(), within(&[Container::Quote], ITEM));
  assert_eq!(item.outer().outer(), ParagraphKind::Quote);
  assert_eq!(item.outer().outer().outer(), ParagraphKind::Body);
  assert_eq!(ParagraphKind::Body.outer(), ParagraphKind::Body);
  assert_eq!(ParagraphKind::Summary { open: true }.outer(), ParagraphKind::Body);
  assert_eq!(
    ParagraphKind::Quote.with_leaf(ParagraphKind::Heading(2)),
    within(&[Container::Quote], ParagraphKind::Heading(2))
  );
}

#[test]
fn a_list_in_a_quote_is_items_in_the_quote() {
  let source = "> Before.\n>\n> - one\n> - two\n>   - inner\n>\n> After.";
  let document = read(source);
  assert_eq!(document.text, "Before.\none\ntwo\ninner\nAfter.");
  let quote = [Container::Quote];
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Quote,
      within(&quote, ITEM),
      within(&quote, ITEM),
      within(&quote, ParagraphKind::Bullet { depth: 1 }),
      ParagraphKind::Quote,
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_quote_in_a_quote_and_a_heading_in_one() {
  let source = "> ## Title\n>\n> outer\n>\n> > inner\n>\n> outer again";
  let document = read(source);
  assert_eq!(
    document.paragraphs,
    [
      within(&[Container::Quote], ParagraphKind::Heading(2)),
      ParagraphKind::Quote,
      within(&[Container::Quote], ParagraphKind::Quote),
      ParagraphKind::Quote,
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn code_in_a_note_is_lines_of_code_in_the_note() {
  let source = "> [!TIP]\n> Run:\n>\n> ```sh\n> make\n>\n> make install\n> ```";
  let document = read(source);
  let tip = Container::Note(NoteKind::Tip);
  let code = within(&[tip], ParagraphKind::code(Some("sh")));
  assert_eq!(
    document.paragraphs,
    [ParagraphKind::Note(NoteKind::Tip), code, code, code]
  );
  assert_eq!(document.text, "Run:\nmake\n\nmake install");
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn an_item_holds_more_than_its_first_paragraph() {
  let source = "- one\n\n  more of one\n\n  ```rust\n  fn main() {}\n  ```\n\n- two";
  let document = read(source);
  let held = [Container::Item { depth: 0 }];
  assert_eq!(
    document.paragraphs,
    [
      ITEM,
      within(&held, ParagraphKind::Body),
      within(&held, ParagraphKind::code(Some("rust"))),
      ITEM,
    ]
  );
  assert_eq!(document.text, "one\nmore of one\nfn main() {}\ntwo");
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn an_item_that_starts_with_what_is_no_paragraph_is_an_empty_item_that_holds_it() {
  let source = "- # Title\n\n- ```sh\n  make\n  ```\n\n- last";
  let document = read(source);
  let held = [Container::Item { depth: 0 }];
  assert_eq!(
    document.paragraphs,
    [
      ITEM,
      within(&held, ParagraphKind::Heading(1)),
      ITEM,
      within(&held, ParagraphKind::code(Some("sh"))),
      ITEM,
    ]
  );
  assert_eq!(document.text, "\nTitle\n\nmake\nlast");
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn what_items_hold_stands_at_the_depth_of_each() {
  let source = "1. one\n\n   held by one\n\n2. two\n   - inner\n\n     held by inner\n\n   held by two\n\n3. three";
  let document = read(source);
  let ordered = ParagraphKind::ordered();
  assert_eq!(
    document.paragraphs,
    [
      ordered,
      within(&[Container::Item { depth: 0 }], ParagraphKind::Body),
      ordered,
      ParagraphKind::Bullet { depth: 1 },
      within(&[Container::Item { depth: 1 }], ParagraphKind::Body),
      within(&[Container::Item { depth: 0 }], ParagraphKind::Body),
      ordered,
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_quote_in_an_item_holds_a_list() {
  let source = "- one\n\n  > quoted\n  >\n  > - inner\n  >\n  >   held by inner";
  let document = read(source);
  let quote = [Container::Item { depth: 0 }, Container::Quote];
  assert_eq!(
    document.paragraphs,
    [
      ITEM,
      within(&quote, ParagraphKind::Body),
      within(&quote, ITEM),
      within(
        &[
          Container::Item { depth: 0 },
          Container::Quote,
          Container::Item { depth: 0 }
        ],
        ParagraphKind::Body
      ),
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_footnote_holds_what_follows_its_first_paragraph() {
  let source = "Text[^1].\n\n[^1]: First.\n\n    Second.\n\n    - an item";
  let document = read(source);
  let footnote = [Container::footnote("1").unwrap()];
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Body,
      ParagraphKind::footnote("1"),
      within(&footnote, ParagraphKind::Body),
      within(&footnote, ITEM),
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_table_and_a_details_block_stand_in_a_quote() {
  let source =
    "> | a | b |\n> | --- | --- |\n> | 1 | 2 |\n>\n> <details>\n> <summary>More</summary>\n>\n> Held.\n>\n> </details>";
  let document = read(source);
  let quote = [Container::Quote];
  assert_eq!(
    document.paragraphs,
    [
      within(&quote, ParagraphKind::cell(0, true)),
      within(&quote, ParagraphKind::cell(1, true)),
      within(&quote, ParagraphKind::cell(0, false)),
      within(&quote, ParagraphKind::cell(1, false)),
      within(&quote, ParagraphKind::Summary { open: false }),
      within(&quote, ParagraphKind::Detail),
    ]
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_block_of_math_and_a_block_of_html_are_their_lines() {
  let source = "Before.\n\n$$\nx^2 + y^2\n= z^2\n$$\n\n<div align=\"center\">\n  <b>Kept</b>\n</div>\n\nAfter.";
  let document = read(source);
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Body,
      ParagraphKind::Math,
      ParagraphKind::Math,
      ParagraphKind::Html,
      ParagraphKind::Html,
      ParagraphKind::Html,
      ParagraphKind::Body,
    ]
  );
  assert_eq!(
    document.text,
    "Before.\nx^2 + y^2\n= z^2\n<div align=\"center\">\n  <b>Kept</b>\n</div>\nAfter."
  );
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_paragraph_stands_out_of_a_block_it_cannot_stand_in_there() {
  let held = within(&[Container::Item { depth: 0 }], ParagraphKind::Body);
  let in_details = within(&[Container::Details], ITEM);
  let in_footnote = within(&[Container::footnote("1").unwrap()], ParagraphKind::Body);
  let kinds = RichText::new(
    "a\nb\nc\nd\ne\nf",
    vec![],
    vec![held, ITEM, held, in_details, in_footnote, ParagraphKind::Quote],
  )
  .paragraphs;
  assert_eq!(
    kinds,
    [
      // What an item holds, after no item.
      ParagraphKind::Body,
      ITEM,
      held,
      // An item of a `<details>` block, under no summary; what a footnote holds, after no footnote.
      ITEM,
      ParagraphKind::Body,
      ParagraphKind::Quote,
    ]
  );
}
