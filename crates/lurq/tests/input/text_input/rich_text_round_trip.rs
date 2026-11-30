//! A stored document opened in an editor and saved with no change says what it said: each case of issue #280 is
//! read back as the same document, and what the editor can hold stays text it edits.
use super::*;
use crate::components::styled_text::{CodeForm, ParagraphKind::*, SpanStyle, TextMark};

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

/// Whether the document holds `source` as a block it keeps as it is written.
fn kept_as_written(document: &RichText, source: &str) -> bool {
  document
    .objects
    .iter()
    .any(|object| object.kind == InlineObjectKind::Markdown && &*object.source == source)
}

#[test]
fn each_case_of_the_issue_is_read_back_as_written() {
  for source in [
    "one line  \nhard break",
    "a <span>word</span> here",
    "<details>\n<summary>More</summary>\n\nHidden text\n\n</details>",
    "Text[^1].\n\n[^1]: The note.",
    "> [!WARNING]\n> Careful here.",
    "$$\nx^2\n$$",
    "the $x^2$ term",
    "press <kbd>Ctrl</kbd> now",
    "5. five\n6. six",
    "- one\n  - inner\n- two",
    "- one\n  1. inner\n- two",
    "- one\n\n  more of one\n- two",
    "[a](https://x.y \"Title\")",
    "![alt](a.png \"T\")",
    "- # head",
    "> - one\n> - two",
    "> ```\n> x\n> ```",
    "> before\n>\n> | a | b |\n> | - | - |\n> | 1 | 2 |",
    "- item\n\n  | a | b |\n  | - | - |\n  | 1 | 2 |",
    "one<br>two",
    "- [ ] a\n  - [ ] b",
  ] {
    read(source);
  }
}

#[test]
fn what_already_read_back_still_does_and_stays_text() {
  for source in [
    "# Title\n\nSetext\n======",
    "- a\n- b\n\n1) one\n2) two",
    "- [ ] open\n- [x] done",
    "> quoted\n>\n> twice",
    "```rust\nfn main() {}\n```",
    "---",
    "**bold** *it* ~~gone~~ `code` <u>under</u>",
    "<https://x.y> and [ref][r]\n\n[r]: https://r.s",
    "An &copy; and \\* star",
    "![](a.png) and <img src=\"b.png\" alt=\"b\" width=\"320\">",
    "<!-- a note -->",
    "| a | b |\n| - | - |\n| 1 | 2 |",
  ] {
    read(source);
  }
  // None of what an editor holds is kept as a block it cannot edit.
  let document = read("# Title\n\n- a\n- b\n\n**bold** and [a](https://x.y)");
  assert!(document.objects.is_empty());
  assert_eq!(document.paragraphs, [Heading(1), Bullet, Bullet, Body]);
}

#[test]
fn a_link_and_a_picture_keep_their_titles_as_text_the_editor_edits() {
  let document = read("See [the plan](/plan \"Plan\") and ![a lake](lake.png \"Dusk\").");
  assert_eq!(document.text, "See the plan and \u{FFFC}.");
  assert_eq!(document.spans[0].style.link.as_deref(), Some("/plan"));
  assert_eq!(document.spans[0].style.link_title.as_deref(), Some("Plan"));
  assert_eq!(document.objects[0].title.as_deref(), Some("Dusk"));
  assert_eq!(
    document.to_markdown(),
    "See [the plan](/plan \"Plan\") and ![a lake](lake.png \"Dusk\")."
  );
}

#[test]
fn math_a_key_a_tag_and_a_footnote_are_code_written_as_they_were() {
  let document = read("the $x^2$ term, <kbd>Ctrl</kbd>, a <span>word</span>, one<br>two");
  assert_eq!(document.text, "the x^2 term, Ctrl, a <span>word</span>, one<br>two");
  let forms: Vec<CodeForm> = document
    .spans
    .iter()
    .filter(|span| span.style.code)
    .map(|span| span.style.code_form)
    .collect();
  assert_eq!(
    forms,
    [
      CodeForm::Math,
      CodeForm::Kbd,
      CodeForm::Source,
      CodeForm::Source,
      CodeForm::Source
    ]
  );
  let footnote = read("Text[^1].\n\n[^1]: The note.");
  assert_eq!(footnote.paragraphs, [Body, Body]);
  assert!(footnote.text.starts_with("Text[^1]."));
  assert!(kept_as_written(&footnote, "[^1]: The note."));
}

#[test]
fn code_taken_away_takes_its_form_with_it() {
  let math = SpanStyle::new().code_form(CodeForm::Math);
  assert_eq!(math.clone().with(TextMark::Code, false), SpanStyle::default());
  assert_eq!(math.with(TextMark::Code, true).code_form, CodeForm::Backticks);
}

#[test]
fn a_block_the_editor_cannot_hold_is_kept_as_written_among_the_text_it_edits() {
  let source = "Intro\n\n- one\n  - inner\n- two\n\nOutro";
  let document = read(source);
  assert_eq!(document.paragraphs, [Body, Body, Body]);
  assert!(kept_as_written(&document, "- one\n  - inner\n- two"));
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_kept_block_keeps_the_definitions_of_its_links() {
  let source = "- one [x][r]\n  - inner\n\n[r]: https://r.s";
  let document = read(source);
  assert_eq!(document.objects.len(), 1);
}

#[test]
fn two_lists_written_one_after_the_other_stay_two() {
  read("- a\n- b\n\n* c\n* d");
  read("1. a\n\n<!-- -->\n\n1. b");
}
