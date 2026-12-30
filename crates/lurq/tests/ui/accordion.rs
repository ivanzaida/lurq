//! A collapsible and an accordion: their headers and lines against the board, what a press or a key opens and
//! closes, a disabled one, the height an item opens and closes with, and a theme's other anatomy.

use std::{
  sync::{Arc, Mutex},
  time::Duration,
};

use lurq::{
  app::{
    App,
    events::MouseButton,
    theme::{PaletteColor, ThemePalette},
  },
  components::{Button, Column, Row},
  core::Signal,
  layout::quad::{Quad, QuadContent},
  node::color::Color,
  ui::{
    Accordion, AccordionItem, AccordionPart, Collapsible, CollapsiblePart, CollapsibleRenderer, CollapsibleView,
    Interaction, Recipe,
  },
};

use super::stage::Stage;

const CHEVRON_DOWN: &str = "\u{E019}";
const CHEVRON_UP: &str = "\u{E01C}";
const CHEVRONS_VERTICAL: &str = "\u{E01D}";

const GPU: &str = "Is lurq GPU-accelerated?";
const DARK: &str = "Does it support dark mode?";
const THEME: &str = "Can I bring my own theme?";
const GPU_ANSWER: &str = "Yes, through wgpu.";
const DARK_ANSWER: &str = "Every theme has two appearances.";
const THEME_ANSWER: &str = "Yes: a theme is a value.";

fn light(role: PaletteColor) -> Color {
  ThemePalette::light().get(role)
}

fn items() -> [AccordionItem<u8>; 3] {
  [
    AccordionItem::text(0, GPU, GPU_ANSWER),
    AccordionItem::text(1, DARK, DARK_ANSWER),
    AccordionItem::text(2, THEME, THEME_ANSWER),
  ]
}

/// The questions of the board, one open at a time, 360 wide.
fn faq(open: &Signal<Option<u8>>) -> Stage {
  let open = open.clone();
  Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(
        Accordion::optional(open.clone(), items())
          .style(AccordionPart::Root, |s| s.width(360.0))
          .id("faq"),
      )
      .into()
  })
}

/// A press of the pointer on the text `content`: a header is pressed by its label.
fn press(stage: &mut Stage, content: &str) {
  let quad = stage
    .text_quad(content)
    .unwrap_or_else(|| panic!("{content:?} should be painted"));
  let (x, y) = (quad.x + quad.width / 2.0, quad.y + quad.height / 2.0);
  stage.tree.mouse_move(x, y);
  stage.tree.mouse_down(x, y, MouseButton::Left);
  stage.tree.mouse_up(x, y, MouseButton::Left);
  stage.pass();
}

fn top(stage: &Stage, content: &str) -> f32 {
  stage
    .text_quad(content)
    .unwrap_or_else(|| panic!("{content:?} should be painted"))
    .y
}

fn count(stage: &Stage, content: &str) -> usize {
  stage
    .quads()
    .iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == content))
    .count()
}

/// The lines under the items: a border along the bottom alone, in the border's color.
fn lines(stage: &Stage) -> Vec<Quad> {
  let mut lines: Vec<Quad> = stage
    .quads()
    .into_iter()
    .filter(|quad| {
      quad.border.is_some_and(|border| {
        border.top.is_none()
          && border
            .bottom
            .is_some_and(|line| line.color == light(PaletteColor::Border))
      })
    })
    .collect();
  lines.sort_by(|a, b| a.y.total_cmp(&b.y));
  lines
}

fn close(a: f32, b: f32) -> bool {
  (a - b).abs() < 0.5
}

#[test]
fn an_accordion_is_its_headers_with_a_line_under_each_as_the_board_draws_it() {
  let open = Signal::new(Some(0));
  let mut stage = faq(&open);
  let (x, y, width, _) = stage.bounds("faq");
  assert_eq!(width, 360.0);

  // A line of 1 in the border's color under each item, as wide as the accordion.
  let lines = lines(&stage);
  assert_eq!(lines.len(), 3, "a line under each item");
  for line in &lines {
    assert_eq!((line.x, line.width), (x, 360.0));
    assert_eq!(line.border.unwrap().bottom.unwrap().width, 1.0);
  }

  // A header: its label 14 under the top of its item, in the body's type at medium weight and the foreground.
  assert!(close(top(&stage, GPU) - y, 14.0), "{}", top(&stage, GPU) - y);
  assert!(close(top(&stage, DARK) - (lines[0].y + lines[0].height), 14.0));
  assert_eq!(stage.text(GPU), (light(PaletteColor::Foreground), 14.0));
  // At its end a chevron of 16 in the muted foreground, pointing down, turned up on the open item.
  assert_eq!(count(&stage, CHEVRON_DOWN), 3);
  assert_eq!(stage.text(CHEVRON_DOWN), (light(PaletteColor::MutedForeground), 16.0));
  let mut turned: Vec<_> = stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == CHEVRON_DOWN))
    .filter(|quad| (quad.transform.a + 1.0).abs() < 0.01 && (quad.transform.d + 1.0).abs() < 0.01)
    .collect();
  assert_eq!(turned.len(), 1, "the open item's chevron is turned half round");
  // Turned about its middle, it is drawn where the others are: at the end of its header.
  let turned = turned.remove(0);
  let closed: Vec<_> = stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == CHEVRON_DOWN))
    .filter(|quad| (quad.transform.a - 1.0).abs() < 0.01)
    .collect();
  assert!(
    close(closed[0].x + closed[0].width, x + 360.0),
    "at the end of the header"
  );
  assert!(close(turned.x - turned.width, closed[0].x), "turned in place");
  // 14 under the label of a closed item is the line.
  let label = stage.text_quad(DARK).unwrap();
  assert!(close(lines[1].y + lines[1].height - (label.y + label.height), 14.0));

  // What the open item holds: in the body's type, in the muted foreground, 14 over the line.
  assert_eq!(stage.text(GPU_ANSWER), (light(PaletteColor::MutedForeground), 14.0));
  let answer = stage.text_quad(GPU_ANSWER).unwrap();
  assert!(close(lines[0].y + lines[0].height - (answer.y + answer.height), 14.0));
  assert!(!stage.paints(DARK_ANSWER), "a closed item shows nothing");
  assert!(!stage.paints(THEME_ANSWER));
}

#[test]
fn one_item_is_open_at_a_time_and_a_press_of_the_open_one_closes_it() {
  let open = Signal::new(None);
  let mut stage = faq(&open);
  assert!(!stage.paints(GPU_ANSWER) && !stage.paints(DARK_ANSWER));

  press(&mut stage, GPU);
  assert_eq!(open.get(), Some(0));
  assert!(stage.paints(GPU_ANSWER));

  press(&mut stage, DARK);
  assert_eq!(open.get(), Some(1));
  stage.pass();
  assert!(stage.paints(DARK_ANSWER));
  assert!(!stage.paints(GPU_ANSWER), "the other one closed");

  press(&mut stage, DARK);
  assert_eq!(open.get(), None, "all of them closed");
  stage.pass();
  assert!(!stage.paints(DARK_ANSWER));
}

#[test]
fn any_number_are_open_in_an_accordion_of_several() {
  let open: Signal<Vec<u8>> = Signal::new(Vec::new());
  let read = open.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(Accordion::multiple(read.clone(), items()).style(AccordionPart::Root, |s| s.width(360.0)))
      .into()
  });
  press(&mut stage, GPU);
  press(&mut stage, THEME);
  assert_eq!(open.get(), [0, 2]);
  assert!(stage.paints(GPU_ANSWER) && stage.paints(THEME_ANSWER));
  press(&mut stage, GPU);
  assert_eq!(open.get(), [2]);
  stage.pass();
  assert!(!stage.paints(GPU_ANSWER) && stage.paints(THEME_ANSWER));
}

#[test]
fn a_controlled_accordion_shows_what_the_app_says_and_tells_it_what_is_to_be_open() {
  let told: Arc<Mutex<Vec<Option<u8>>>> = Arc::new(Mutex::new(Vec::new()));
  let tell = told.clone();
  let mut stage = Stage::new(move |_| {
    let tell = tell.clone();
    Column::new()
      .padding(8.0)
      .child(Accordion::controlled_optional(
        Some(1),
        items(),
        move |open: &Option<u8>| tell.lock().unwrap().push(*open),
      ))
      .into()
  });
  assert!(stage.paints(DARK_ANSWER));
  // One at a time: a press of another is told that one, a press of the open one none.
  press(&mut stage, GPU);
  press(&mut stage, DARK);
  assert_eq!(*told.lock().unwrap(), [Some(0), None]);
  // The app opened nothing and closed nothing.
  assert!(stage.paints(DARK_ANSWER) && !stage.paints(GPU_ANSWER));
}

#[test]
fn a_controlled_accordion_of_several_is_told_the_whole_set() {
  let told: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
  let tell = told.clone();
  let mut stage = Stage::new(move |_| {
    let tell = tell.clone();
    Column::new()
      .padding(8.0)
      .child(Accordion::controlled_multiple([1], items(), move |open| {
        tell.lock().unwrap().push(open.to_vec())
      }))
      .into()
  });
  press(&mut stage, GPU);
  press(&mut stage, DARK);
  assert_eq!(*told.lock().unwrap(), [vec![1, 0], vec![]]);
  assert!(
    stage.paints(DARK_ANSWER) && !stage.paints(GPU_ANSWER),
    "the app answered nothing"
  );
}

#[test]
fn on_change_is_told_what_a_person_opens_and_not_what_the_app_sets() {
  // One at a time: the accordion's value, the item open or none.
  let told: Arc<Mutex<Vec<(&str, Option<u8>)>>> = Arc::new(Mutex::new(Vec::new()));
  let (tell, open) = (told.clone(), Signal::new(None));
  let read = open.clone();
  let mut stage = Stage::new(move |_| {
    let (first, second) = (tell.clone(), tell.clone());
    Column::new()
      .padding(8.0)
      .child(
        Accordion::optional(read.clone(), items())
          .on_change(move |open: &Option<u8>| first.lock().unwrap().push(("first", *open)))
          .on_change(move |open: &Option<u8>| second.lock().unwrap().push(("second", *open))),
      )
      .into()
  });
  press(&mut stage, GPU);
  assert_eq!(open.get(), Some(0), "the signal is set");
  assert_eq!(*told.lock().unwrap(), [("first", Some(0)), ("second", Some(0))]);
  press(&mut stage, GPU);
  assert_eq!(open.get(), None);
  assert_eq!(told.lock().unwrap()[2..], [("first", None), ("second", None)]);
  // The app opens one: nothing is told.
  open.set(Some(2));
  stage.pass();
  assert_eq!(told.lock().unwrap().len(), 4);

  // Any number open: the whole set.
  let told = Arc::new(Mutex::new(Vec::new()));
  let (tell, open) = (told.clone(), Signal::new(vec![2u8]));
  let read = open.clone();
  let mut stage = Stage::new(move |_| {
    let tell = tell.clone();
    Column::new()
      .padding(8.0)
      .child(Accordion::multiple(read.clone(), items()).on_change(move |open| tell.lock().unwrap().push(open.to_vec())))
      .into()
  });
  press(&mut stage, GPU);
  assert_eq!(*told.lock().unwrap(), [vec![2, 0]]);
}

#[cfg(any(feature = "devtools", feature = "mcp"))]
#[test]
fn a_named_accordion_is_a_group_of_that_name() {
  let open = Signal::new(None);
  let read = open.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(Accordion::optional(read.clone(), items()).label("Questions").id("faq"))
      .into()
  });
  let mut said = |name: &str| {
    stage
      .tree
      .get_element_by_id_mut("faq")
      .and_then(|element| element.description(name))
  };
  assert_eq!(said("a11y_role").as_deref(), Some("group"));
  assert_eq!(said("a11y_name").as_deref(), Some("Questions"));
}

#[test]
fn a_forced_focus_draws_the_ring_on_the_first_header_tab_stops_on() {
  let mut stage = Stage::new(|_| {
    let [gpu, dark, theme] = items();
    Column::new()
      .padding(8.0)
      .child(
        Accordion::controlled_optional(
          None,
          [gpu.disabled(true).id("gpu"), dark.id("dark"), theme.id("theme")],
          |_| {},
        )
        .style(AccordionPart::Root, |s| s.width(360.0))
        .force(Some(Interaction::FocusVisible)),
      )
      .into()
  });
  stage.pass();
  let rings: Vec<Quad> = stage
    .quads()
    .into_iter()
    .filter(|quad| {
      matches!(&quad.content, QuadContent::Rect { color, gradient: None } if color.a() == 0)
        && quad.border.and_then(|border| border.top).map(|side| side.color) == Some(light(PaletteColor::Ring))
    })
    .collect();
  assert_eq!(rings.len(), 1, "one ring, not one on each header");
  // The first header is disabled: Tab stops first on the second.
  let (_, y, _, height) = stage.bounds("dark");
  assert!(
    rings[0].y >= y - 4.0 && rings[0].y <= y + height,
    "around the second header"
  );
}

#[test]
fn a_state_of_the_app_styles_every_item() {
  let stage = Stage::new(|_| {
    Column::new()
      .padding(8.0)
      .child(
        Accordion::controlled_optional(Some(0), items(), |_| {})
          .rules(&Recipe::new().state("roomy", AccordionPart::Label, |s| s.font_size(16.0)))
          .state("roomy", true),
      )
      .into()
  });
  assert_eq!(stage.text(GPU).1, 16.0);
  assert_eq!(stage.text(DARK).1, 16.0);
}

#[test]
fn each_header_is_a_stop_of_tab_and_the_arrows_move_between_them() {
  let open = Signal::new(None);
  let mut stage = faq(&open);
  // Tab reaches the first header, with the ring of the focus, and Enter opens it.
  stage.key("Tab");
  assert!(stage.has_ring(light(PaletteColor::Ring)));
  stage.key("Enter");
  assert_eq!(open.get(), Some(0));
  // Down moves to the next header, and Space opens it.
  stage.key("ArrowDown");
  stage.key(" ");
  assert_eq!(open.get(), Some(1));
  // Up goes back, and from the first it goes round to the last.
  stage.key("ArrowUp");
  stage.key("ArrowUp");
  stage.key(" ");
  assert_eq!(open.get(), Some(2));
  // Tab goes on from a header to the next one, as a web accordion's does: from the last it leaves.
  stage.key("Home");
  stage.key("Tab");
  stage.key(" ");
  assert_eq!(open.get(), Some(1));
}

/// Two questions, the first of which holds a button that counts its presses in `pressed`.
fn with_a_button(open: &Signal<Option<u8>>, pressed: &Arc<Mutex<u32>>) -> Stage {
  let (read, count) = (open.clone(), pressed.clone());
  Stage::new(move |_| {
    let count = count.clone();
    let inside = Column::new().child(
      Button::new("Read more")
        .tab_index(0)
        .on_click(move |_| *count.lock().unwrap() += 1),
    );
    Column::new()
      .padding(8.0)
      .child(Accordion::optional(
        read.clone(),
        [
          AccordionItem::new(0, GPU, inside),
          AccordionItem::text(1, DARK, DARK_ANSWER),
        ],
      ))
      .into()
  })
}

#[test]
fn the_arrows_move_between_the_headers_past_what_an_open_item_holds() {
  let (open, pressed) = (Signal::new(Some(0)), Arc::new(Mutex::new(0)));
  let mut stage = with_a_button(&open, &pressed);
  // From the first header Down goes to the second, not to the button the open item holds: Space opens it.
  stage.key("Tab");
  stage.key("ArrowDown");
  stage.key(" ");
  assert_eq!(*pressed.lock().unwrap(), 0);
  assert_eq!(open.get(), Some(1));

  // On the button in the item the arrows are not the accordion's: the focus stays on it.
  let (open, pressed) = (Signal::new(Some(0)), Arc::new(Mutex::new(0)));
  let mut stage = with_a_button(&open, &pressed);
  stage.key("Tab");
  stage.key("Tab");
  stage.key("ArrowDown");
  stage.key("ArrowUp");
  stage.key("Enter");
  assert_eq!(*pressed.lock().unwrap(), 1);
  assert_eq!(open.get(), Some(0));
}

#[test]
fn the_controls_in_a_closed_item_are_not_stops_of_tab() {
  // Open, the button in the item is the stop after its header.
  let (open, pressed) = (Signal::new(Some(0)), Arc::new(Mutex::new(0)));
  let mut stage = with_a_button(&open, &pressed);
  stage.key("Tab");
  stage.key("Tab");
  stage.key("Enter");
  assert_eq!(*pressed.lock().unwrap(), 1);

  // Closed, it is not there, and Tab goes from the first header to the second.
  let (open, pressed) = (Signal::new(None), Arc::new(Mutex::new(0)));
  let mut stage = with_a_button(&open, &pressed);
  assert!(!stage.paints("Read more"));
  stage.key("Tab");
  stage.key("Tab");
  stage.key(" ");
  assert_eq!(*pressed.lock().unwrap(), 0);
  assert_eq!(open.get(), Some(1));
}

#[test]
fn a_disabled_item_or_accordion_takes_nothing() {
  let open = Signal::new(None);
  let read = open.clone();
  let mut stage = Stage::new(move |_| {
    let [gpu, dark, theme] = items();
    Column::new()
      .padding(8.0)
      .child(Accordion::optional(read.clone(), [gpu, dark.disabled(true), theme]))
      .into()
  });
  press(&mut stage, DARK);
  assert_eq!(open.get(), None);
  // Tab passes it by.
  stage.key("Tab");
  stage.key("Tab");
  stage.key(" ");
  assert_eq!(open.get(), Some(2));

  let open = Signal::new(None);
  let read = open.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(Accordion::optional(read.clone(), items()).disabled(true))
      .into()
  });
  press(&mut stage, GPU);
  stage.key("Tab");
  stage.key(" ");
  assert_eq!(open.get(), None);
}

#[test]
fn an_item_opens_and_closes_with_its_height() {
  let open = Signal::new(None);
  let mut stage = faq(&open);
  let closed = top(&stage, DARK);
  open.set(Some(0));
  stage.pass();
  let opened = top(&stage, DARK);
  assert!(
    opened > closed + 14.0,
    "the item under it moved down by what opened: {closed} -> {opened}"
  );

  // Closing, the item under it rises with the panel, through every height between.
  stage.pass();
  open.set(None);
  stage.pass_after(Duration::ZERO);
  stage.pass_after(Duration::from_millis(40));
  let on_the_way = top(&stage, DARK);
  assert!(
    on_the_way > closed + 0.5 && on_the_way < opened - 0.5,
    "on the way: {closed} < {on_the_way} < {opened}"
  );
  stage.pass();
  assert!(close(top(&stage, DARK), closed));
  assert!(!stage.paints(GPU_ANSWER), "closed, what it held is gone");

  // Opening, it falls again from where it is to the height of what opens, which the layout reads as it goes.
  open.set(Some(0));
  stage.pass_after(Duration::ZERO);
  stage.pass_after(Duration::from_millis(40));
  let on_the_way = top(&stage, DARK);
  assert!(
    on_the_way > closed + 0.5 && on_the_way < opened - 0.5,
    "on the way: {closed} < {on_the_way} < {opened}"
  );
  stage.pass();
  assert!(close(top(&stage, DARK), opened));
}

#[test]
fn with_motion_reduced_an_item_opens_at_once() {
  let open = Signal::new(None);
  let mut stage = faq(&open);
  let closed = top(&stage, DARK);
  open.set(Some(0));
  stage.pass();
  let opened = top(&stage, DARK);
  open.set(None);
  stage.pass();
  stage.pass();
  assert!(close(top(&stage, DARK), closed));

  stage.app.theme().set_reduced_motion(Some(true));
  stage.pass();
  open.set(Some(0));
  stage.pass_after(Duration::ZERO);
  stage.pass_after(Duration::from_millis(10));
  assert!(close(top(&stage, DARK), opened), "at once");
}

#[test]
fn a_rule_of_the_app_styles_a_part_of_every_item() {
  let open = Signal::new(Some(0));
  let read = open.clone();
  let stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(
        Accordion::optional(read.clone(), items())
          .style(AccordionPart::Label, |s| s.font_size(16.0))
          .style(AccordionPart::Body, |s| s.foreground(PaletteColor::Primary)),
      )
      .into()
  });
  assert_eq!(stage.text(DARK).1, 16.0);
  assert_eq!(stage.text(GPU_ANSWER).0, light(PaletteColor::Primary));
}

/// The collapsible of the board: 280 wide, its header pressed by the id `crates`.
fn crates(open: &Signal<bool>, disabled: bool) -> Stage {
  let read = open.clone();
  Stage::new(move |_| {
    let set = read.clone();
    Column::new()
      .padding(8.0)
      .child(
        Collapsible::text("3 crates in this workspace", "lurq, lurq_macros, demo")
          .open(read.get())
          .disabled(disabled)
          .id("crates")
          .style(CollapsiblePart::Root, |s| s.width(280.0))
          .on_open_change(move |next| set.set(next)),
      )
      .into()
  })
}

#[test]
fn a_collapsible_is_a_header_with_a_ghost_button_at_its_end() {
  let open = Signal::new(true);
  let mut stage = crates(&open, false);
  let (x, y, width, height) = stage.bounds("crates");
  // As wide as the collapsible, as high as the button of 32 at its end.
  assert_eq!((width, height), (280.0, 32.0));
  assert_eq!(
    stage.text("3 crates in this workspace"),
    (light(PaletteColor::Foreground), 13.0)
  );
  assert_eq!(stage.text(CHEVRONS_VERTICAL), (light(PaletteColor::Foreground), 16.0));
  let icon = stage.text_quad(CHEVRONS_VERTICAL).unwrap();
  assert!(
    close(icon.x + 8.0 + icon.width, x + 280.0),
    "in the middle of the button at the end"
  );
  // What it opens is 8 under the header.
  assert!(close(top(&stage, "lurq, lurq_macros, demo") - (y + 32.0), 8.0));
  assert_eq!(stage.text("lurq, lurq_macros, demo").1, 14.0);

  // The button is filled with the highlight under the pointer.
  let (cx, cy) = (icon.x + icon.width / 2.0, icon.y + icon.height / 2.0);
  stage.tree.mouse_move(cx, cy);
  stage.pass();
  let lit = stage.quads().into_iter().any(|quad| {
    matches!(quad.content, QuadContent::Rect { color, .. } if color == light(PaletteColor::Highlight))
      && (quad.width, quad.height) == (32.0, 32.0)
  });
  assert!(lit, "the ghost button is lit");
}

#[test]
fn a_press_of_the_header_asks_for_the_other_state() {
  let open = Signal::new(false);
  let mut stage = crates(&open, false);
  assert!(!stage.paints("lurq, lurq_macros, demo"));
  // The keyboard: Tab reaches the header, Space opens it, Enter closes it.
  stage.key("Tab");
  assert!(stage.has_ring(light(PaletteColor::Ring)));
  stage.key(" ");
  assert!(open.get());
  assert!(stage.paints("lurq, lurq_macros, demo"));
  stage.key("Enter");
  assert!(!open.get());
  stage.click("crates");
  assert!(open.get());
}

#[test]
fn a_disabled_collapsible_takes_nothing() {
  let open = Signal::new(false);
  let mut stage = crates(&open, true);
  stage.click("crates");
  stage.key("Tab");
  stage.key(" ");
  assert!(!open.get());
}

#[test]
fn a_forced_focus_draws_the_ring_around_the_header() {
  let mut stage = Stage::new(|_| {
    Row::new()
      .padding(8.0)
      .child(Collapsible::text("Details", "More").force(Some(Interaction::FocusVisible)))
      .into()
  });
  stage.pass();
  assert!(stage.has_ring(light(PaletteColor::Ring)));
}

#[test]
fn a_theme_gives_the_collapsible_another_anatomy_and_it_still_opens() {
  let asked = Arc::new(Mutex::new(Vec::new()));
  let told = asked.clone();
  let app = App::new();
  // The header says whether it is open in words, with no icon; the panel is the default one.
  let renderer: CollapsibleRenderer = Arc::new(|mut view: CollapsibleView| {
    let word = if view.open { "Hide" } else { "Show" };
    let trigger = view.trigger().child(view.part(CollapsiblePart::Label).text(word));
    let panel = view.panel();
    Column::new().child(trigger).child(panel).into()
  });
  app.theme().set_renderer::<Collapsible>(renderer);
  let mut stage = Stage::in_app(app, move |_| {
    let told = told.clone();
    Row::new()
      .padding(8.0)
      .child(
        Collapsible::text("Details", "More")
          .id("details")
          .on_open_change(move |next| told.lock().unwrap().push(next)),
      )
      .into()
  });
  assert!(stage.paints("Show"));
  assert!(!stage.paints(CHEVRONS_VERTICAL));
  stage.click("details");
  assert_eq!(*asked.lock().unwrap(), [true]);
}

#[test]
fn a_headers_height_follows_the_density() {
  use lurq::app::theme::Density;
  let apart = |density: Density| {
    let app = App::new();
    app.theme().set_density(density);
    let open = Signal::new(None);
    let stage = Stage::in_app(app, move |_| {
      Column::new()
        .padding(8.0)
        .child(Accordion::optional(open.clone(), items()).style(AccordionPart::Root, |s| s.width(360.0)))
        .into()
    });
    top(&stage, DARK) - top(&stage, GPU)
  };
  let default = apart(Density::Default);
  for (density, step) in [
    (Density::Compact, -8.0),
    (Density::Comfortable, 8.0),
    (Density::Touch, 12.0),
  ] {
    let moved = apart(density) - default;
    assert!(
      (moved - step).abs() < 0.5,
      "{density:?}: {step} from the default, not {moved}"
    );
  }
}

#[test]
fn the_chevron_of_an_item_turns_as_it_opens() {
  let open = Signal::new(None);
  let mut stage = faq(&open);
  let turn = |stage: &Stage| {
    stage
      .quads()
      .into_iter()
      .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == CHEVRON_DOWN))
      .map(|quad| quad.transform.a)
      .expect("a chevron")
  };
  assert!((turn(&stage) - 1.0).abs() < 0.01, "down while closed");
  open.set(Some(0));
  stage.pass_after(Duration::ZERO);
  stage.pass_after(Duration::from_millis(60));
  let on_its_way = turn(&stage);
  assert!(on_its_way < 0.99 && on_its_way > -0.99, "turning: {on_its_way}");
  stage.pass();
  assert!((turn(&stage) + 1.0).abs() < 0.01, "up once open");
}

#[test]
fn a_reveal_opens_and_closes_what_it_holds_with_its_height() {
  use lurq::{components::Text, ui::Reveal};
  let shown = Signal::new(false);
  let held = shown.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(Reveal::new(held.get(), Text::new("Rows a choice shows")).key("rows"))
      .child(Text::new("Under it"))
      .into()
  });
  let closed = top(&stage, "Under it");
  assert!(!stage.paints("Rows a choice shows"), "closed, it holds nothing");
  shown.set(true);
  stage.pass_after(Duration::ZERO);
  stage.pass_after(Duration::from_millis(40));
  let on_the_way = top(&stage, "Under it");
  let words = |stage: &Stage| stage.text_quad("Rows a choice shows").map(|quad| quad.opacity);
  assert!(
    words(&stage).is_none_or(|opacity| opacity < 0.05),
    "what it holds waits for the height: {:?}",
    words(&stage)
  );
  stage.pass();
  let opened = top(&stage, "Under it");
  assert!(
    on_the_way > closed + 0.5 && on_the_way < opened - 0.5,
    "what is under it moves down as it opens: {closed} < {on_the_way} < {opened}"
  );
  assert!(stage.paints("Rows a choice shows"));
  // Closing, what it held stays painted while it closes over it, and is gone once it has.
  shown.set(false);
  stage.pass_after(Duration::ZERO);
  stage.pass_after(Duration::from_millis(40));
  assert!(stage.paints("Rows a choice shows"), "kept while it closes");
  assert!(
    (top(&stage, "Under it") - opened).abs() < 0.5,
    "the height waits for what it held to fade out"
  );
  stage.pass();
  assert!(!stage.paints("Rows a choice shows"));
  assert!((top(&stage, "Under it") - closed).abs() < 0.5);
}

/// A reveal over a line of text, open: what it holds is 52 high.
fn a_reveal_over_a_line(shown: &Signal<bool>) -> Stage {
  use lurq::{components::Text, ui::Reveal};
  let held = shown.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(Reveal::new(held.get(), Column::new().height(52.0).child(Text::new("Held"))).key("rows"))
      .child(Text::new("Under it"))
      .into()
  });
  stage.pass();
  stage
}

/// The next `count` frames: where the line under the reveal is, and the opacity of what the reveal holds.
fn frames(stage: &mut Stage, count: usize) -> Vec<(f32, Option<f32>)> {
  (0..count)
    .map(|_| {
      stage.frame();
      (
        top(stage, "Under it"),
        stage.text_quad("Held").map(|quad| quad.opacity),
      )
    })
    .collect()
}

#[test]
fn what_is_under_a_reveal_moves_up_step_by_step_as_it_closes() {
  let shown = Signal::new(true);
  let mut stage = a_reveal_over_a_line(&shown);
  let opened = top(&stage, "Under it");
  shown.set(false);
  let seen = frames(&mut stage, 40);
  let closed = seen.last().unwrap().0;
  assert!((opened - closed - 52.0).abs() < 0.5, "from {opened} to {closed}");
  let on_the_way = seen
    .iter()
    .filter(|(top, _)| *top < opened - 0.5 && *top > closed + 0.5)
    .count();
  assert!(on_the_way >= 4, "it runs, and does not jump: {seen:?}");
  for (top, opacity) in &seen {
    if *top < opened - 0.5 {
      assert!(
        opacity.is_none_or(|opacity| opacity < 0.05),
        "what it held has faded out before its height runs: {seen:?}"
      );
    }
  }
  assert!(!stage.paints("Held"), "let go once the height has run");
}

#[test]
fn a_reveal_opened_again_as_it_fades_does_not_begin_anew() {
  let shown = Signal::new(true);
  let mut stage = a_reveal_over_a_line(&shown);
  let opened = top(&stage, "Under it");
  shown.set(false);
  let faded = frames(&mut stage, 4).last().unwrap().1.expect("still painted");
  assert!(faded > 0.05 && faded < 0.95, "on its way out: {faded}");
  shown.set(true);
  let seen = frames(&mut stage, 30);
  let mut least = faded;
  for (top, opacity) in &seen {
    let opacity = opacity.expect("painted");
    assert!(opacity >= least - 0.01, "it only comes back, from {faded}: {seen:?}");
    assert!((top - opened).abs() < 0.5, "its height had not begun to run: {seen:?}");
    least = opacity;
  }
  assert!(least > 0.95, "{seen:?}");
}

#[test]
fn a_reveal_opened_again_as_its_height_runs_opens_from_there() {
  let shown = Signal::new(true);
  let mut stage = a_reveal_over_a_line(&shown);
  let opened = top(&stage, "Under it");
  shown.set(false);
  let from = frames(&mut stage, 13).last().unwrap().0;
  assert!(from < opened - 5.0 && from > opened - 50.0, "on its way: {from}");
  shown.set(true);
  let seen = frames(&mut stage, 40);
  // The first frame has the height where it had got to by then, and it turns round there.
  let mut least = seen[0].0;
  assert!(least > opened - 51.0 && least <= from, "from {from}: {seen:?}");
  for (top, _) in &seen {
    assert!(*top >= least - 0.5, "it only opens, from {from}: {seen:?}");
    least = *top;
  }
  assert!((least - opened).abs() < 0.5, "{seen:?}");
  assert!(seen.last().unwrap().1.expect("painted") > 0.95, "{seen:?}");
  // And closes again, whole.
  shown.set(false);
  stage.pass();
  assert!(!stage.paints("Held"));
  assert!((opened - top(&stage, "Under it") - 52.0).abs() < 0.5);
}

#[test]
fn a_collapsible_has_the_apps_element_for_its_header_and_is_called_by_its_label() {
  use lurq::components::Text;
  let open = Signal::new(false);
  let held = open.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .padding(8.0)
      .child(
        Collapsible::new("Done", Text::new("Three tasks"))
          .header(Row::new().spacing(6.0).child(Text::new("Done")).child(Text::new("3")))
          .bind(held.clone())
          .id("done"),
      )
      .into()
  });
  assert!(stage.paints("3"), "the app's header");
  press(&mut stage, "3");
  assert!(open.get_untracked(), "the whole header is pressed");
}
