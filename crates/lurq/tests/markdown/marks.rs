//! The marks of a sentence as the parts of the editor's recipe style them, by state: struck words in the muted
//! color in one kind of document and in the text's color in another, code in a sentence at a size of its own in
//! one kind of document. An editor in the same state draws them the same.

use lurq::{
  app::{App, Tree, theme::PaletteColor},
  components::MarkdownProps,
  layout::text_style::{FontStyle, FontWeight, TextStyle},
  ui::{RichTextEditor, RichTextEditorPart},
};

use super::links::{MarkdownRoot, type_of};
use crate::support::TestSurface;

const SOURCE: &str = "Keep ~~old~~ and `code` and **bold** and *soft* words.";

/// An app whose theme gives a proposal its struck words in the muted color, and a comment its code at 12.
fn app() -> App {
  let app = App::new();
  app.theme().patch_recipe::<RichTextEditor>(|rules| {
    rules
      .state("proposal", RichTextEditorPart::Strikethrough, |s| {
        s.foreground(PaletteColor::MutedForeground)
      })
      .state("comment", RichTextEditorPart::InlineCode, |s| s.font_size(12.0))
  });
  app
}

fn drawn(app: &mut App, props: MarkdownProps) -> Tree {
  let mut tree = Tree::new();
  tree.mount_root::<MarkdownRoot>(app, props.width(480.0));
  tree.pass(app, &TestSurface);
  tree
}

fn style(tree: &Tree, words: &str) -> TextStyle {
  type_of(tree, words).unwrap_or_else(|| panic!("{words:?} is drawn"))
}

#[test]
fn struck_words_are_in_the_color_their_part_says_in_the_state_of_the_document() {
  let mut app = app();
  let muted = app.theme().palette().get(PaletteColor::MutedForeground);
  let plain = drawn(&mut app, MarkdownProps::new(SOURCE));
  let proposal = drawn(&mut app, MarkdownProps::new(SOURCE).state("proposal", true));
  let words = style(&plain, "Keep").color;
  assert_ne!(words, muted);
  assert_eq!(
    style(&plain, "old").color,
    words,
    "elsewhere they are in the text's color"
  );
  assert_eq!(style(&proposal, "old").color, muted, "in a proposal they are muted");
  assert_eq!(
    style(&proposal, "Keep").color,
    words,
    "and the words beside them are not"
  );
}

#[test]
fn code_in_a_sentence_is_at_the_size_its_part_says_in_the_state_of_the_document() {
  let mut app = app();
  let plain = drawn(&mut app, MarkdownProps::new(SOURCE));
  let comment = drawn(&mut app, MarkdownProps::new(SOURCE).state("comment", true));
  let (elsewhere, here) = (style(&plain, "code"), style(&comment, "code"));
  assert!(
    (here.font_size - 12.0).abs() < 0.01,
    "12 in a comment: {}",
    here.font_size
  );
  assert!(
    (elsewhere.font_size - 12.0).abs() > 0.2,
    "the design system's elsewhere: {}",
    elsewhere.font_size
  );
  assert_eq!(here.font_family, elsewhere.font_family, "in the same family");
  assert_eq!(
    style(&comment, "Keep").font_size,
    style(&plain, "Keep").font_size,
    "and the words beside it are as they were"
  );
}

#[test]
fn a_document_styles_a_mark_of_its_own() {
  let mut app = App::new();
  let primary = app.theme().palette().get(PaletteColor::Primary);
  let tree = drawn(
    &mut app,
    MarkdownProps::new(SOURCE)
      .part_style(RichTextEditorPart::Bold, |s| {
        s.foreground(PaletteColor::Primary).weight(FontWeight::Black)
      })
      .part_style(RichTextEditorPart::Italic, |s| s.font_style(FontStyle::Normal)),
  );
  let bold = style(&tree, "bold");
  assert_eq!(bold.color, primary);
  assert!(matches!(bold.weight, FontWeight::Black), "{:?}", bold.weight);
  assert_eq!(
    style(&tree, "soft").style,
    FontStyle::Normal,
    "what the part says of the slant is the mark's"
  );
}
