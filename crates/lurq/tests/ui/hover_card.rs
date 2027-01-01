//! A hover card: its panel against the board, where it stands under what it
//! is about, its delays, the pointer crossing to it, the keyboard's focus and
//! Tab through its controls, Escape, its arrow on either side, and a theme's
//! rules and renderer.

use std::{
  sync::Arc,
  time::{Duration, Instant},
};

use lurq::{
  animation::{AnimatableProperty, AnimatableValue, Animation, Keyframes, KeyframesId},
  app::{
    App,
    component::Component,
    ctx::{CollisionStrategy, Ctx},
    theme::{PaletteColor, ShadowStyle, Theme, ThemePalette},
  },
  components::{Column, Placement, Rect, Row, ScrollVertical, Stack, Text},
  core::Signal,
  layout::{
    Alignment,
    layout_kind::ScrollState,
    quad::{Quad, QuadContent},
  },
  node::{BoxShadowValue, Element, color::Color},
  ui::{Button, ButtonVariant, Case, HoverCard, HoverCardPart, HoverCardRenderer, HoverCardView, Link, icons},
};

use super::stage::Stage;

const NAME: &str = "@lurq";
const LINE: &str = "A Rust UI toolkit with GPU-backed rendering.";
const JOINED: &str = "Joined March 2024";

fn light(role: PaletteColor) -> Color {
  ThemePalette::light().get(role)
}

fn rect_color(quad: &Quad) -> Option<Color> {
  match quad.content {
    QuadContent::Rect { color, .. } if color.a() > 0 => Some(color),
    _ => None,
  }
}

fn close(a: f32, b: f32) -> bool {
  (a - b).abs() < 0.5
}

/// The board's card: the name, the line and a fact.
fn card() -> HoverCard {
  HoverCard::new()
    .title(NAME)
    .description(LINE)
    .fact(JOINED, icons::CALENDAR_DAYS)
    .id("card")
}

/// The button the card is about: outlined, so that its fill is not the card's.
fn author() -> Button {
  Button::new("Author").variant(ButtonVariant::Outline).id("author")
}

/// `card` on the button, in the middle of the window's width and `top` from its top, and a button after it.
fn stage_at(top: f32, card: impl Fn() -> HoverCard + Send + Sync + 'static) -> Stage {
  Stage::new(move |ctx: &mut Ctx| -> Element {
    Column::new()
      .size(400.0, 300.0)
      .padding_top(top)
      .align_items(Alignment::Center)
      .child(card().mount(ctx, author()))
      .child(Button::new("Next").variant(ButtonVariant::Outline).id("next"))
      .into()
  })
}

fn stage(card: impl Fn() -> HoverCard + Send + Sync + 'static) -> Stage {
  stage_at(40.0, card)
}

/// The card's panel: the smallest fill around its title.
fn panel(stage: &Stage) -> Option<Quad> {
  let words = stage.text_quad(NAME)?;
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

/// The edge painted around `quad`: on the quad itself, or, where the box holds something, on a quad of its own
/// over what it holds.
fn edge_of(stage: &Stage, quad: &Quad) -> Option<(Color, f32)> {
  let same = |other: &Quad| {
    close(other.x, quad.x)
      && close(other.y, quad.y)
      && close(other.width, quad.width)
      && close(other.height, quad.height)
  };
  quad
    .border
    .and_then(|border| border.top)
    .or_else(|| {
      stage
        .quads()
        .into_iter()
        .filter(|other| same(other))
        .find_map(|other| other.border.and_then(|border| border.top))
    })
    .map(|side| (side.color, side.width))
}

/// Lets the timers run `later` from now, and paints.
fn after(stage: &mut Stage, later: Duration) {
  stage.tree.tick_timers_at(Instant::now() + later);
  stage.pass();
}

fn focused(stage: &Stage) -> Option<String> {
  stage
    .tree
    .focused_element()
    .and_then(|element| element.id().map(str::to_owned))
}

#[test]
fn it_opens_under_what_the_pointer_rests_on_after_its_delay() {
  let mut stage = stage(card);
  stage.hover("author");
  assert!(!stage.paints(NAME), "not before its delay");
  after(&mut stage, Duration::from_millis(450));
  assert!(stage.paints(NAME), "after the theme's slower duration, 400");

  let shown = panel(&stage).expect("the panel");
  let (x, y, width, height) = stage.bounds("author");
  assert_eq!(rect_color(&shown), Some(light(PaletteColor::Popover)));
  assert!(close(shown.width, 300.0), "300 wide: {}", shown.width);
  assert!(
    close(shown.y, y + height + 8.0),
    "8 under the button: {}, the button's bottom at {}",
    shown.y,
    y + height
  );
  assert!(
    close(shown.x + shown.width / 2.0, x + width / 2.0),
    "centered on the button"
  );
  let (color, width) = edge_of(&stage, &shown).expect("an edge");
  assert_eq!(color, light(PaletteColor::Border));
  assert!(close(width, 1.0));
}

#[test]
fn its_text_is_as_the_board_draws_it() {
  let mut stage = stage(|| card().force_open(Some(true)));
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (name, line, joined) = (
    stage.text_quad(NAME).unwrap(),
    stage
      .quads()
      .into_iter()
      .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if !text.is_empty() && LINE.starts_with(text.as_str())))
      .unwrap(),
    stage.text_quad(JOINED).unwrap(),
  );
  assert!(close(name.x - shown.x, 16.0), "16 in from the panel's side");
  assert!(close(name.y - shown.y, 16.0), "16 down from its top");
  assert_eq!(stage.text(NAME).1, 14.0);
  assert!(line.y >= name.y + name.height + 6.0 - 0.5, "the line 6 under the name");
  assert!(joined.y > line.y, "the fact under the line");
  assert_eq!(stage.text(JOINED), (light(PaletteColor::MutedForeground), 12.0));
}

#[test]
fn media_stands_12_before_the_text() {
  let mut stage = stage(|| {
    card()
      .media(Row::new().size(40.0, 40.0).background(PaletteColor::Muted).id("avatar"))
      .force_open(Some(true))
  });
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (ax, ay, aw, _) = stage.bounds("avatar");
  assert!(
    close(ax - shown.x, 16.0) && close(ay - shown.y, 16.0),
    "at the panel's start"
  );
  let name = stage.text_quad(NAME).unwrap();
  assert!(close(name.x, ax + aw + 12.0), "the text 12 after the media");
}

#[test]
fn the_pointer_can_cross_to_the_card_and_it_closes_a_moment_after_leaving_both() {
  let mut stage = stage(|| card().open_delay(Duration::ZERO));
  stage.hover("author");
  assert!(stage.paints(NAME));

  // Across the room between them.
  let (x, y, width, height) = stage.bounds("author");
  stage.tree.mouse_move(x + width / 2.0, y + height + 4.0);
  stage.pass();
  after(&mut stage, Duration::from_millis(100));
  assert!(stage.paints(NAME), "the room between them is the card's");

  let shown = panel(&stage).unwrap();
  stage
    .tree
    .mouse_move(shown.x + shown.width / 2.0, shown.y + shown.height / 2.0);
  stage.pass();
  after(&mut stage, Duration::from_millis(500));
  assert!(stage.paints(NAME), "the pointer is on it");

  stage.tree.mouse_move(5.0, 295.0);
  stage.pass();
  assert!(stage.paints(NAME), "it stays for its close delay");
  after(&mut stage, Duration::from_millis(300));
  assert!(!stage.paints(NAME), "the pointer left both");
}

#[test]
fn the_keyboards_focus_opens_it_at_once_and_tab_goes_through_its_controls_and_on() {
  let mut stage = stage(|| card().child(Button::new("Follow").variant(ButtonVariant::Outline).id("follow")));
  stage.key("Tab");
  assert_eq!(focused(&stage).as_deref(), Some("author"));
  assert!(stage.paints(NAME), "the focus opens it with no delay");
  stage.pass();
  assert_eq!(
    focused(&stage).as_deref(),
    Some("author"),
    "the focus is not moved into it as it opens"
  );

  stage.key("Tab");
  assert_eq!(
    focused(&stage).as_deref(),
    Some("follow"),
    "from the button into the card"
  );
  assert!(stage.paints(NAME), "the focus in the card keeps it open");

  stage.key("Tab");
  assert_eq!(
    focused(&stage).as_deref(),
    Some("next"),
    "on to what follows the button"
  );
  assert!(!stage.paints(NAME), "the focus left both");
}

#[test]
fn escape_closes_it_and_the_focus_goes_back_to_what_it_is_about() {
  let mut stage = stage(|| card().child(Link::new("Profile").id("profile")));
  stage.key("Tab");
  stage.key("Tab");
  assert_eq!(focused(&stage).as_deref(), Some("profile"));
  stage.key("Escape");
  stage.pass();
  assert!(!stage.paints(NAME), "Escape closes it");
  assert_eq!(focused(&stage).as_deref(), Some("author"), "back to the button");
  stage.pass();
  assert!(!stage.paints(NAME), "and it stays closed while the focus stays");
}

#[test]
fn escape_closes_what_the_pointer_opened_until_the_pointer_comes_again() {
  let mut stage = stage(|| card().open_delay(Duration::ZERO));
  stage.hover("author");
  stage.key("Escape");
  assert!(!stage.paints(NAME));
  stage.tree.mouse_move(5.0, 295.0);
  stage.pass();
  stage.hover("author");
  assert!(stage.paints(NAME), "it opens again when the pointer comes again");
}

#[test]
fn one_card_of_the_pointer_shows_at_a_time() {
  let mut stage = Stage::new(|ctx| {
    Row::new()
      .size(400.0, 300.0)
      .padding(40.0)
      .spacing(40.0)
      .child(
        HoverCard::new()
          .title("First")
          .open_delay(Duration::ZERO)
          .mount(ctx, Button::new("A").variant(ButtonVariant::Outline).id("a")),
      )
      .child(
        HoverCard::new()
          .title("Second")
          .open_delay(Duration::ZERO)
          .mount(ctx, Button::new("B").variant(ButtonVariant::Outline).id("b")),
      )
      .into()
  });
  stage.hover("a");
  assert!(stage.paints("First"));
  stage.hover("b");
  assert!(stage.paints("Second"));
  assert!(!stage.paints("First"), "the one before goes at once");
}

/// The arrow: a square of 18 / √2 in the panel's color.
fn tip(stage: &Stage) -> Option<Quad> {
  let side = 18.0 / std::f32::consts::SQRT_2;
  stage.quads().into_iter().find(|quad| {
    rect_color(quad) == Some(light(PaletteColor::Popover)) && close(quad.width, side) && close(quad.height, side)
  })
}

/// The middle of a quad as it is painted. A turned quad is its turned corner, turned about that corner.
fn painted_center(quad: &Quad) -> (f32, f32) {
  let (t, half_w, half_h) = (quad.transform, quad.width / 2.0, quad.height / 2.0);
  (
    quad.x + t.a * half_w + t.c * half_h,
    quad.y + t.b * half_w + t.d * half_h,
  )
}

#[test]
fn its_arrow_with_its_edge_stands_between_the_panel_and_the_button() {
  let mut stage = stage(|| card().arrow(true).force_open(Some(true)));
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (x, y, width, height) = stage.bounds("author");
  assert!(
    close(shown.y, y + height + 8.0 + 9.0),
    "the arrow's 9 between the panel and its room: {}",
    shown.y
  );
  let arrow = tip(&stage).expect("an arrow");
  let (color, _) = edge_of(&stage, &arrow).expect("the arrow has the panel's edge");
  assert_eq!(color, light(PaletteColor::Border));
  let (arrow_x, arrow_y) = painted_center(&arrow);
  assert!(
    close(arrow_x, x + width / 2.0),
    "at the middle of the button: {arrow_x}"
  );
  assert!(
    arrow_y > y + height && arrow_y <= shown.y + 1.5,
    "over the panel's edge, under the button: {arrow_y}, the panel at {}",
    shown.y
  );
}

#[test]
fn where_there_is_no_room_under_it_it_is_above_and_its_arrow_turns() {
  let mut stage = stage_at(230.0, || card().arrow(true).force_open(Some(true)));
  // An overlay is kept in the window, not in the root: the stage's window is 800 by 600 unless it is made the
  // scene's size, and under a button 230 down a window of 600 has room for the card.
  stage.tree.resize(400, 300);
  stage.pass();
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (_, y, ..) = stage.bounds("author");
  assert!(
    shown.y + shown.height <= y,
    "above the button: {:?}",
    (shown.y, shown.height)
  );
  let (_, arrow_y) = painted_center(&tip(&stage).expect("an arrow"));
  assert!(
    arrow_y < y && arrow_y >= shown.y + shown.height - 1.5,
    "under the panel, over the button: {arrow_y}"
  );
}

#[test]
fn it_has_the_medium_shadow_and_a_disabled_one_never_opens() {
  let theme = Theme::new();
  let panel_style = theme
    .resolve::<HoverCard>(&Case::new(), None)
    .part(HoverCardPart::Panel)
    .rest();
  assert!(matches!(
    panel_style.shadow,
    Some(BoxShadowValue::Theme(ShadowStyle::Md))
  ));

  let mut stage = stage(|| card().open_delay(Duration::ZERO).disabled(true));
  stage.hover("author");
  assert!(!stage.paints(NAME));
}

#[test]
fn a_rule_of_the_theme_changes_the_card() {
  let app = App::new();
  app
    .theme()
    .patch_recipe::<HoverCard>(|recipe| recipe.base(HoverCardPart::Panel, |s| s.background(PaletteColor::Destructive)));
  let mut stage = Stage::in_app(app, |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding_top(40.0)
      .align_items(Alignment::Center)
      .child(card().force_open(Some(true)).mount(ctx, author()))
      .into()
  });
  stage.pass();
  assert_eq!(
    rect_color(&panel(&stage).unwrap()),
    Some(light(PaletteColor::Destructive))
  );
}

#[test]
fn a_theme_gives_the_card_another_anatomy_and_it_still_opens_when_it_should() {
  let app = App::new();
  let renderer: HoverCardRenderer = Arc::new(|view: HoverCardView| {
    let shouted = view.title.as_deref().unwrap_or_default().to_uppercase();
    Row::new()
      .part(&view.part(HoverCardPart::Panel))
      .child(view.part(HoverCardPart::Title).text(&shouted))
      .into()
  });
  app.theme().set_renderer::<HoverCard>(renderer);
  let mut stage = Stage::in_app(app, |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding_top(40.0)
      .align_items(Alignment::Center)
      .child(card().open_delay(Duration::ZERO).mount(ctx, author()))
      .into()
  });
  assert!(!stage.paints("@LURQ"));
  stage.hover("author");
  assert!(stage.paints("@LURQ"));
  assert!(!stage.paints(NAME));
}

#[test]
fn placed_at_the_start_it_lines_up_with_the_buttons_start() {
  let mut stage = Stage::new(|ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding(40.0)
      .child(
        card()
          .placement(Placement::BottomStart)
          .force_open(Some(true))
          .mount(ctx, author()),
      )
      .into()
  });
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (x, ..) = stage.bounds("author");
  assert!(close(shown.x, x), "{} and {x}", shown.x);
}

/// Where the text of the card's fact `JOINED` starts, from the panel's start, with the card `card` makes.
fn fact_start(card: impl Fn() -> HoverCard + Send + Sync + 'static) -> f32 {
  let mut stage = stage(move || card().force_open(Some(true)));
  stage.pass();
  let shown = panel(&stage).unwrap();
  stage.text_quad(JOINED).unwrap().x - shown.x
}

#[test]
fn a_fact_is_its_text_and_its_icon_or_none_and_facts_adds_several() {
  let with_icon = fact_start(|| HoverCard::new().title(NAME).fact(JOINED, icons::CALENDAR_DAYS));
  let without = fact_start(|| HoverCard::new().title(NAME).fact(JOINED, None));
  assert!(
    close(without, 16.0),
    "with no icon its text is at the panel's padding: {without}"
  );
  assert!(
    close(with_icon, 16.0 + 14.0 + 6.0),
    "an icon of 14 and 6 before its text: {with_icon}"
  );

  let mut stage = stage(|| {
    HoverCard::new()
      .title(NAME)
      .facts([(JOINED, icons::CALENDAR_DAYS), ("2.4 MB", icons::FILE)])
      .force_open(Some(true))
  });
  stage.pass();
  let (joined, size) = (stage.text_quad(JOINED).unwrap(), stage.text_quad("2.4 MB").unwrap());
  assert!(close(joined.y, size.y), "in one row");
  assert!(size.x > joined.x + joined.width, "in the order given");
}

#[test]
fn its_label_is_what_tooling_calls_it_and_its_title_where_it_has_none() {
  let app = App::new();
  let renderer: HoverCardRenderer = Arc::new(|view: HoverCardView| {
    Row::new()
      .part(&view.part(HoverCardPart::Panel))
      .child(
        view
          .part(HoverCardPart::Title)
          .text(&format!("called {}", view.label.as_deref().unwrap_or("nothing"))),
      )
      .into()
  });
  app.theme().set_renderer::<HoverCard>(renderer);
  let mut stage = Stage::in_app(app, |ctx| {
    Column::new()
      .size(400.0, 300.0)
      .padding_top(40.0)
      .spacing(120.0)
      .align_items(Alignment::Center)
      .child(HoverCard::new().title(NAME).force_open(Some(true)).mount(ctx, author()))
      .child(
        HoverCard::new()
          .title(NAME)
          .label("The author of lurq")
          .force_open(Some(true))
          .mount(ctx, Button::new("Other").id("other")),
      )
      .into()
  });
  stage.pass();
  assert!(stage.paints("called @lurq"), "by its title");
  assert!(stage.paints("called The author of lurq"), "by its label");
}

#[test]
fn an_offset_stands_it_that_far_from_what_it_is_about() {
  let mut stage = stage(|| card().offset(20.0).force_open(Some(true)));
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (_, y, _, height) = stage.bounds("author");
  assert!(close(shown.y, y + height + 20.0), "20 under the button: {}", shown.y);
}

#[test]
fn a_collision_that_only_clamps_keeps_it_on_its_own_side() {
  let mut stage = stage_at(230.0, || {
    card().collision(CollisionStrategy::Clamp).force_open(Some(true))
  });
  stage.tree.resize(400, 300);
  stage.pass();
  stage.pass();
  let shown = panel(&stage).unwrap();
  let (_, y, ..) = stage.bounds("author");
  assert!(
    shown.y + shown.height > y,
    "not turned to above the button: {:?}",
    (shown.y, shown.height)
  );
  assert!(shown.y + shown.height <= 300.0 + 0.5, "kept in the window");
}

#[test]
fn a_card_the_pointer_passes_through_goes_as_the_pointer_leaves_and_what_it_covers_is_pressed() {
  let pressed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
  let told = pressed.clone();
  let mut stage = Stage::new(move |ctx: &mut Ctx| -> Element {
    let told = told.clone();
    Column::new()
      .size(400.0, 300.0)
      .padding_top(40.0)
      .align_items(Alignment::Center)
      .child(
        card()
          .open_delay(Duration::ZERO)
          .pass_through(true)
          .mount(ctx, author()),
      )
      .child(
        Button::new("Next")
          .variant(ButtonVariant::Outline)
          .id("next")
          .on_click(move |_| {
            told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
          }),
      )
      .into()
  });
  stage.hover("author");
  assert!(stage.paints(NAME));
  let shown = panel(&stage).unwrap();
  let (nx, ny) = stage.center("next");
  assert!(
    shown.y <= ny && ny <= shown.y + shown.height && shown.x <= nx && nx <= shown.x + shown.width,
    "the card covers the button under the author"
  );

  // Through the card, onto the button under it: the card goes at once, and the press is the button's.
  stage.click("next");
  assert!(
    !stage.paints(NAME),
    "it went as the pointer left the author, with no delay"
  );
  assert_eq!(pressed.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn a_card_the_pointer_passes_through_takes_no_pointer_while_it_shows() {
  let mut stage = stage(|| card().open_delay(Duration::ZERO).pass_through(true));
  stage.hover("author");
  let shown = panel(&stage).unwrap();
  // The pointer over the card: the card is not under it, the window is.
  stage
    .tree
    .mouse_move(shown.x + shown.width / 2.0, shown.y + shown.height - 4.0);
  stage.pass();
  after(&mut stage, Duration::from_millis(500));
  assert!(!stage.paints(NAME), "the card is not hovered: it went with the pointer");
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
    Row::new()
      .size(200.0, 40.0)
      .child(Text::new(&format!("{} stars", ctx.props::<Count>().0.get())))
  }
}

#[test]
fn what_is_mounted_in_the_element_stays_as_it_is_while_the_card_comes_and_goes() {
  // The component in an element of the app's, and the component's root the element itself.
  for in_a_row in [true, false] {
    let count = Signal::new(1);
    let counted = count.clone();
    let mut stage = Stage::new(move |ctx| {
      let label = ctx.mount::<Counted>(Count(counted.clone()));
      let element: Element = match in_a_row {
        true => Row::new().id("author").child(label).into(),
        false => label.id("author"),
      };
      Column::new()
        .size(400.0, 300.0)
        .padding_top(40.0)
        .align_items(Alignment::Center)
        .child(card().open_delay(Duration::ZERO).mount(ctx, element))
        .into()
    });
    count.set(2);
    stage.pass();
    assert!(stage.paints("2 stars"));
    stage.hover("author");
    assert!(
      stage.paints(NAME) && stage.paints("2 stars"),
      "the card came, in a row: {in_a_row}"
    );
    count.set(3);
    stage.pass();
    assert!(stage.paints(NAME) && stage.paints("3 stars"));
    stage.key("Escape");
    assert!(
      !stage.paints(NAME) && stage.paints("3 stars"),
      "the card went, in a row: {in_a_row}"
    );
  }
}

/// A card with an offset of 40 around a box with the id `inside`, which is 16 in from the panel's corner.
fn boxed(placement: Placement, collision: CollisionStrategy) -> HoverCard {
  HoverCard::new()
    .child(Rect::new(40.0, 20.0).id("inside"))
    .placement(placement)
    .collision(collision)
    .offset(40.0)
    .force_open(Some(true))
}

/// Where the card's panel is in the last frame and the three after it.
fn places(stage: &mut Stage) -> Vec<(f32, f32)> {
  (0..4)
    .map(|frame| {
      if frame > 0 {
        stage.frame();
      }
      let (x, y, ..) = stage.bounds("inside");
      (x - 16.0, y - 16.0)
    })
    .collect()
}

/// Where the panel of a [`boxed`] card is in the first frames of a window of 400 by 300, open from the start on an
/// element at `x`, `y` of `width` by `height`.
fn first_places(
  placement: Placement,
  collision: CollisionStrategy,
  (x, y, width, height): (f32, f32, f32, f32),
) -> Vec<(f32, f32)> {
  let mut stage = Stage::first_frame(400.0, 300.0, move |ctx| {
    let element = boxed(placement, collision).mount(ctx, Column::new().size(width, height));
    Stack::new()
      .size(400.0, 300.0)
      .child(Column::new().absolute(x, y, width, height).child(element))
      .into()
  });
  places(&mut stage)
}

#[test]
fn pushed_into_the_window_over_a_tall_element_that_is_scrolled_it_does_not_jump_by_its_offset() {
  for (height, top) in [(5000.0, -4700.0), (700.0, -400.0), (5000.0, -2350.0), (5000.0, -100.0)] {
    let (state, shown) = (ScrollState::new(), Signal::new(false));
    let mut stage = {
      let (state, shown) = (state.clone(), shown.clone());
      Stage::first_frame(400.0, 300.0, move |ctx| {
        let element = boxed(Placement::TopStart, CollisionStrategy::Clamp)
          .force_open(Some(shown.get()))
          .mount(ctx, Column::new().id("tall").width(200.0).height(height));
        ScrollVertical::new(Column::new().child(element))
          .with_scroll_state(state.clone())
          .size(400.0, 300.0)
          .into()
      })
    };
    state.set_scroll(0.0, -top);
    stage.frame();
    assert_eq!(stage.bounds("tall").1, top);
    shown.set(true);
    stage.frame();
    let tops: Vec<f32> = places(&mut stage).into_iter().map(|(_, y)| y).collect();
    assert_eq!(tops, [0.0; 4], "{height} high, its top at {top}");
  }
}

#[test]
fn pushed_into_the_window_it_keeps_its_offset_toward_what_it_is_about_on_every_side() {
  // The panel is 300 by 52. The element's middle is out of the window, away from the side the card is on.
  let sides = [
    (Placement::TopStart, (0.0, -4700.0, 200.0, 5000.0), (0.0, 0.0)),
    (Placement::BottomStart, (0.0, 0.0, 200.0, 5000.0), (0.0, 248.0)),
    (Placement::LeftStart, (-4600.0, 0.0, 5000.0, 200.0), (0.0, 0.0)),
    (Placement::RightStart, (0.0, 0.0, 5000.0, 200.0), (100.0, 0.0)),
  ];
  assert_eq!(
    sides.map(|(placement, element, _)| first_places(placement, CollisionStrategy::Clamp, element)),
    sides.map(|(.., place)| vec![place; 4])
  );
}

#[test]
fn flipped_its_offset_is_on_its_other_edge_from_its_first_frame() {
  for (placement, element, place) in [
    (Placement::TopStart, (50.0, 10.0, 80.0, 30.0), (50.0, 80.0)),
    (Placement::BottomStart, (50.0, 260.0, 80.0, 30.0), (50.0, 168.0)),
    (Placement::LeftStart, (10.0, 50.0, 40.0, 30.0), (90.0, 50.0)),
    (Placement::RightStart, (350.0, 50.0, 40.0, 30.0), (10.0, 50.0)),
  ] {
    assert_eq!(
      first_places(placement, CollisionStrategy::FlipThenClamp, element),
      [place; 4],
      "{placement:?}"
    );
  }
}

#[test]
fn it_goes_to_the_other_side_and_back_as_what_it_is_about_moves() {
  let top = Signal::new(150.0_f32);
  let mut stage = {
    let top = top.clone();
    Stage::first_frame(400.0, 300.0, move |ctx| {
      let element =
        boxed(Placement::TopStart, CollisionStrategy::FlipThenClamp).mount(ctx, Row::new().size(80.0, 30.0));
      Column::new()
        .size(400.0, 300.0)
        .padding_top(top.get())
        .child(element)
        .into()
    })
  };
  assert_eq!(places(&mut stage), [(0.0, 58.0); 4], "over it");
  top.set(20.0);
  stage.frame();
  assert_eq!(places(&mut stage), [(0.0, 90.0); 4], "no room over it: under it");
  top.set(150.0);
  stage.frame();
  assert_eq!(places(&mut stage), [(0.0, 58.0); 4], "over it again");
}

#[test]
fn while_something_in_it_leaves_its_offset_is_on_the_side_it_is_on() {
  const GOES: KeyframesId = KeyframesId::new(31);
  let held = Signal::new(true);
  let mut stage = {
    let held = held.clone();
    Stage::first_frame(400.0, 300.0, move |ctx| {
      let mut content = Column::new()
        .presence()
        .child(Rect::new(40.0, 20.0).id("inside").key("stays"));
      if held.get() {
        content = content.child(
          Rect::new(40.0, 60.0)
            .key("leaves")
            .exit_animation(Animation::new(GOES).duration_ms(200).linear()),
        );
      }
      let card = HoverCard::new()
        .child(content)
        .placement(Placement::TopStart)
        .offset(40.0)
        .force_open(Some(true));
      Column::new()
        .size(400.0, 300.0)
        .padding_top(100.0)
        .child(card.mount(ctx, Row::new().size(80.0, 30.0)))
        .into()
    })
  };
  stage.tree.register_keyframes(
    Keyframes::new(GOES)
      .frame(0.0, |frame| {
        frame.set(AnimatableProperty::Opacity, AnimatableValue::Float(1.0));
      })
      .frame(1.0, |frame| {
        frame.set(AnimatableProperty::Opacity, AnimatableValue::Float(0.0));
      }),
  );
  // The panel is 112 high with the two, which has no room over the element, and 52 with the one.
  assert_eq!(places(&mut stage), [(0.0, 170.0); 4], "under it");
  held.set(false);
  stage.frame();
  assert_eq!(
    places(&mut stage),
    [(0.0, 170.0); 4],
    "as high as it was while one leaves"
  );
  stage.pass();
  assert_eq!(places(&mut stage), [(0.0, 8.0); 4], "over it once that is gone");
}
