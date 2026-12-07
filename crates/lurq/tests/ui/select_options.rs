//! What an option of a select holds besides its label, and how the options stand in the open list: the room between
//! them (#353), a suffix that follows the label (#354), the elements beside an option of two lines and the room
//! between its lines (#355), the words of the field's tooltip (#356), an icon in the recipe's look (#357) and a
//! detail line in a family of its own (#358).

use std::time::Duration;

use lurq::{
  app::theme::{PaletteColor, ThemePalette},
  components::{Column, Rect, SelectOption},
  core::Signal,
  layout::{
    layout_kind::Justify,
    quad::{Quad, QuadContent},
  },
  node::color::Color,
  ui::{FontFamily, Select, SelectPart, icons},
};

use super::stage::Stage;

fn light(role: PaletteColor) -> Color {
  ThemePalette::light().get(role)
}

/// A select of `options` with the first chosen, 8 from the corner of a window, as `dress` makes it; its list open
/// where `open` says.
fn stage_of(
  options: impl Fn() -> Vec<SelectOption<u8>> + Send + Sync + 'static,
  dress: impl Fn(Select<u8>) -> Select<u8> + Send + Sync + 'static,
  open: bool,
) -> Stage {
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(500.0, 400.0)
      .padding(8.0)
      .child(dress(Select::new(Signal::new(0u8), options()).id("select")))
      .into()
  });
  if open {
    stage.click("select");
  }
  stage
}

/// Every text `content` painted, in the order it is painted: the trigger's before the list's.
fn texts(stage: &Stage, content: &str) -> Vec<Quad> {
  stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == content))
    .collect()
}

/// The last text `content` painted: the list's, where the trigger says it too.
fn text(stage: &Stage, content: &str) -> Quad {
  texts(stage, content)
    .pop()
    .unwrap_or_else(|| panic!("no text {content:?} was painted"))
}

/// The text a glyph of the theme's set paints.
fn glyph(stage: &Stage, name: &str) -> String {
  stage
    .app
    .theme()
    .icon(name)
    .expect("the theme has the glyph")
    .glyph
    .to_string()
}

/// The color and the size of a text quad.
fn ink(quad: &Quad) -> (Color, f32) {
  match &quad.content {
    QuadContent::Text { style, .. } => (style.color, style.font_size),
    _ => unreachable!(),
  }
}

fn family(quad: &Quad) -> String {
  match &quad.content {
    QuadContent::Text { style, .. } => style.font_family.to_string(),
    _ => unreachable!(),
  }
}

fn plain() -> Vec<SelectOption<u8>> {
  vec![
    SelectOption::new(0, "System"),
    SelectOption::new(1, "Light"),
    SelectOption::new(2, "Dark").group("Fixed"),
    SelectOption::new(3, "Dim"),
  ]
}

// Issue #353: the list's gap is the room between two options, and a group's gap the room under its label.
#[test]
fn the_lists_gap_is_between_two_options_and_a_groups_under_its_label() {
  let tops = |stage: &Stage| ["Light", "Fixed", "Dark", "Dim"].map(|content| text(stage, content).y);
  let system = |stage: &Stage| text(stage, "System").y;

  let close = stage_of(plain, |select| select, true);
  let [light, fixed, dark, dim] = tops(&close);
  let row = light - system(&close);
  assert_eq!(dim - dark, row, "no room between two options unless told");

  let apart = stage_of(plain, |select| select.style(SelectPart::List, |s| s.gap(2.0)), true);
  let [light_apart, fixed_apart, dark_apart, dim_apart] = tops(&apart);
  assert_eq!(light_apart - system(&apart), row + 2.0, "2 between two options");
  assert_eq!(dim_apart - dark_apart, row + 2.0);
  assert_eq!(fixed_apart - light_apart, fixed - light, "the separator keeps its own room");
  assert_eq!(dark_apart - fixed_apart, dark - fixed + 2.0, "and 2 under a group's label");

  let under = stage_of(
    plain,
    |select| {
      select
        .style(SelectPart::List, |s| s.gap(2.0))
        .style(SelectPart::Group, |s| s.gap(6.0))
    },
    true,
  );
  let [_, fixed_under, dark_under, dim_under] = tops(&under);
  assert_eq!(dark_under - fixed_under, dark - fixed + 6.0, "a group's own room under its label");
  assert_eq!(dim_under - dark_under, row + 2.0);
}

const LONG: &str = "Change the release branch of the desktop app";

fn steps() -> Vec<SelectOption<u8>> {
  vec![
    SelectOption::new(0, LONG).suffix("· 5 steps"),
    SelectOption::new(1, "Change").suffix("· 2 steps"),
  ]
}

// Issue #354: an option's suffix follows its label, in the list and in the field, and stays whole while the label is
// cut.
#[test]
fn a_suffix_follows_the_label_and_stays_whole_while_the_label_is_cut() {
  let narrow = |select: Select<u8>| select.style(SelectPart::Trigger, |s| s.width(220.0));
  let stage = stage_of(steps, narrow, true);

  // After a short label, 4 from it, not at the row's end.
  let (label, suffix) = (text(&stage, "Change"), text(&stage, "· 2 steps"));
  assert!((suffix.x - (label.x + label.width + 4.0)).abs() < 0.5, "4 after the label");
  assert_eq!(ink(&suffix), ink(&label), "in the label's type and color unless told");

  // A long label is cut and its suffix is whole, in the list and in the field.
  assert!(texts(&stage, LONG).is_empty(), "the long label is cut everywhere");
  let whole = texts(&stage, "· 5 steps");
  assert_eq!(whole.len(), 2, "the suffix whole in the field and in the list");
  let cut: Vec<Quad> = stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text.starts_with("Change the") && text.ends_with('…')))
    .collect();
  assert_eq!(cut.len(), 2, "the label cut in the field and in the list");
  for (label, suffix) in cut.iter().zip(&whole) {
    assert!(suffix.x >= label.x + label.width - 0.5, "the suffix after the cut label");
    assert!(suffix.x + suffix.width <= 8.0 + 220.0, "inside the select");
  }

  // The suffix's part styles it.
  let muted = stage_of(
    steps,
    |select| {
      select.style(SelectPart::Suffix, |s| {
        s.foreground(PaletteColor::MutedForeground).gap(8.0)
      })
    },
    true,
  );
  let (label, suffix) = (text(&muted, "Change"), text(&muted, "· 2 steps"));
  assert_eq!(ink(&suffix).0, light(PaletteColor::MutedForeground));
  assert!((suffix.x - (label.x + label.width + 8.0)).abs() < 0.5, "its gap after the label");
}

fn two_lines() -> Vec<SelectOption<u8>> {
  vec![
    SelectOption::new(0, "main.rs")
      .detail("crates/app/src/main.rs")
      .leading(Rect::new(16.0, 16.0).background(light(PaletteColor::Primary))),
    SelectOption::new(1, "lib.rs").detail("crates/app/src/lib.rs"),
  ]
}

/// The box of the mark before the first option in the open list: the last one painted, the field's before it.
fn mark(stage: &Stage) -> Quad {
  stage
    .quads()
    .into_iter()
    .rfind(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == light(PaletteColor::Primary)))
    .expect("the mark of the option")
}

// Issue #355: the elements beside an option of two lines stand on the label's line, or in the row's middle where the
// icon's part says; the detail's gap is the room between the two lines.
#[test]
fn the_elements_of_a_two_line_option_stand_in_the_rows_middle_where_told_and_its_lines_are_apart() {
  let middle = |quad: &Quad| quad.y + quad.height / 2.0;
  let touching = stage_of(two_lines, |select| select, true);
  let (label, detail) = (text(&touching, "main.rs"), text(&touching, "crates/app/src/main.rs"));
  assert!((detail.y - (label.y + label.height)).abs() < 0.5, "the two lines touch unless told");
  assert!(
    (middle(&mark(&touching)) - middle(&label)).abs() < 1.0,
    "the mark on the label's line"
  );

  let centred = stage_of(
    two_lines,
    |select| {
      select
        .style(SelectPart::Icon, |s| s.justify(Justify::Center))
        .style(SelectPart::Detail, |s| s.gap(2.0))
    },
    true,
  );
  let (label, detail) = (text(&centred, "main.rs"), text(&centred, "crates/app/src/main.rs"));
  assert!((detail.y - (label.y + label.height) - 2.0).abs() < 0.5, "2 between the two lines");
  let row = (label.y + detail.y + detail.height) / 2.0;
  assert!(
    (middle(&mark(&centred)) - row).abs() < 1.0,
    "the mark in the middle of the two lines"
  );
  assert!(
    (detail.x - label.x).abs() < 0.5,
    "the detail starts where the label does"
  );
}

// Issue #356: the field's tooltip while its value is cut says the chosen option's own tooltip words, else its label.
#[test]
fn the_fields_tooltip_when_cut_says_the_options_own_words() {
  const SAYS: &str = "Change the release branch · 5 steps";
  let options = |own: bool| {
    move || {
      let option = SelectOption::new(0, LONG);
      vec![if own { option.tooltip(SAYS) } else { option }]
    }
  };
  let cut = |select: Select<u8>| {
    select
      .style(SelectPart::Trigger, |s| s.width(160.0))
      .value_tooltip_when_cut(true)
  };
  for (own, says) in [(true, SAYS), (false, LONG)] {
    let mut stage = stage_of(options(own), cut, false);
    assert!(texts(&stage, says).is_empty(), "nothing says it at rest");
    stage.own_timers();
    stage.hover("select");
    stage.tick_timers(Duration::from_secs(2));
    stage.pass();
    assert_eq!(texts(&stage, says).len(), 1, "the tooltip says {says:?}");
  }
}

fn branches() -> Vec<SelectOption<u8>> {
  vec![
    SelectOption::new(0, "main").icon(icons::BRANCH),
    SelectOption::new(1, "release").icon(icons::BRANCH),
  ]
}

// Issue #357: an option's icon by its name is drawn in the recipe's look, in the list and in the field, which can
// show none.
#[test]
fn an_options_icon_takes_the_recipes_side_and_color_in_the_list_and_in_the_field() {
  let stage = stage_of(branches, |select| select, true);
  let branch = glyph(&stage, icons::BRANCH);
  let drawn = texts(&stage, &branch);
  assert_eq!(drawn.len(), 3, "one in the field and one before each option");
  for icon in &drawn {
    assert_eq!(ink(icon), (light(PaletteColor::Foreground), 16.0), "the icon's own side, the label's color");
  }
  let (icon, label) = (drawn.last().unwrap(), text(&stage, "release"));
  assert!((label.x - (icon.x + icon.width) - 8.0).abs() < 1.0, "8 before the label");

  let dressed = stage_of(
    branches,
    |select| {
      select
        .style(SelectPart::Icon, |s| s.width(14.0).foreground(PaletteColor::MutedForeground))
        .style(SelectPart::ValueIcon, |s| s.width(12.0).foreground(PaletteColor::Primary))
    },
    true,
  );
  let drawn = texts(&dressed, &branch);
  assert_eq!(ink(&drawn[0]), (light(PaletteColor::Primary), 12.0), "the field's icon");
  assert_eq!(ink(&drawn[1]), (light(PaletteColor::MutedForeground), 14.0), "the list's");
  assert_eq!(ink(&drawn[2]), (light(PaletteColor::MutedForeground), 14.0));

  let bare = stage_of(branches, |select| select.style(SelectPart::ValueIcon, |s| s.width(0.0)), true);
  assert_eq!(texts(&bare, &branch).len(), 2, "none in the field, one before each option");
  let field = texts(&bare, "main").remove(0);
  assert!((field.x - (8.0 + 12.0)).abs() < 1.0, "the field's label at its padding");
}

// Issue #358: an option's detail line in a family of its own, the others in the recipe's.
#[test]
fn an_options_detail_line_can_have_a_family_of_its_own() {
  let options = || {
    vec![
      SelectOption::new(0, "Choose a file")
        .detail("Opens the dialog")
        .detail_font_family(FontFamily::Sans),
      SelectOption::new(1, "main.rs").detail("crates/app/src/main.rs"),
    ]
  };
  let mono = |select: Select<u8>| select.style(SelectPart::Detail, |s| s.font_family(FontFamily::Mono));
  let stage = stage_of(options, mono, true);
  let (sentence, path) = (text(&stage, "Opens the dialog"), text(&stage, "crates/app/src/main.rs"));
  let label = text(&stage, "main.rs");
  assert_ne!(family(&path), family(&label), "the recipe's detail in the mono family");
  assert_eq!(family(&sentence), family(&label), "the option's own in the sans family");
  assert_eq!(ink(&sentence), ink(&path), "in the size and the color of every detail line");
}
