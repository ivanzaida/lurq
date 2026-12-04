//! `App::measure_text`: a component learns how wide a string is at a text style before it is laid out, from the
//! shaping the layout uses.

use lurq::{
  app::{App, Tree},
  components::Text,
  layout::{Constraints, Size},
};

use super::PassLayoutExt;

#[test]
fn a_text_is_measured_as_the_layout_lays_it_out() {
  let app = App::new();
  let style = app.theme().default_text_style();
  for text in ["Home", "Voice and text for the team", "two\nlines"] {
    let mut tree = Tree::new();
    tree.set_root(Text::styled(text, style.clone()));
    let laid = tree
      .pass_layout(Constraints::loose(Size::new(f32::INFINITY, f32::INFINITY)))
      .unwrap();
    let measured = app.measure_text(text, &style);
    assert_eq!(
      (measured.width, measured.height),
      (laid.size.width, laid.size.height),
      "{text:?}"
    );
  }
}

#[test]
fn a_width_is_of_the_glyphs_and_not_of_the_count_of_characters() {
  let app = App::new();
  let style = app.theme().default_text_style();
  let (wide, narrow) = (app.measure_text("WWWW", &style), app.measure_text("iiii", &style));
  assert!(wide.width > narrow.width * 2.0, "{} {}", wide.width, narrow.width);
  assert_eq!(wide.height, narrow.height);

  let mut larger = style.clone();
  larger.font_size = style.font_size * 2.0;
  assert!(app.measure_text("Home", &larger).width > app.measure_text("Home", &style).width * 1.5);
  assert_eq!(app.measure_text("", &style).width, 0.0);
}
