//! A `<details>` block as the parser reads it, written with blank lines round what it holds or with none: the
//! form GitHub renders and agents write. Whatever is written, the document is never empty for it, and nothing
//! round the block is lost.

use lurq::{
  components::RichText,
  markdown::{MarkdownBlock, MarkdownInline, parse_markdown},
};

fn paragraph(words: &str) -> MarkdownBlock {
  MarkdownBlock::Paragraph(vec![MarkdownInline::Text(words.to_owned())])
}

fn details(summary: &str, open: bool, blocks: Vec<MarkdownBlock>) -> MarkdownBlock {
  MarkdownBlock::Details {
    summary: summary.to_owned(),
    open,
    blocks,
  }
}

#[test]
fn a_details_block_with_no_blank_line_after_its_summary_is_a_details_block() {
  let source = "Before.\n\n<details>\n<summary>S</summary>\nx\n</details>\n\nAfter.";
  assert_eq!(
    parse_markdown(source).blocks,
    vec![
      paragraph("Before."),
      details("S", false, vec![paragraph("x")]),
      paragraph("After."),
    ]
  );
  // An editor holds it, and writes it with the blank lines every reader takes.
  let read = RichText::from_markdown(source);
  assert_eq!(read.text, "Before.\nS\nx\nAfter.");
  let written = read.to_markdown();
  assert_eq!(
    written,
    "Before.\n\n<details>\n<summary>S</summary>\n\nx\n\n</details>\n\nAfter."
  );
  assert_eq!(parse_markdown(&written).blocks, parse_markdown(source).blocks);
}

#[test]
fn a_details_block_on_one_line_is_a_details_block() {
  assert_eq!(
    parse_markdown("<details><summary>S</summary>body</details>").blocks,
    vec![details("S", false, vec![paragraph("body")])]
  );
  assert_eq!(
    parse_markdown("<details>\n<summary>S</summary>\nx\n</details>\n\nText").blocks,
    vec![details("S", false, vec![paragraph("x")]), paragraph("Text")]
  );
}

#[test]
fn the_tags_are_read_in_any_case_and_with_their_attributes() {
  assert_eq!(
    parse_markdown("<DETAILS>\n<SUMMARY>S</SUMMARY>\nx\n</DETAILS>").blocks,
    vec![details("S", false, vec![paragraph("x")])]
  );
  assert_eq!(
    parse_markdown("<details open>\n<summary>S</summary>\nx\n</details>").blocks,
    vec![details("S", true, vec![paragraph("x")])]
  );
}

#[test]
fn what_stands_beside_the_tags_is_read_as_markdown() {
  let blocks = parse_markdown("<details>\n<summary>Steps</summary>\n- one\n- **two**\n</details>\nAfter.").blocks;
  let [
    MarkdownBlock::Details {
      summary, blocks: held, ..
    },
    after,
  ] = &blocks[..]
  else {
    panic!("a details block and a paragraph: {blocks:?}");
  };
  assert_eq!(summary, "Steps");
  assert!(
    matches!(&held[..], [MarkdownBlock::List { items, .. }] if items.len() == 2),
    "a list of two items: {held:?}"
  );
  assert_eq!(after, &paragraph("After."));
}

#[test]
fn a_details_block_in_a_details_block_with_no_blank_lines_is_read() {
  assert_eq!(
    parse_markdown("<details><summary>A</summary>x<details><summary>B</summary>y</details>z</details>").blocks,
    vec![details(
      "A",
      false,
      vec![
        paragraph("x"),
        details("B", false, vec![paragraph("y")]),
        paragraph("z")
      ]
    )]
  );
}

#[test]
fn a_details_block_in_an_item_and_in_a_quote_is_read() {
  let blocks = parse_markdown("- <details>\n  <summary>S</summary>\n  x\n  </details>\n- two\n\nAfter.").blocks;
  let [MarkdownBlock::List { items, .. }, after] = &blocks[..] else {
    panic!("a list and a paragraph: {blocks:?}");
  };
  assert_eq!(items.len(), 2);
  assert_eq!(items[0].blocks, vec![details("S", false, vec![paragraph("x")])]);
  assert_eq!(after, &paragraph("After."));

  let blocks = parse_markdown("> <details>\n> <summary>S</summary>\n> x\n> </details>\n\nAfter.").blocks;
  assert_eq!(
    blocks,
    vec![
      MarkdownBlock::BlockQuote(vec![details("S", false, vec![paragraph("x")])]),
      paragraph("After."),
    ]
  );
}

#[test]
fn a_details_block_nothing_closes_holds_what_follows_and_loses_nothing() {
  assert_eq!(
    parse_markdown("Before.\n\n<details>\n<summary>S</summary>\n\nx\n\nAfter.").blocks,
    vec![
      paragraph("Before."),
      details("S", false, vec![paragraph("x"), paragraph("After.")]),
    ]
  );
  // In an item it ends with the item.
  let blocks = parse_markdown("- <details>\n\n  x\n- two\n\nAfter.").blocks;
  let [MarkdownBlock::List { items, .. }, after] = &blocks[..] else {
    panic!("a list and a paragraph: {blocks:?}");
  };
  assert_eq!(items.len(), 2);
  assert_eq!(after, &paragraph("After."));
}

#[test]
fn a_summary_and_a_closing_tag_of_no_block_are_kept_as_they_are_written() {
  let source = "<summary>only</summary>\n\ntext";
  assert_eq!(
    parse_markdown(source).blocks,
    vec![
      MarkdownBlock::Html("<summary>only</summary>\n".to_owned()),
      paragraph("text"),
    ]
  );
  assert_eq!(RichText::from_markdown(source).to_markdown(), source);

  let source = "One.\n\n</details>\n\nTwo.";
  assert_eq!(
    parse_markdown(source).blocks,
    vec![
      paragraph("One."),
      MarkdownBlock::Html("</details>\n".to_owned()),
      paragraph("Two."),
    ]
  );
  assert_eq!(RichText::from_markdown(source).to_markdown(), source);
}

#[test]
fn every_way_a_details_block_is_written_is_kept_by_an_editor() {
  for source in [
    "Before.\n\n<details>\n<summary>S</summary>\nx\n</details>\n\nAfter.",
    "<details><summary>S</summary>body</details>",
    "<details>\n<summary>S</summary>\nx\n</details>\n\nText",
    "<DETAILS>\n<summary>S</summary>\nx\n</DETAILS>",
    "<details open>\n<summary>S</summary>\nx\n</details>",
    "- <details>\n  <summary>S</summary>\n  x\n  </details>\n- two",
    "> <details>\n> <summary>S</summary>\n> x\n> </details>",
    "<details>\n<summary>S</summary>\nx\n</details>\ntrailing words",
    "<details>\n<summary>S</summary>\n\nx",
    "<details><summary>A</summary>x<details><summary>B</summary>y</details>z</details>",
  ] {
    let read = RichText::from_markdown(source);
    assert!(!read.text.is_empty(), "{source:?} is no empty document");
    assert!(RichText::keeps(source), "{source:?} is kept: {:?}", read.to_markdown());
    let written = read.to_markdown();
    assert_eq!(
      RichText::from_markdown(&written).to_markdown(),
      written,
      "{source:?} is written the same the second time"
    );
  }
}

#[test]
fn a_details_block_with_no_summary_is_still_a_details_block_and_is_written_back_as_it_was() {
  // Issue #312. A document shows it as a block that folds, under the word a summary would be; an editor keeps
  // it as it is written, and writes no summary nobody wrote.
  for (source, held) in [
    ("<details>\n\ntext\n\n</details>", vec![paragraph("text")]),
    ("<details>\n</details>", vec![]),
  ] {
    assert_eq!(parse_markdown(source).blocks, vec![details("Details", false, held)]);
    assert_eq!(RichText::from_markdown(source).to_markdown(), source);
  }
  // One nothing closes holds what follows it, and is written back with no closing tag added.
  let source = "<details>\n<summary>S</summary>\n\ntext";
  assert_eq!(
    parse_markdown(source).blocks,
    vec![details("S", false, vec![paragraph("text")])]
  );
  assert_eq!(RichText::from_markdown(source).to_markdown(), source);
}

#[test]
fn the_attributes_of_the_tags_are_written_back() {
  // Issue #312: `open` alone was kept of them.
  let source = "<details class=\"a\" open data-x=\"1\">\n<summary class=\"s\">S</summary>\n\ntext\n\n</details>";
  assert_eq!(
    parse_markdown(source).blocks,
    vec![details("S", true, vec![paragraph("text")])]
  );
  assert_eq!(RichText::from_markdown(source).to_markdown(), source);
  assert!(RichText::keeps(source));
}
