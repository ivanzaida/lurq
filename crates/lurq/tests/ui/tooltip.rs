//! A tooltip: its box against the board, where it stands beside what it
//! describes, what shows it and what puts it away, its delay and the delay it
//! skips, and a theme's rules and renderer.

use std::{
  sync::Arc,
  time::{Duration, Instant},
};

use lurq::{
  app::{
    App,
    component::Component,
    ctx::{CollisionStrategy, Ctx},
    theme::{PaletteColor, ThemePalette},
  },
  components::{Column, Placement, Row, Stack, Text, TextOverflow},
  core::{ElementRef, Signal},
  layout::{
    Alignment,
    layout_kind::ShrinkLimit,
    quad::{Quad, QuadContent},
  },
  node::{Element, color::Color},
  ui::{Button, ButtonVariant, Tooltip, TooltipPart, TooltipRenderer, TooltipSide, TooltipView},
};

use super::stage::Stage;

const WORDS: &str = "Copy link";

fn light(role: PaletteColor) -> Color {
  ThemePalette::light().get(role)
}

/// The button the tooltips describe: outlined, so that its fill is not the tooltip's.
fn copy() -> Button {
  Button::new("Copy").variant(ButtonVariant::Outline).id("copy")
}

/// A tooltip with no delay on the button, 100 in from the window's corner.
fn stage(tooltip: impl Fn() -> Tooltip + Send + Sync + 'static) -> Stage {
  Stage::new(move |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(tooltip().mount(ctx, copy()))
      .into()
  })
}

fn rect_color(quad: &Quad) -> Option<Color> {
  match quad.content {
    QuadContent::Rect { color, .. } if color.a() > 0 => Some(color),
    _ => None,
  }
}

/// The tooltip's box: the smallest fill around its text.
fn bubble(stage: &Stage, text: &str) -> Option<Quad> {
  let words = stage.text_quad(text)?;
  stage
    .quads()
    .into_iter()
    .filter(|quad| {
      rect_color(quad).is_some()
        && quad.x <= words.x + 0.01
        && quad.y <= words.y + 0.01
        && quad.x + quad.width >= words.x + words.width - 0.01
        && quad.y + quad.height >= words.y + words.height - 0.01
    })
    .min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

/// Where a quad is and how large: x, y, width, height.
fn at(quad: &Quad) -> (f32, f32, f32, f32) {
  (quad.x, quad.y, quad.width, quad.height)
}

fn close(a: f32, b: f32) -> bool {
  (a - b).abs() < 0.5
}

#[test]
fn a_tooltip_shows_above_what_it_describes_while_the_pointer_rests_on_it() {
  let mut stage = stage(|| Tooltip::new(WORDS).open_delay(Duration::ZERO));
  assert!(!stage.paints(WORDS), "nothing shows at rest");

  stage.hover("copy");
  let shown = bubble(&stage, WORDS).expect("the pointer on the button shows its tooltip");
  let (x, y, width, _) = stage.bounds("copy");
  assert_eq!(rect_color(&shown), Some(light(PaletteColor::Primary)));
  assert!(
    close(shown.y + shown.height, y - 6.0),
    "6 above the button: {:?}, the button at {y}",
    at(&shown)
  );
  assert!(
    close(shown.x + shown.width / 2.0, x + width / 2.0),
    "centered on the button: {:?}",
    at(&shown)
  );

  let (color, size) = stage.text(WORDS);
  assert_eq!(color, light(PaletteColor::PrimaryForeground));
  assert_eq!(size, 12.0);
  let words = stage.text_quad(WORDS).unwrap();
  assert!(close(words.x - shown.x, 10.0), "10 from its sides");
  assert!(close(shown.height - words.height, 12.0), "6 above and below its text");
}

/// Lets the timers of the tooltips run `later` from now, and paints.
fn after(stage: &mut Stage, later: Duration) {
  stage.tree.tick_timers_at(Instant::now() + later);
  stage.pass();
}

#[test]
fn the_tooltip_goes_a_moment_after_the_pointer_leaves() {
  let mut stage = stage(|| Tooltip::new(WORDS).open_delay(Duration::ZERO));
  stage.hover("copy");
  assert!(stage.paints(WORDS));
  stage.tree.mouse_move(390.0, 290.0);
  stage.pass();
  assert!(stage.paints(WORDS), "time to move onto it");
  after(&mut stage, Duration::from_millis(200));
  assert!(!stage.paints(WORDS));
}

#[test]
fn the_pointer_can_be_moved_onto_the_tooltip_and_it_stays() {
  let mut stage = stage(|| {
    Tooltip::new(WORDS)
      .open_delay(Duration::ZERO)
      .placement(Placement::Bottom)
  });
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  stage
    .tree
    .mouse_move(shown.x + shown.width / 2.0, shown.y + shown.height / 2.0);
  stage.pass();
  after(&mut stage, Duration::from_millis(200));
  assert!(stage.paints(WORDS), "the pointer is on it");

  stage.tree.mouse_move(390.0, 290.0);
  stage.pass();
  after(&mut stage, Duration::from_millis(200));
  assert!(!stage.paints(WORDS), "the pointer left it");
}

#[test]
fn a_disabled_element_shows_its_tooltip() {
  let mut stage = stage(|| Tooltip::new("Nothing to copy").open_delay(Duration::ZERO));
  let mut disabled = Stage::new(|ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(
        Tooltip::new("Nothing to copy")
          .open_delay(Duration::ZERO)
          .mount(ctx, copy().disabled(true)),
      )
      .into()
  });
  stage.hover("copy");
  disabled.hover("copy");
  assert!(disabled.paints("Nothing to copy"));
  // As high above it as above one that is not disabled.
  let (moved, enabled) = (
    bubble(&disabled, "Nothing to copy").unwrap(),
    bubble(&stage, "Nothing to copy").unwrap(),
  );
  assert!(close(moved.y, enabled.y), "{:?} and {:?}", at(&moved), at(&enabled));
}

#[test]
fn a_disabled_element_that_fills_its_row_still_fills_it() {
  let scene = |disabled: bool| {
    move |ctx: &mut Ctx| -> Element {
      Column::new()
        .size(400.0, 300.0)
        .padding(100.0)
        .child(
          Tooltip::new("Nothing to copy")
            .open_delay(Duration::ZERO)
            .mount(ctx, copy().full_width(true).disabled(disabled)),
        )
        .into()
    }
  };
  let (mut enabled, mut disabled) = (Stage::new(scene(false)), Stage::new(scene(true)));
  assert_eq!(enabled.bounds("copy").2, 200.0);
  assert_eq!(disabled.bounds("copy").2, 200.0, "as wide disabled as not");
  disabled.hover("copy");
  assert!(disabled.paints("Nothing to copy"));
}

#[test]
fn a_disabled_element_stretched_by_what_it_is_in_keeps_its_width_and_shows_its_tooltip() {
  let scene = |disabled: bool| {
    move |ctx: &mut Ctx| -> Element {
      Column::new()
        .size(400.0, 300.0)
        .padding(100.0)
        .align_items(Alignment::Stretch)
        .child(
          Tooltip::new("Nothing to copy")
            .open_delay(Duration::ZERO)
            .mount(ctx, copy().disabled(disabled)),
        )
        .into()
    }
  };
  let (mut enabled, mut disabled) = (Stage::new(scene(false)), Stage::new(scene(true)));
  assert_eq!(enabled.bounds("copy").2, 200.0, "stretched across the column");
  assert_eq!(disabled.bounds("copy").2, 200.0, "as stretched disabled as not");
  disabled.hover("copy");
  assert!(disabled.paints("Nothing to copy"));
  let (shown, (x, _, width, _)) = (bubble(&disabled, "Nothing to copy").unwrap(), disabled.bounds("copy"));
  assert!(
    close(shown.x + shown.width / 2.0, x + width / 2.0),
    "centered on the whole of it: {:?}",
    at(&shown)
  );
}

/// A row with the button in it, a component of its own that renders again by itself when `again` changes.
struct Toolbar;

#[derive(Clone)]
struct Again(Signal<u32>);

#[cfg(feature = "devtools")]
impl lurq::app::component::DevtoolsInspectable for Again {}

/// The same signal: the toolbar renders again by itself, not because its props changed.
impl PartialEq for Again {
  fn eq(&self, _: &Self) -> bool {
    true
  }
}

impl Component for Toolbar {
  type Props = Again;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let times = ctx.props::<Again>().0.get();
    Row::new()
      .spacing(8.0)
      .child(copy())
      .child(Button::new(&format!("Rendered {times}")).id("count"))
  }
}

#[test]
fn the_focus_in_a_component_that_renders_again_by_itself_shows_it() {
  let again = Signal::new(0);
  let bump = again.clone();
  let mut stage = Stage::new(move |ctx| {
    let toolbar = ctx.mount::<Toolbar>(Again(again.clone()));
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(Tooltip::new(WORDS).mount(ctx, toolbar))
      .into()
  });
  bump.set(1);
  stage.pass();
  assert!(stage.paints("Rendered 1"), "the toolbar rendered again");
  stage.key("Tab");
  assert!(stage.paints(WORDS), "the button in it has the focus from the keyboard");
  bump.set(2);
  stage.pass();
  assert!(stage.paints(WORDS), "and keeps it when the toolbar renders again");
}

#[test]
fn the_focus_of_the_first_thing_in_the_element_that_takes_it_shows_it() {
  let mut stage = Stage::new(|ctx| {
    let field = Row::new()
      .spacing(8.0)
      .child(copy())
      .child(Button::new("Paste").id("paste"));
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(Tooltip::new(WORDS).mount(ctx, field))
      .into()
  });
  stage.key("Tab");
  assert!(stage.paints(WORDS), "the button in the row has the focus");
  stage.key("Escape");
  assert!(!stage.paints(WORDS));
}

#[test]
fn the_tooltip_waits_for_its_delay_and_the_next_one_skips_it() {
  let mut stage = Stage::new(|ctx| {
    Row::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .spacing(40.0)
      .child(Tooltip::new("Cut").mount(ctx, Button::new("A").variant(ButtonVariant::Outline).id("a")))
      .child(Tooltip::new("Paste").mount(ctx, Button::new("B").variant(ButtonVariant::Outline).id("b")))
      .into()
  });
  stage.hover("a");
  assert!(!stage.paints("Cut"), "not before its delay");
  stage.tree.tick_timers_at(Instant::now() + Duration::from_millis(600));
  stage.pass();
  assert!(stage.paints("Cut"), "after its delay");

  // Along a toolbar: the one that went a moment ago lets the next show at once.
  stage.hover("b");
  assert!(!stage.paints("Cut"));
  assert!(stage.paints("Paste"), "the next shows with no delay");
}

#[test]
fn the_keyboards_focus_shows_it_at_once_and_escape_puts_it_away() {
  let mut stage = stage(|| Tooltip::new(WORDS));
  stage.key("Tab");
  assert!(
    stage.paints(WORDS),
    "the focus from the keyboard shows it with no delay"
  );
  stage.key("Escape");
  assert!(!stage.paints(WORDS), "Escape puts it away");
  // The focus did not move: the button is still what Enter presses, and the tooltip stays away.
  stage.pass();
  assert!(!stage.paints(WORDS));
}

#[test]
fn escape_puts_away_what_the_pointer_showed_until_the_pointer_comes_again() {
  let mut stage = stage(|| Tooltip::new(WORDS).open_delay(Duration::ZERO));
  stage.hover("copy");
  stage.key("Escape");
  assert!(!stage.paints(WORDS));
  stage.tree.mouse_move(390.0, 290.0);
  stage.pass();
  stage.hover("copy");
  assert!(stage.paints(WORDS), "it shows again when the pointer comes again");
}

#[test]
fn a_press_of_what_it_describes_puts_it_away_and_still_presses_it() {
  let pressed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
  let count = pressed.clone();
  let mut stage = Stage::new(move |ctx| {
    let count = count.clone();
    let button = copy().on_click(move |_| {
      count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(Tooltip::new(WORDS).open_delay(Duration::ZERO).mount(ctx, button))
      .into()
  });
  stage.hover("copy");
  assert!(stage.paints(WORDS));
  stage.click("copy");
  assert!(!stage.paints(WORDS));
  assert_eq!(pressed.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn a_tooltip_on_another_side_stands_6_from_that_side() {
  let mut stage = stage(|| {
    Tooltip::new(WORDS)
      .open_delay(Duration::ZERO)
      .placement(Placement::Bottom)
  });
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  let (_, y, _, height) = stage.bounds("copy");
  assert!(close(shown.y, y + height + 6.0), "6 below the button: {:?}", at(&shown));

  let mut stage = stage_at(|| {
    Tooltip::new(WORDS)
      .open_delay(Duration::ZERO)
      .placement(Placement::Right)
  });
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  let (x, _, width, _) = stage.bounds("copy");
  assert!(
    close(shown.x, x + width + 6.0),
    "6 right of the button: {:?}",
    at(&shown)
  );
}

/// A tooltip on the button at the window's top left corner.
fn stage_at(tooltip: impl Fn() -> Tooltip + Send + Sync + 'static) -> Stage {
  Stage::new(move |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(4.0)
      .child(tooltip().mount(ctx, copy()))
      .into()
  })
}

#[test]
fn where_there_is_no_room_above_it_is_below() {
  let mut stage = stage_at(|| Tooltip::new(WORDS).open_delay(Duration::ZERO).arrow(true));
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  let (_, y, _, height) = stage.bounds("copy");
  assert!(shown.y >= y + height, "below the button: {:?}", at(&shown));
  // The arrow turned with it: between the button and the box, pointing up at the button.
  stage.pass();
  let (_, arrow_y) = painted_center(&tip(&stage).expect("an arrow"));
  assert!(
    arrow_y > y + height && arrow_y <= shown.y + 0.5,
    "the arrow over the box, under the button: {arrow_y}, the box at {}",
    shown.y
  );
}

/// The middle of a quad as it is painted. A turned quad is its turned corner, turned about that corner.
fn painted_center(quad: &Quad) -> (f32, f32) {
  let (t, half_w, half_h) = (quad.transform, quad.width / 2.0, quad.height / 2.0);
  (
    quad.x + t.a * half_w + t.c * half_h,
    quad.y + t.b * half_w + t.d * half_h,
  )
}

/// The arrow: a square of 12 / √2 in the box's color.
fn tip(stage: &Stage) -> Option<Quad> {
  let side = 12.0 / std::f32::consts::SQRT_2;
  stage.quads().into_iter().find(|quad| {
    rect_color(quad) == Some(light(PaletteColor::Primary)) && close(quad.width, side) && close(quad.height, side)
  })
}

#[test]
fn where_the_window_pushes_the_box_along_the_arrow_still_points_at_the_element() {
  let mut stage = stage_at(|| {
    Tooltip::new("Copy the link to this page")
      .open_delay(Duration::ZERO)
      .placement(Placement::Bottom)
      .arrow(true)
  });
  stage.hover("copy");
  stage.pass();
  let shown = bubble(&stage, "Copy the link to this page").unwrap();
  let (x, _, width, _) = stage.bounds("copy");
  assert!(shown.x >= -0.01, "kept in the window: {:?}", at(&shown));
  let (arrow_x, _) = painted_center(&tip(&stage).expect("an arrow"));
  assert!(
    (arrow_x - (x + width / 2.0)).abs() < 1.0,
    "at the middle of the button, {}, not of the box, {}: {arrow_x}",
    x + width / 2.0,
    shown.x + shown.width / 2.0
  );
}

#[test]
fn an_arrow_stands_between_the_box_and_what_it_describes() {
  let mut stage = stage(|| Tooltip::new(WORDS).open_delay(Duration::ZERO).arrow(true));
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  let (_, y, ..) = stage.bounds("copy");
  assert!(
    close(shown.y + shown.height, y - 6.0 - 6.0),
    "the arrow's 6 between the box and its room: {:?}",
    at(&shown)
  );
}

#[test]
fn a_shortcut_is_after_the_text_in_another_family_in_10() {
  let mut stage = stage(|| {
    Tooltip::new("Toggle sidebar")
      .shortcut("Ctrl+B")
      .open_delay(Duration::ZERO)
  });
  stage.hover("copy");
  let (words, keys) = (
    stage.text_quad("Toggle sidebar").unwrap(),
    stage.text_quad("Ctrl+B").unwrap(),
  );
  assert!(keys.x >= words.x + words.width + 8.0 - 0.5, "8 after the text");
  assert_eq!(stage.text("Ctrl+B").1, 10.0);
  assert_ne!(
    stage.font_of("Ctrl+B"),
    stage.font_of("Toggle sidebar"),
    "the keys are in the mono family, the text is not"
  );
}

#[test]
fn a_long_text_wraps_in_a_box_no_wider_than_200() {
  let long = "Blur radius is in logical pixels and scales with the display.";
  let mut stage = stage(move || Tooltip::new(long).open_delay(Duration::ZERO));
  stage.hover("copy");
  let shown = bubble(&stage, long)
    .or_else(|| {
      // A wrapped text may be painted a line at a time: find the box by its start.
      let start = stage
        .quads()
        .into_iter()
        .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if long.starts_with(text.as_str())))?;
      stage
        .quads()
        .into_iter()
        .filter(|quad| rect_color(quad) == Some(light(PaletteColor::Primary)))
        .find(|quad| quad.x <= start.x && quad.y <= start.y)
    })
    .expect("the long tooltip shows");
  assert!(shown.width <= 200.0 + 0.01, "no wider than 200: {:?}", at(&shown));
  let start = stage
    .quads()
    .into_iter()
    .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if long.starts_with(text.as_str())))
    .unwrap();
  assert!(
    start.x + start.width <= shown.x + shown.width - 10.0 + 0.5,
    "the text wraps inside the box, 10 from its side: {:?} in {:?}",
    at(&start),
    at(&shown)
  );
  // A text that wraps has 8 above it, as the board draws it.
  stage.pass();
  let start = stage
    .quads()
    .into_iter()
    .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if long.starts_with(text.as_str())))
    .unwrap();
  let shown = stage
    .quads()
    .into_iter()
    .filter(|quad| rect_color(quad) == Some(light(PaletteColor::Primary)))
    .find(|quad| quad.x <= start.x && quad.y <= start.y && quad.y + quad.height > start.y)
    .unwrap();
  assert!(
    (start.y - shown.y - 8.0).abs() < 1.0,
    "8 above the text: {}",
    start.y - shown.y
  );
}

#[test]
fn force_open_shows_it_with_nothing_on_the_element_and_disabled_never() {
  let stage = stage(|| Tooltip::new(WORDS).force_open(Some(true)));
  assert!(stage.paints(WORDS));

  let mut stage = stage_disabled();
  stage.hover("copy");
  assert!(!stage.paints(WORDS));
}

fn stage_disabled() -> Stage {
  stage(|| Tooltip::new(WORDS).open_delay(Duration::ZERO).disabled(true))
}

#[test]
fn a_rule_of_the_theme_changes_the_tooltip() {
  let app = App::new();
  app
    .theme()
    .patch_recipe::<Tooltip>(|recipe| recipe.base(TooltipPart::Panel, |s| s.background(PaletteColor::Destructive)));
  let mut stage = Stage::in_app(app, |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(Tooltip::new(WORDS).open_delay(Duration::ZERO).mount(ctx, copy()))
      .into()
  });
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  assert_eq!(rect_color(&shown), Some(light(PaletteColor::Destructive)));
}

#[test]
fn a_theme_gives_the_tooltip_another_anatomy_and_it_still_shows_when_it_should() {
  let app = App::new();
  let renderer: TooltipRenderer = Arc::new(|view: TooltipView| {
    let shouted = view.text.to_uppercase();
    Row::new()
      .part(&view.part(TooltipPart::Panel))
      .child(view.part(TooltipPart::Label).text(&shouted))
      .into()
  });
  app.theme().set_renderer::<Tooltip>(renderer);
  let mut stage = Stage::in_app(app, |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(Tooltip::new(WORDS).open_delay(Duration::ZERO).mount(ctx, copy()))
      .into()
  });
  assert!(!stage.paints("COPY LINK"));
  stage.hover("copy");
  assert!(stage.paints("COPY LINK"));
  assert!(!stage.paints(WORDS));
}

#[cfg(any(feature = "devtools", feature = "mcp"))]
#[test]
fn a_tooltip_names_only_what_nothing_else_names_and_describes_it() {
  let mut stage = Stage::new(|ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .spacing(8.0)
      .child(Tooltip::new("Copy link").mount(ctx, copy()))
      .child(
        Tooltip::new("Settings of the page").mount(
          ctx,
          Button::new("")
            .icon(lurq::ui::icons::SETTINGS)
            .variant(ButtonVariant::Ghost)
            .id("cog"),
        ),
      )
      .into()
  });
  let said = |stage: &mut Stage, id: &str, name: &str| {
    stage
      .tree
      .get_element_by_id_mut(id)
      .and_then(|element| element.description(name))
  };
  // Its label names the button: the tooltip says more of it.
  assert_eq!(said(&mut stage, "copy", "a11y_name"), None, "named by its label");
  assert_eq!(
    said(&mut stage, "copy", "a11y_description").as_deref(),
    Some("Copy link")
  );
  // An icon with no name of its own is named by its tooltip.
  assert_eq!(
    said(&mut stage, "cog", "a11y_name").as_deref(),
    Some("Settings of the page")
  );
}

#[test]
fn a_long_text_with_a_shortcut_wraps_across_the_box_and_the_shortcut_goes_under_it() {
  let long = "Show or hide the sidebar of the window and every panel docked in it.";
  let mut stage = stage(move || Tooltip::new(long).shortcut("Ctrl+Shift+B").open_delay(Duration::ZERO));
  stage.hover("copy");
  stage.pass();
  let keys = stage.text_quad("Ctrl+Shift+B").expect("the shortcut shows");
  let shown = stage
    .quads()
    .into_iter()
    .filter(|quad| rect_color(quad) == Some(light(PaletteColor::Primary)))
    .find(|quad| quad.x <= keys.x && quad.y <= keys.y && quad.x + quad.width >= keys.x + keys.width)
    .expect("the box");
  assert!(shown.width <= 200.0 + 0.01, "no wider than 200: {:?}", at(&shown));
  let start = stage
    .quads()
    .into_iter()
    .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if long.starts_with(text.as_str())))
    .unwrap();
  // The text takes the box's width, not what the shortcut leaves of it.
  assert!(
    start.width > 150.0,
    "across the box: {:?} in {:?}",
    at(&start),
    at(&shown)
  );
  assert!(
    keys.x + keys.width <= shown.x + shown.width - 10.0 + 0.5,
    "the shortcut in the box: {:?} in {:?}",
    at(&keys),
    at(&shown)
  );
  assert!(
    keys.y >= start.y + start.height - 0.5,
    "under the text: {:?} {:?}",
    at(&keys),
    at(&start)
  );
}

#[test]
fn a_close_delay_keeps_it_longer_after_the_pointer_leaves() {
  let mut stage = stage(|| {
    Tooltip::new(WORDS)
      .open_delay(Duration::ZERO)
      .close_delay(Duration::from_millis(400))
  });
  stage.hover("copy");
  assert!(stage.paints(WORDS));
  stage.tree.mouse_move(390.0, 290.0);
  stage.pass();
  after(&mut stage, Duration::from_millis(200));
  assert!(stage.paints(WORDS), "still there within its close delay");
  after(&mut stage, Duration::from_millis(500));
  assert!(!stage.paints(WORDS), "gone after it");
}

#[test]
fn an_offset_stands_it_that_far_from_what_it_describes() {
  let mut stage = stage(|| Tooltip::new(WORDS).open_delay(Duration::ZERO).offset(16.0));
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  let (x, y, width, _) = stage.bounds("copy");
  assert!(
    close(shown.y + shown.height, y - 16.0),
    "16 above the button: {:?}",
    at(&shown)
  );
  assert!(
    close(shown.x + shown.width / 2.0, x + width / 2.0),
    "still centered on it"
  );
}

#[test]
fn a_placement_at_the_start_lines_it_up_with_the_elements_start() {
  let mut stage = stage(|| {
    Tooltip::new("Copy the link to this page")
      .open_delay(Duration::ZERO)
      .placement(Placement::BottomStart)
  });
  stage.hover("copy");
  let shown = bubble(&stage, "Copy the link to this page").unwrap();
  let (x, y, _, height) = stage.bounds("copy");
  assert!(
    close(shown.x, x),
    "at the button's start: {:?}, the button at {x}",
    at(&shown)
  );
  assert!(close(shown.y, y + height + 6.0), "6 under it: {:?}", at(&shown));
}

#[test]
fn a_collision_that_only_clamps_keeps_it_on_its_own_side() {
  let mut stage = stage_at(|| {
    Tooltip::new(WORDS)
      .open_delay(Duration::ZERO)
      .collision(CollisionStrategy::Clamp)
  });
  stage.hover("copy");
  let shown = bubble(&stage, WORDS).unwrap();
  let (_, y, _, height) = stage.bounds("copy");
  assert!(shown.y >= -0.01, "kept in the window: {:?}", at(&shown));
  assert!(shown.y < y + height, "not turned to below the button: {:?}", at(&shown));
}

#[test]
fn a_shadow_on_the_box_is_not_cut_at_the_room_around_it() {
  use lurq::node::box_shadow::BoxShadow;
  for placement in [Placement::Top, Placement::Bottom, Placement::Left, Placement::Right] {
    let stage = stage(move || {
      Tooltip::new(WORDS)
        .placement(placement)
        .force_open(Some(true))
        .style(TooltipPart::Panel, |panel| {
          panel.shadow(BoxShadow::new(0.0, 6.0, 16.0, Color::from_hex("#00000066")))
        })
    });
    let panel = bubble(&stage, WORDS).expect("the tooltip shows");
    let shadows: Vec<Quad> = stage
      .quads()
      .into_iter()
      .filter(|quad| matches!(quad.content, QuadContent::BoxShadow(_)))
      .collect();
    assert_eq!(shadows.len(), 1, "the box's shadow, {placement:?}");
    // The shadow falls 6 under the box and fades over 16 on every side of that.
    let (left, top) = (panel.x - 16.0, panel.y + 6.0 - 16.0);
    let (right, bottom) = (panel.x + panel.width + 16.0, panel.y + panel.height + 6.0 + 16.0);
    let clip = shadows[0].clip;
    assert!(
      !clip.active
        || (clip.x <= left && clip.y <= top && clip.x + clip.width >= right && clip.y + clip.height >= bottom),
      "{placement:?}: the shadow reaches {left},{top} to {right},{bottom} and is cut to {clip:?}"
    );
  }
}

const NAME: &str = "A name";
const ALL: &str = "All about the row";

/// A row with a tooltip, and a name in it whose own shows while it is cut in `room`.
fn row_with_a_name(room: f32) -> Stage {
  Stage::new(move |ctx| {
    let name = ElementRef::new();
    let words = Text::new(NAME)
      .id("name")
      .nowrap()
      .text_overflow(TextOverflow::Elipsis)
      .width(room)
      .ref_element(name.clone());
    let words = Tooltip::new("A name, whole")
      .when_cut(&name)
      .open_delay(Duration::ZERO)
      .mount(ctx, words);
    let row = Row::new().id("row").width(300.0).height(40.0).child(words);
    Column::new()
      .size(400.0, 300.0)
      .padding(60.0)
      .child(Tooltip::new(ALL).open_delay(Duration::ZERO).mount(ctx, row))
      .into()
  })
}

#[test]
fn a_tooltip_with_nothing_to_say_leaves_the_one_around_it() {
  let mut stage = row_with_a_name(100.0);
  stage.hover("row");
  assert!(stage.paints(ALL));
  stage.hover("name");
  assert!(stage.paints(ALL), "the name is whole: its tooltip says nothing");

  let mut stage = row_with_a_name(20.0);
  stage.hover("row");
  assert!(stage.paints(ALL));
  stage.hover("name");
  assert!(stage.paints("A name, whole"));
  assert!(!stage.paints(ALL), "one tooltip at a time");
}

/// A label that counts what `count` says.
struct Counted;

#[derive(Clone, lurq::DevtoolsInspectable)]
struct Count(Signal<usize>);

impl PartialEq for Count {
  fn eq(&self, other: &Self) -> bool {
    self.0.id() == other.0.id()
  }
}

impl Component for Counted {
  type Props = Count;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    Text::new(&format!("{} rows", ctx.props::<Count>().0.get()))
  }
}

#[test]
fn what_is_mounted_in_an_element_stays_as_it_is_while_its_tooltip_comes_and_goes() {
  let count = Signal::new(1);
  let counted = count.clone();
  let mut stage = Stage::new(move |ctx| {
    let label = ctx.mount::<Counted>(Count(counted.clone()));
    let row = Row::new().id("row").size(200.0, 40.0).child(label);
    Column::new()
      .size(400.0, 300.0)
      .padding(100.0)
      .child(Tooltip::new(ALL).open_delay(Duration::ZERO).mount(ctx, row))
      .into()
  });
  count.set(2);
  stage.pass();
  assert!(stage.paints("2 rows"));
  stage.hover("row");
  assert!(stage.paints(ALL) && stage.paints("2 rows"));
  stage.tree.mouse_move(390.0, 290.0);
  after(&mut stage, Duration::from_millis(200));
  assert!(!stage.paints(ALL) && stage.paints("2 rows"));
}

#[test]
fn a_text_gives_way_with_a_tooltip_as_it_does_without() {
  let width_of_the_name = |with_tooltip: bool, limit: ShrinkLimit| {
    let mut stage = Stage::new(move |ctx| {
      let cut = |id: &'static str, order: i32, words: &str| {
        Text::new(words)
          .nowrap()
          .text_overflow(TextOverflow::Elipsis)
          .id(id)
          .min_width(0.0)
          .flex_shrink(1.0)
          .shrink_order(order)
      };
      let name = cut("name", 1, "A name that is long enough").shrink_limit(limit);
      let name: Element = match with_tooltip {
        true => Tooltip::new(NAME).mount(ctx, name),
        false => name.into(),
      };
      Row::new()
        .width(260.0)
        .child(name)
        .child(cut("detail", 0, "And a detail that is long too"))
        .into()
    });
    stage.bounds("name").2
  };
  for limit in [ShrinkLimit::MinSize, ShrinkLimit::ContentOr(100.0)] {
    let (with, without) = (width_of_the_name(true, limit), width_of_the_name(false, limit));
    assert!(close(with, without), "{limit:?}: {with} with, {without} without");
  }

  // One that takes the room left takes it with a tooltip too.
  let mut stage = Stage::new(|ctx| {
    let name = Tooltip::new(NAME).mount(ctx, Text::new(NAME).id("name").flex(1.0));
    Row::new().width(260.0).child(name).into()
  });
  assert!(close(stage.bounds("name").2, 260.0), "{:?}", stage.bounds("name"));
}

/// The side the tooltip that says `text` is drawn for, by the edge of its box its arrow is on, and the box's left,
/// top, right and bottom.
fn stands(stage: &Stage, text: &str) -> (TooltipSide, [f32; 4]) {
  let (x, y, width, height) = at(&bubble(stage, text).expect("it shows"));
  let (right, bottom) = (x + width, y + height);
  let arrow = 12.0 / std::f32::consts::SQRT_2;
  let side = stage
    .quads()
    .iter()
    .filter(|quad| {
      rect_color(quad) == Some(light(PaletteColor::Primary)) && close(quad.width, arrow) && close(quad.height, arrow)
    })
    .map(painted_center)
    .find_map(|(to_x, to_y)| {
      let (along_x, along_y) = (to_x > x && to_x < right, to_y > y && to_y < bottom);
      match () {
        _ if along_x && close(to_y, bottom) => Some(TooltipSide::Top),
        _ if along_x && close(to_y, y) => Some(TooltipSide::Bottom),
        _ if along_y && close(to_x, right) => Some(TooltipSide::Left),
        _ if along_y && close(to_x, x) => Some(TooltipSide::Right),
        _ => None,
      }
    })
    .expect("an arrow on an edge of the box");
  (side, [x, y, right, bottom])
}

/// In each of the first frames of a window of 400 by 300, in which a tooltip with an arrow and an offset of 40 is open
/// from the start on an element at `x`, `y` of `width` by `height`, it is drawn for `side`, and that edge of its box
/// (left, top, right, bottom) is at `place`.
fn assert_first_frames(
  (placement, collision): (Placement, CollisionStrategy),
  (x, y, width, height): (f32, f32, f32, f32),
  side: TooltipSide,
  (edge, place): (usize, f32),
) {
  let mut stage = Stage::first_frame(400.0, 300.0, move |ctx| {
    let element = Tooltip::new(WORDS)
      .arrow(true)
      .offset(40.0)
      .placement(placement)
      .collision(collision)
      .force_open(Some(true))
      .mount(ctx, Column::new().size(width, height));
    Stack::new()
      .size(400.0, 300.0)
      .child(Column::new().absolute(x, y, width, height).child(element))
      .into()
  });
  for frame in 0..4 {
    let (drawn_for, edges) = stands(&stage, WORDS);
    assert_eq!(drawn_for, side, "{placement:?}, frame {frame}: {edges:?}");
    assert!(
      close(edges[edge], place),
      "{placement:?}, frame {frame}: {edges:?}, and not at {place}"
    );
    stage.frame();
  }
}

#[test]
fn pushed_into_the_window_it_stays_drawn_for_its_side_on_every_side() {
  use TooltipSide::{Bottom, Left, Right, Top};
  // The element's middle is out of the window, away from the side the tooltip is on.
  for (placement, element, side, edge) in [
    (Placement::Top, (0.0, -4700.0, 200.0, 5000.0), Top, (1, 40.0)),
    (Placement::Bottom, (0.0, 0.0, 200.0, 5000.0), Bottom, (3, 260.0)),
    (Placement::Left, (-4600.0, 0.0, 5000.0, 200.0), Left, (0, 40.0)),
    (Placement::Right, (0.0, 0.0, 5000.0, 200.0), Right, (2, 360.0)),
  ] {
    assert_first_frames((placement, CollisionStrategy::Clamp), element, side, edge);
  }
}

#[test]
fn flipped_its_arrow_is_on_its_other_edge_from_its_first_frame() {
  use TooltipSide::{Bottom, Left, Right, Top};
  for (placement, element, side, edge) in [
    (Placement::Top, (150.0, 10.0, 80.0, 30.0), Bottom, (1, 86.0)),
    (Placement::Bottom, (150.0, 260.0, 80.0, 30.0), Top, (3, 214.0)),
    (Placement::Left, (10.0, 100.0, 40.0, 30.0), Right, (0, 96.0)),
    (Placement::Right, (350.0, 100.0, 40.0, 30.0), Left, (2, 304.0)),
  ] {
    assert_first_frames((placement, CollisionStrategy::FlipThenClamp), element, side, edge);
  }
}

#[test]
fn two_hung_on_one_element_are_each_drawn_for_their_own_side() {
  for (top, side) in [(100.0, TooltipSide::Top), (10.0, TooltipSide::Bottom)] {
    let anchor = ElementRef::new();
    let mut stage = Stage::first_frame(400.0, 300.0, move |_| {
      let tooltip = |text: &str, placement| Tooltip::new(text).arrow(true).placement(placement).hang(&anchor, true);
      Column::new()
        .size(400.0, 300.0)
        .padding_top(top)
        .align_items(Alignment::Center)
        .child(Row::new().size(80.0, 30.0).ref_element(anchor.clone()))
        .child(tooltip("The one", Placement::Top))
        .child(tooltip("The other", Placement::Right))
        .into()
    });
    for frame in 0..4 {
      let sides = (stands(&stage, "The one").0, stands(&stage, "The other").0);
      assert_eq!(sides, (side, TooltipSide::Right), "{top} from the top, frame {frame}");
      stage.frame();
    }
  }
}
