//! A note, a `<details>` block and a footnote are paragraphs of a document an editor edits, each written back as
//! Markdown writes it.
use super::*;
use crate::components::styled_text::{NoteKind, ParagraphKind};

const SUMMARY: ParagraphKind = ParagraphKind::Summary { open: false };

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

/// Whether nothing of the document is a block kept as it is written.
fn all_read(document: &RichText) -> bool {
  document.objects.is_empty()
}

#[test]
fn a_note_is_its_paragraphs_under_the_line_that_says_its_sort() {
  let source = "Before.\n\n> [!WARNING]\n> Restart **both** after a change.\n>\n> Then check the logs.\n\nAfter.";
  let document = read(source);
  assert_eq!(
    document.text,
    "Before.\nRestart both after a change.\nThen check the logs.\nAfter."
  );
  let warning = ParagraphKind::Note(NoteKind::Warning);
  assert_eq!(
    document.paragraphs,
    [ParagraphKind::Body, warning, warning, ParagraphKind::Body]
  );
  assert!(all_read(&document));
  assert_eq!(document.to_markdown(), source);
  // Each sort by its word, in any case.
  for sort in NoteKind::ALL {
    let source = format!("> [!{}]\n> Words.", sort.word());
    assert_eq!(read(&source).paragraphs, [ParagraphKind::Note(sort)]);
    assert_eq!(read(&source).to_markdown(), source);
    assert_eq!(NoteKind::of_word(&sort.word().to_lowercase()), Some(sort));
  }
}

#[test]
fn two_notes_of_two_sorts_stay_two_and_a_quote_stays_a_quote() {
  let source = "> [!NOTE]\n> One.\n\n> [!TIP]\n> Two.\n\n> A quote.";
  let document = read(source);
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Note(NoteKind::Note),
      ParagraphKind::Note(NoteKind::Tip),
      ParagraphKind::Quote
    ]
  );
  assert_eq!(document.to_markdown(), source);
  // Two of one sort one after the other would be written as one: the first is kept as it is written.
  let twice = read("> [!NOTE]\n> One.\n\n> [!NOTE]\n> Two.");
  assert_eq!(twice.to_markdown(), "> [!NOTE]\n> One.\n\n> [!NOTE]\n> Two.");
}

#[test]
fn a_note_made_in_an_editor_is_written_and_read_back() {
  let caution = ParagraphKind::Note(NoteKind::Caution);
  let made = RichText::new("Hot.\nVery.", vec![], vec![caution, caution]);
  assert_eq!(made.to_markdown(), "> [!CAUTION]\n> Hot.\n>\n> Very.");
  assert_eq!(RichText::from_markdown(&made.to_markdown()), made);
  // A line break in a note goes on in the note.
  let broken = RichText::new("Hot.\nVery.", vec![], vec![caution, ParagraphKind::line()]);
  assert_eq!(broken.to_markdown(), "> [!CAUTION]\n> Hot.\\\n> Very.");
  assert_eq!(RichText::from_markdown(&broken.to_markdown()), broken);
}

#[test]
fn a_details_block_is_its_summary_and_what_it_holds() {
  let source =
    "Before.\n\n<details>\n<summary>How it works</summary>\n\nFirst, *this*.\n\nThen that.\n\n</details>\n\nAfter.";
  let document = read(source);
  assert_eq!(document.text, "Before.\nHow it works\nFirst, this.\nThen that.\nAfter.");
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Body,
      SUMMARY,
      ParagraphKind::Detail,
      ParagraphKind::Detail,
      ParagraphKind::Body
    ]
  );
  assert!(all_read(&document));
  assert_eq!(document.to_markdown(), source);
  // One that is open to begin with, and one that ends the document.
  let open = read("<details open>\n<summary>Open</summary>\n\nShown.\n\n</details>");
  assert_eq!(
    open.paragraphs,
    [ParagraphKind::Summary { open: true }, ParagraphKind::Detail]
  );
  assert_eq!(
    open.to_markdown(),
    "<details open>\n<summary>Open</summary>\n\nShown.\n\n</details>"
  );
}

#[test]
fn a_summary_is_plain_text_and_two_blocks_stay_two() {
  let made = RichText::new(
    "a < b & c\nBody.\nNext\nMore.",
    vec![],
    vec![SUMMARY, ParagraphKind::Detail, SUMMARY, ParagraphKind::Detail],
  );
  let written = made.to_markdown();
  assert_eq!(
    written,
    "<details>\n<summary>a &lt; b &amp; c</summary>\n\nBody.\n\n</details>\n\n<details>\n<summary>Next</summary>\n\nMore.\n\n</details>"
  );
  assert_eq!(RichText::from_markdown(&written), made);
}

#[test]
fn what_a_block_holds_stands_under_a_summary_or_is_body_text() {
  let kinds = RichText::new(
    "a\nb\nc\nd\ne",
    vec![],
    vec![
      ParagraphKind::Detail,
      SUMMARY,
      ParagraphKind::Detail,
      ParagraphKind::Body,
      ParagraphKind::Detail,
    ],
  )
  .paragraphs;
  assert_eq!(
    kinds,
    [
      ParagraphKind::Body,
      SUMMARY,
      ParagraphKind::Detail,
      ParagraphKind::Body,
      ParagraphKind::Body
    ]
  );
}

#[test]
fn a_block_that_holds_more_than_paragraphs_is_read_too() {
  use crate::components::styled_text::Container;
  let source = "<details>\n<summary>Steps</summary>\n\n- one\n- two\n\n</details>";
  let document = read(source);
  assert!(all_read(&document), "{:?}", document.paragraphs);
  let item = ParagraphKind::within(&[Container::Details], ParagraphKind::bullet());
  assert_eq!(document.paragraphs, [SUMMARY, item, item]);
  assert_eq!(document.to_markdown(), source);
  let note = "> [!NOTE]\n> Words.\n>\n> - an item";
  let document = read(note);
  assert!(all_read(&document), "{:?}", document.paragraphs);
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Note(NoteKind::Note),
      ParagraphKind::within(&[Container::Note(NoteKind::Note)], ParagraphKind::bullet())
    ]
  );
  assert_eq!(document.to_markdown(), note);
}

#[test]
fn a_footnote_is_a_paragraph_that_has_its_label() {
  let source = "Water boils at 100 degrees[^1], lower in the hills[^hills].\n\n[^1]: At sea level.\n\n[^hills]: About **93** at 2000 m.";
  let document = read(source);
  assert_eq!(
    document.paragraphs,
    [
      ParagraphKind::Body,
      ParagraphKind::footnote("1"),
      ParagraphKind::footnote("hills")
    ]
  );
  assert_eq!(
    document.text,
    "Water boils at 100 degrees[^1], lower in the hills[^hills].\nAt sea level.\nAbout 93 at 2000 m."
  );
  assert!(all_read(&document));
  assert_eq!(document.to_markdown(), source);
  // A label Markdown reads no footnote of makes body text.
  assert_eq!(ParagraphKind::footnote("two words"), ParagraphKind::Body);
  assert_eq!(ParagraphKind::footnote(""), ParagraphKind::Body);
}
