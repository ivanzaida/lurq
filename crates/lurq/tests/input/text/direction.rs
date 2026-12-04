//! A word shaped in a run that goes right to left is shaped again where it goes left to right. cosmic-text keeps
//! the glyphs of a word by its text and not by its direction, so a plain text once drew the words an input had
//! shown under a direction override with their letters reversed (issue #321).

use lurq::{
  app::{App, Tree},
  components::{Column, Text, TextInput},
  core::Signal,
};

use crate::support::render_pass_with_app;

/// U+202E before `def`: what follows it is drawn right to left.
const OVERRIDDEN: &str = "--abc \u{202e}def ghi-- --x";
const PLAIN: &str = "--abc def ghi-- --x";

/// Where each glyph of a plain text stands and how wide it is, in the order it is drawn.
fn plain_glyphs(app: &mut App) -> Vec<(i32, i32)> {
  let mut tree = Tree::new();
  tree.set_root(Column::new().child(Text::new(PLAIN)));
  let mut glyphs = render_pass_with_app(&mut tree, app).glyphs;
  glyphs.sort_by_key(|glyph| glyph.order);
  glyphs
    .iter()
    .map(|glyph| (glyph.x.round() as i32, glyph.width.round() as i32))
    .collect()
}

#[test]
fn a_plain_text_is_drawn_left_to_right_after_an_input_showed_its_words_under_an_override() {
  let expected = plain_glyphs(&mut App::new());
  assert!(!expected.is_empty());

  // One window's app: the input shows the raw value first, and a plain text of the same words after it.
  let mut app = App::new();
  let mut input = Tree::new();
  input.set_root(
    Column::new()
      .child(TextInput::new(Signal::new(OVERRIDDEN.to_owned())))
      .child(Text::new(OVERRIDDEN)),
  );
  render_pass_with_app(&mut input, &mut app);

  assert_eq!(plain_glyphs(&mut app), expected);
}
