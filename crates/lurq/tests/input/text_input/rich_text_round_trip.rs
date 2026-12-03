//! A stored document opened in an editor and saved with no change says what it said: each case of issue #280 is
//! read back as the same document, and what the editor can hold stays text it edits.
use super::*;
use crate::components::styled_text::{
  CodeForm,
  ParagraphKind::{self, *},
  SpanStyle, TextMark,
};

const fn line() -> ParagraphKind {
  ParagraphKind::line()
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
  assert_eq!(
    document.paragraphs,
    [Heading(1), Bullet { depth: 0 }, Bullet { depth: 0 }, Body]
  );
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
fn math_a_key_and_a_tag_are_code_written_as_they_were_and_a_footnote_is_a_paragraph() {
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
  // Where the text refers to a footnote is kept as it is written; the footnote is a paragraph of its label.
  let footnote = read("Text[^1].\n\n[^1]: The note.");
  assert_eq!(
    footnote.paragraphs,
    [Body, crate::components::ParagraphKind::footnote("1")]
  );
  assert_eq!(footnote.text, "Text[^1].\nThe note.");
  assert!(footnote.objects.is_empty());
  assert_eq!(footnote.to_markdown(), "Text[^1].\n\n[^1]: The note.");
}

#[test]
fn code_taken_away_takes_its_form_with_it() {
  let math = SpanStyle::new().code_form(CodeForm::Math);
  assert_eq!(math.clone().with(TextMark::Code, false), SpanStyle::default());
  assert_eq!(math.with(TextMark::Code, true).code_form, CodeForm::Backticks);
}

#[test]
fn a_block_the_editor_cannot_hold_is_kept_as_written_among_the_text_it_edits() {
  // Two quotes one after the other: the editor would write them as one.
  let source = "Intro\n\n> Careful here.\n\n> And here.\n\nOutro";
  let document = read(source);
  assert_eq!(document.paragraphs, [Body, Body, Quote, Body]);
  assert!(kept_as_written(&document, "> Careful here."));
  assert_eq!(document.to_markdown(), source);
}

#[test]
fn a_kept_block_keeps_the_definitions_of_its_links() {
  let source = "> one [x][r]\n\n> another quote\n\n[r]: https://r.s";
  let document = read(source);
  assert_eq!(document.objects.len(), 1);
  assert!(document.to_markdown().contains("[r]: https://r.s"));
}

#[test]
fn a_list_in_a_list_is_items_one_list_deeper_that_the_editor_edits() {
  let document = read("- one\n  - inner\n    - deepest\n- two");
  assert!(document.objects.is_empty());
  assert_eq!(
    document.paragraphs,
    [
      Bullet { depth: 0 },
      Bullet { depth: 1 },
      Bullet { depth: 2 },
      Bullet { depth: 0 }
    ]
  );
  assert_eq!(document.to_markdown(), "- one\n  - inner\n    - deepest\n- two");
  // A numbered list in an item, and a checklist in one.
  let document = read("- one\n  1. inner\n  2. next\n- two");
  assert_eq!(
    document.paragraphs,
    [
      Bullet { depth: 0 },
      Ordered { depth: 1, start: 1 },
      Ordered { depth: 1, start: 1 },
      Bullet { depth: 0 }
    ]
  );
  let document = read("- [ ] a\n  - [x] b");
  assert_eq!(
    document.paragraphs,
    [
      Checklist {
        checked: false,
        depth: 0
      },
      Checklist {
        checked: true,
        depth: 1
      }
    ]
  );
  // Items in a numbered list are written where its numbers leave their text.
  read("1. one\n   - inner\n2. two");
  read("10. ten\n    - inner\n11. eleven");
}

#[test]
fn a_numbered_list_keeps_the_number_it_starts_at() {
  let document = read("5. five\n6. six");
  assert_eq!(
    document.paragraphs,
    [Ordered { depth: 0, start: 5 }, Ordered { depth: 0, start: 5 }]
  );
  assert_eq!(document.to_markdown(), "5. five\n6. six");
  read("0. zero\n1. one");
}

#[test]
fn a_line_break_is_a_line_of_its_paragraph_written_as_it_was_read() {
  let document = read("one line  \nhard break");
  assert_eq!(document.text, "one line\nhard break");
  assert_eq!(document.paragraphs, [Body, Line { spaces: true }]);
  // As it was written: two spaces (#288), and a backslash where it was one.
  assert_eq!(document.to_markdown(), "one line  \nhard break");
  assert_eq!(read("one\\\ntwo").paragraphs, [Body, line()]);
  assert_eq!(read("one\\\ntwo").to_markdown(), "one\\\ntwo");
  assert_eq!(read("a   \nb\\\nc").to_markdown(), "a  \nb\\\nc");
  // In an item and in a quote the line stays in them.
  let item = read("- one\\\n  more\n- two");
  assert_eq!(item.paragraphs, [Bullet { depth: 0 }, line(), Bullet { depth: 0 }]);
  assert_eq!(read("- one  \n  more\n- two").to_markdown(), "- one  \n  more\n- two");
  let quote = read("> one\\\n> more");
  assert_eq!(quote.paragraphs, [Quote, line()]);
  assert_eq!(read("> one  \n> more").to_markdown(), "> one  \n> more");
  // Two blocks, each with its own: each keeps its spelling, past a block kept as written between them.
  let source = "a  \nb\n\n> [!NOTE]\n> n\n\nc\\\nd";
  assert_eq!(read(source).to_markdown(), source);
  // A line that reads as the start of a block is written so that it does not.
  for kind in [line(), Line { spaces: true }] {
    let document = RichText::new("one\n# two", vec![], vec![Body, kind]);
    assert!(RichText::keeps(&document.to_markdown()));
    assert_eq!(RichText::from_markdown(&document.to_markdown()).text, "one\n# two");
  }
  // A line with nothing before it is body text.
  assert_eq!(RichText::new("alone", vec![], vec![line()]).to_markdown(), "alone");
}

#[test]
fn a_definition_of_a_link_no_link_uses_is_kept_as_written() {
  // Issue #288.
  let source = "text\n\n[r]: https://x.y";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert!(kept_as_written(&document, "[r]: https://x.y"));
  // A run of them on lines one after the other stays one, where it stands, with its title.
  let source = "intro\n\n[a]: https://a.b \"A\"\n[b]: <https://c.d>\n\nmiddle\n\n[c]: https://e.f\n\noutro";
  assert_eq!(read(source).to_markdown(), source);
  // At the top, and again after a save.
  let source = "[top]: https://x.y\n\n# Title";
  let once = read(source).to_markdown();
  assert_eq!(once, source);
  assert_eq!(read(&once).to_markdown(), source);
}

#[test]
fn a_definition_a_link_uses_is_not_kept_beside_it() {
  // The link is read with its destination; the definition it used is not written again on its own.
  let document = read("see [x][r]\n\n[r]: https://x.y");
  assert!(document.objects.is_empty(), "{:?}", document.objects);
  // A block kept as written that uses one carries it, once, save after save, beside one no link uses.
  let source = "> see [x][r]\n\n> and this\n\n[r]: https://x.y\n[u]: https://u.v";
  let once = read(source).to_markdown();
  let twice = read(&once).to_markdown();
  assert_eq!(once, twice);
  assert_eq!(once.matches("[r]: https://x.y").count(), 1, "{once}");
  assert_eq!(once.matches("[u]: https://u.v").count(), 1, "{once}");
}

#[test]
fn two_lists_written_one_after_the_other_stay_two() {
  read("- a\n- b\n\n* c\n* d");
  read("1. a\n\n<!-- -->\n\n1. b");
}

#[test]
fn an_indented_code_block_at_the_end_stays_code() {
  // Issue #291: the last block, with no line end after it, is code the editor edits, written fenced.
  for (source, written) in [
    ("    indented", "```\nindented\n```"),
    ("text\n\n    code", "text\n\n```\ncode\n```"),
    ("    code\n\ntext", "```\ncode\n```\n\ntext"),
    ("text\n\n    one\n    two", "text\n\n```\none\ntwo\n```"),
    ("text\n\n```\nfenced", "text\n\n```\nfenced\n```"),
  ] {
    let document = read(source);
    assert!(
      document.objects.is_empty(),
      "{source:?} is read: {:?}",
      document.objects
    );
    assert!(document.paragraphs.iter().any(|kind| kind.is_code()), "{source:?}");
    assert_eq!(document.to_markdown(), written, "{source:?}");
  }
}

#[test]
fn a_block_kept_as_written_keeps_the_spaces_before_it() {
  // An indented block of code in a block that is kept whole after it starts at its line, spaces and all.
  let source = "> [!NOTE]\n> n\n\n    code";
  let document = read(source);
  assert_eq!(document.to_markdown(), "> [!NOTE]\n> n\n\n```\ncode\n```");
  let ranges = crate::markdown::parse_markdown_ranged("a\n\n    code", Default::default()).ranges;
  assert_eq!(ranges[1].start, 3, "{ranges:?}");
}

#[test]
fn a_fence_keeps_what_it_says_after_its_language() {
  // Issue #309: no reader shows the words after the language, and an editor writes them back.
  let source = "```rust title=\"x\"\nfn main() {}\n```";
  let document = read(source);
  assert!(document.objects.is_empty(), "the block is lines an editor edits");
  assert_eq!(document.paragraphs, [ParagraphKind::code(Some("rust title=\"x\""))]);
  assert_eq!(document.paragraphs[0].language(), Some("rust"));
  assert_eq!(document.paragraphs[0].fence_info(), Some("title=\"x\""));
  assert_eq!(document.to_markdown(), source);

  // Two fences that say other things after one language are two blocks.
  let source = "```rust a\none\n```\n\n```rust b\ntwo\n```";
  assert_eq!(read(source).to_markdown(), source);

  // In a quote and in an item too.
  for source in ["> ```sh {1}\n> ls\n> ```", "- item\n\n  ```py linenos\n  x = 1\n  ```"] {
    assert_eq!(read(source).to_markdown(), source);
  }
}

#[test]
fn a_definition_written_twice_keeps_its_second_copy() {
  // Markdown reads the first definition of a label and passes the second: an editor keeps it as it is written.
  let source = "[a]: http://one\n[a]: http://two";
  assert_eq!(read(source).to_markdown(), source);

  let source = "See [a].\n\n[a]: http://one\n[a]: http://two\n\nAfter.";
  let written = read(source).to_markdown();
  assert!(written.contains("[a]: http://two"), "{written:?}");
  assert!(written.contains("http://one"), "{written:?}");
  assert_eq!(RichText::from_markdown(&written).to_markdown(), written);
}

/// The paragraphs of `document` that hold a block kept as it is written and nothing else: the kind of each, and
/// what it keeps.
fn kept_blocks(document: &RichText) -> Vec<(ParagraphKind, String)> {
  let kinds = document.blocks();
  document
    .objects
    .iter()
    .filter(|object| object.kind == InlineObjectKind::Markdown)
    .map(|object| {
      let paragraph = document.text[..object.at].matches('\n').count();
      (kinds[paragraph].0, object.source.to_string())
    })
    .collect()
}

#[test]
fn a_definition_in_a_block_is_kept_where_it_stands() {
  // Issue #311: a definition that is not inlined was kept at the top level and lost in a block. Each is an
  // object of its own in the block, and the rest of the block stays text an editor edits.
  let one = "[r]: https://one.example";
  for (source, kind) in [
    ("> text\n>\n> [r]: https://one.example", Quote),
    (
      "- item\n\n  [r]: https://one.example",
      ParagraphKind::within(&[Container::Item { depth: 0 }], Body),
    ),
    (
      "<details>\n<summary>S</summary>\n\ntext\n\n[r]: https://one.example\n\n</details>",
      Detail,
    ),
    (
      "Text[^1].\n\n[^1]: note\n\n    [r]: https://one.example",
      ParagraphKind::within(&[Container::Footnote("1")], Body),
    ),
    ("> [!NOTE]\n> text\n>\n> [r]: https://one.example", Note(NoteKind::Note)),
    (
      "- a\n  - b\n\n    [r]: https://one.example\n\n- c",
      ParagraphKind::within(&[Container::Item { depth: 1 }], Body),
    ),
  ] {
    let document = read(source);
    assert_eq!(document.to_markdown(), source);
    assert_eq!(kept_blocks(&document), [(kind, one.to_owned())], "{source:?}");
    assert!(
      document.text.len() > OBJECT_CHARACTER.len_utf8(),
      "{source:?} is not kept whole"
    );
  }
}

#[test]
fn a_definition_written_again_in_a_block_is_kept_with_the_first() {
  // Markdown reads past the second definition of a label; in a block too it is kept, with the first, one run.
  let source = "> [r]: https://one.example\n> [r]: https://two.example";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert_eq!(
    kept_blocks(&document),
    [(Quote, "[r]: https://one.example\n[r]: https://two.example".to_owned())]
  );

  let source =
    "<details>\n<summary>S</summary>\n\ntext\n\n[r]: https://one.example\n[r]: https://two.example\n\n</details>";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert_eq!(document.paragraphs, [Summary { open: false }, Detail, Detail]);

  // Written with no blank line round what the block holds, the definitions are found in it too.
  let document = read("<details>\n<summary>S</summary>\n[r]: one\n[r]: two\ntext\n</details>");
  assert_eq!(
    document.to_markdown(),
    "<details>\n<summary>S</summary>\n\n[r]: one\n[r]: two\n\ntext\n\n</details>"
  );
}

#[test]
fn a_definition_after_a_list_is_kept_as_written() {
  // pulldown-cmark's range of a list runs over the definitions written after it: they are no part of the list.
  for source in [
    "text\n\n- a\n\n[x]: https://one.example\n[y]: https://two.example",
    "- a\n\n[r]: one\n[r]: two\n[r]: three",
    "1. a\n2. b\n\n[r]: one\n\ntext",
  ] {
    let document = read(source);
    assert_eq!(document.to_markdown(), source);
    assert!(document.paragraphs[..2].iter().any(|kind| kind.is_item()), "{source:?}");
  }
  let ranges = crate::markdown::parse_markdown_ranged("- a\n\n[x]: one\n[y]: two", Default::default()).ranges;
  assert_eq!(ranges, [0..5]);

  // A definition between two lists keeps them two: it is not one a link uses for standing between them.
  let source = "1. a\n2. b\n\n[r]: one\n\n3. c";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert_eq!(kept_blocks(&document), [(Body, "[r]: one".to_owned())]);
}

#[test]
fn a_definition_in_a_block_that_a_link_uses_is_inlined() {
  let document = read("> see [x][r]\n>\n> [r]: https://x.y");
  assert_eq!(document.to_markdown(), "> see [x](https://x.y)");
  assert!(document.objects.is_empty(), "{:?}", document.objects);
  // Beside one no link uses, which is kept.
  let document = read("- see [x][r]\n\n  [r]: https://x.y\n  [u]: https://u.v");
  assert_eq!(document.to_markdown(), "- see [x](https://x.y)\n\n  [u]: https://u.v");
}

#[test]
fn a_definition_that_has_no_place_of_its_own_keeps_its_block_whole() {
  // Before the first paragraph of an item, which is the item: the list is kept as it is written.
  let source = "- [r]: one\n  text\n- two";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert!(kept_as_written(&document, source));

  // Of several lines in a quote in an item, it is written with what its blocks start their lines with.
  let source = "> - a\n>\n>   [r]: one\n>   \"title\"\n>\n> after";
  assert_eq!(read(source).to_markdown(), source);

  // And every definition is there after a second save, where it stood.
  for source in [
    "- a\n\n  [r]: one\n\n  more\n- b",
    "> q\n>\n> [a]: x\n>\n> r\n>\n> [b]: y\n> [a]: z",
    "> - a\n>\n>   [r]: one\n>\n> [^n]: note\n>\n>     [s]: two",
    "- a\n\n  > q\n  >\n  > [r]: one\n\n  [s]: two\n- b\n\n[t]: three",
  ] {
    let once = read(source).to_markdown();
    for definition in source.lines().filter_map(|line| line.find('[').map(|at| &line[at..])) {
      if definition.contains("]: ") {
        assert!(once.contains(definition), "{definition:?} of {source:?} in {once:?}");
      }
    }
    assert_eq!(read(&once).to_markdown(), once, "{source:?}");
  }
}

#[test]
fn a_details_block_that_says_more_than_open_is_kept_whole() {
  // Issue #312: the attributes of its tags beside `open` were dropped as it was written back.
  for source in [
    "<details class=\"a\" open data-x=\"1\">\n<summary class=\"s\">S</summary>\n\ntext\n\n</details>",
    "<details>\n<summary class=\"s\">S</summary>\n\ntext\n\n</details>",
    "<details id=\"more\">\n<summary>S</summary>\n\ntext\n\n</details>",
    "<details open=\"\">\n<summary>S</summary>\n\ntext\n\n</details>",
    // With nothing round what it holds, on one line.
    "<details class=\"a\"><summary>S</summary>body</details>",
  ] {
    let document = read(source);
    assert_eq!(document.to_markdown(), source);
    assert!(kept_as_written(&document, source), "{source:?}");
  }
  // In a block, the block is kept with it; what stands round it is read as ever.
  let source = "Before.\n\n- a\n\n  <details data-x>\n  <summary>S</summary>\n\n  text\n\n  </details>\n- b\n\nAfter.";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert_eq!(document.paragraphs, [Body, Body, Body]);

  // One that says `open` and nothing more is a block an editor edits, as before.
  for (source, open) in [
    ("<details>\n<summary>S</summary>\n\ntext\n\n</details>", false),
    ("<details open>\n<summary>S</summary>\n\ntext\n\n</details>", true),
  ] {
    let document = read(source);
    assert_eq!(document.paragraphs, [Summary { open }, Detail]);
    assert_eq!(document.to_markdown(), source);
  }
}

#[test]
fn a_details_block_with_no_summary_of_its_own_is_kept_whole() {
  // Issue #312: each was written back with a summary nobody wrote, `<summary>Details</summary>`, and one that
  // nothing closes with a `</details>` added.
  for source in [
    "<details>\n\ntext\n\n</details>",
    "<details>\n</details>",
    "<details></details>",
    "<details>\n<summary>S</summary>\n\ntext",
    "<details>\n<!-- c -->\n<summary>S</summary>\n\ntext\n\n</details>",
    "<details>\n<summary>S\n\ntext\n\n</details>",
    "> <details>\n> <summary>S</summary>\n>\n> text",
  ] {
    let document = read(source);
    assert_eq!(document.to_markdown(), source);
    assert!(kept_as_written(&document, source), "{source:?}");
    assert!(!document.to_markdown().contains("Details"), "{source:?}");
  }
  // What stands before it is read as ever, and it is the same after a second save.
  let source = "Before.\n\n<details>\n<summary>S</summary>\n\ntext";
  let document = read(source);
  assert_eq!(document.to_markdown(), source);
  assert_eq!(document.paragraphs, [Body, Body]);
  assert_eq!(read(&document.to_markdown()).to_markdown(), source);
}
