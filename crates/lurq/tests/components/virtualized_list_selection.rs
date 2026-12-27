//! Text selected in the rows of a virtualized list, whatever scrolls away: what was selected is copied whole.

use lurq::{
  app::{component::Component, ctx::Ctx},
  components::{Column, Text, VirtualizedList},
  layout::layout_kind::ScrollState,
  node::Element,
};

use crate::support::window::Window;

struct Line;

impl Component for Line {
  type Props = usize;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let line = *ctx.props::<usize>();
    Text::new(&format!("line {line}"))
      .id(format!("line-{line}"))
      .selectable(true)
      .nowrap()
      .height(20.0)
  }
}

/// A thousand lines of 20 in a view of 200, over a text of the page.
fn lines() -> (Window, ScrollState) {
  let state = ScrollState::new();
  let shared = state.clone();
  let window = Window::of(300, 300, move |ctx| {
    let list = VirtualizedList::new(ctx, (0..1000).collect::<Vec<usize>>())
      .with_scroll_state(shared.clone())
      .width(300.0)
      .height(200.0)
      .mount_keyed::<Line, _, _, _>(|line| *line, |line| *line);
    let under = Text::new("under the list")
      .id("under")
      .selectable(true)
      .nowrap()
      .height(20.0);
    Column::new().child(list).child(under).into()
  });
  (window, state)
}

fn said(lines: std::ops::RangeInclusive<usize>) -> String {
  lines.map(|line| format!("line {line}")).collect::<Vec<_>>().join("\n")
}

fn mounted(window: &mut Window) -> usize {
  (0..1000)
    .filter(|line| window.tree.get_element_by_id(&format!("line-{line}")).is_some())
    .count()
}

/// The point before the first letter of `line`, and the one after its last.
fn ends(window: &mut Window, line: usize) -> ((f32, f32), (f32, f32)) {
  let bounds = window.bounds(&format!("line-{line}"));
  let y = bounds.y + 10.0;
  ((bounds.x + 1.0, y), (bounds.x + bounds.width - 1.0, y))
}

fn scroll_by(window: &mut Window, distance: f32) {
  let step = 40.0_f32.copysign(distance);
  for _ in 0..(distance / step) as usize {
    window.scroll(100.0, 100.0, -step);
  }
}

#[test]
fn a_selection_whose_rows_scrolled_away_is_copied() {
  let (mut window, _) = lines();
  let (from, to) = (ends(&mut window, 1).0, ends(&mut window, 4).1);
  window.drag(from, to);
  assert_eq!(window.tree.selected_text(), Some(said(1..=4)));

  let before = mounted(&mut window);
  scroll_by(&mut window, 4000.0);
  assert_eq!(window.tree.selected_text(), Some(said(1..=4)));
  assert!(
    mounted(&mut window) <= before + 20,
    "only the rows of the selection stay: {} rows, {before} before",
    mounted(&mut window)
  );

  scroll_by(&mut window, -4000.0);
  assert_eq!(window.tree.selected_text(), Some(said(1..=4)));
}

#[test]
fn a_selection_is_drawn_on_over_more_than_the_view() {
  let (mut window, _) = lines();
  let from = ends(&mut window, 1).0;
  window.press(from.0, from.1);
  window.move_to(100.0, 100.0);
  scroll_by(&mut window, 2000.0);
  let to = ends(&mut window, 105).1;
  window.move_to(to.0, to.1);
  window.release(to.0, to.1);
  assert_eq!(window.tree.selected_text(), Some(said(1..=105)));
}

/// Passes enough for every row of a long selection to be built.
fn settle(window: &mut Window) {
  for _ in 0..5 {
    window.turn();
  }
}

fn jump(window: &mut Window, state: &ScrollState, to: f32) {
  state.set_scroll(0.0, to);
  window.tree.request_redraw();
  window.turn();
}

#[test]
fn a_selection_over_a_jump_has_the_rows_that_were_never_in_view() {
  let (mut window, state) = lines();
  let from = ends(&mut window, 1).0;
  window.press(from.0, from.1);
  window.move_to(100.0, 100.0);
  jump(&mut window, &state, 14_000.0);
  let to = ends(&mut window, 705).1;
  window.move_to(to.0, to.1);
  window.release(to.0, to.1);
  settle(&mut window);
  assert_eq!(window.tree.selected_text(), Some(said(1..=705)));
}

#[test]
fn a_selection_that_leaves_the_list_has_every_row_to_its_end() {
  let (mut window, state) = lines();
  let from = ends(&mut window, 1).0;
  window.press(from.0, from.1);
  window.move_to(100.0, 100.0);
  jump(&mut window, &state, 20_000.0);
  let under = window.bounds("under");
  let to = (under.x + under.width - 1.0, under.y + 10.0);
  window.move_to(to.0, to.1);
  window.release(to.0, to.1);
  settle(&mut window);
  assert_eq!(
    window.tree.selected_text(),
    Some(format!("{}\nunder the list", said(1..=999)))
  );
}

#[test]
fn the_rows_of_a_selection_that_is_gone_are_let_go() {
  let (mut window, _) = lines();
  let (from, to) = (ends(&mut window, 1).0, ends(&mut window, 4).1);
  window.drag(from, to);
  scroll_by(&mut window, 2000.0);
  assert!(window.tree.get_element_by_id("line-1").is_some());

  window.click_at(100.0, 100.0);
  assert_eq!(window.tree.selected_text(), None);
  scroll_by(&mut window, 400.0);
  assert!(window.tree.get_element_by_id("line-1").is_none());
}
