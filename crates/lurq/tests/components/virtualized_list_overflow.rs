//! What a row of a virtualized list draws past its own edges: seen and pressed as in a plain column, where the row
//! shows it (`overflow_visible`), and cut at the edges of the list (#537).

use std::sync::{Arc, Mutex};

use lurq::{
  app::{component::Component, ctx::Ctx},
  components::{Column, Rect, Row, ScrollBoth, VirtualizedList},
  core::Signal,
  layout::{
    layout_kind::ScrollState,
    quad::{ClipRect, Quad, QuadContent},
  },
  node::{Element, color::Color},
};
use lurq_macros::DevtoolsInspectable;

use crate::support::window::Window;

/// How high every row is.
const HIGH: f32 = 20.0;

/// A row with a mark of 30 by 30 in it, at `mark`, which is more than the row holds.
#[derive(Clone, Copy, PartialEq, DevtoolsInspectable)]
struct Line {
  index: usize,
  width: f32,
  mark: Option<(f32, f32)>,
  shows: bool,
}

fn row_color(index: usize) -> Color {
  Color::new(0, 0, index as u8, 255)
}

fn mark_color(index: usize) -> Color {
  Color::new(255, 0, index as u8, 255)
}

/// `count` rows with a mark that reaches 20 past the lower edge of each.
fn lines(count: usize) -> Vec<Line> {
  (0..count)
    .map(|index| Line {
      index,
      width: 100.0,
      mark: Some((0.0, 10.0)),
      shows: true,
    })
    .collect()
}

/// What was pressed, where a test asks.
#[derive(Clone, Default)]
struct Pressed(Arc<Mutex<Vec<String>>>);

/// Whether every row shows what is outside it, where a test says so in place of the rows.
#[derive(Clone)]
struct Shows(Signal<bool>);

struct Drawn;

impl Component for Drawn {
  type Props = Line;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let line = *ctx.props::<Line>();
    let pressed = ctx.use_context::<Pressed>().unwrap_or_default();
    let press = |name: String| {
      let pressed = pressed.clone();
      move |_| pressed.0.lock().unwrap().push(name.clone())
    };
    let shows = ctx.use_context::<Shows>().map_or(line.shows, |shows| shows.0.get());
    let mut row = Row::new()
      .size(line.width, HIGH)
      .background(row_color(line.index))
      .on_click(press(format!("row {}", line.index)));
    if shows {
      row = row.overflow_visible();
    }
    if let Some((x, y)) = line.mark {
      row = row.child(
        Rect::new(30.0, 30.0)
          .absolute_position(x, y)
          .background(mark_color(line.index))
          .on_click(press(format!("mark {}", line.index))),
      );
    }
    row
  }
}

/// The rows in a column that holds every one of them.
fn plain(ctx: &mut Ctx, lines: &[Line]) -> Column {
  Column::new().with_children(
    lines
      .iter()
      .map(|line| ctx.mount_keyed::<Drawn>(&line.index.to_string(), *line))
      .collect::<Vec<_>>(),
  )
}

fn listed(list: VirtualizedList<'_, Line>) -> Element {
  list.mount_keyed::<Drawn, _, _, _>(|line| line.index, |line| *line)
}

/// The rows in a plain column of this size.
fn column_window(lines: Vec<Line>, width: f32, height: f32) -> Window {
  Window::of(300, 300, move |ctx| plain(ctx, &lines).size(width, height).into())
}

/// The rows in a list of this size.
fn list_window(lines: Vec<Line>, width: f32, height: f32) -> (Window, ScrollState) {
  let state = ScrollState::new();
  let shared = state.clone();
  let window = Window::of(300, 300, move |ctx| {
    listed(
      VirtualizedList::new(ctx, lines.clone())
        .with_scroll_state(shared.clone())
        .size(width, height),
    )
  });
  (window, state)
}

fn scroll_to(window: &mut Window, state: &ScrollState, x: f32, y: f32) {
  state.set_scroll(x, y);
  window.tree.request_redraw();
  window.turn();
}

/// What is left of `quad` inside its clip, as left, top, right and bottom; `None` where nothing is.
fn seen(quad: &Quad) -> Option<[f32; 4]> {
  let (mut left, mut top) = (quad.x, quad.y);
  let (mut right, mut bottom) = (left + quad.width, top + quad.height);
  let ClipRect {
    x, y, width, height, ..
  } = quad.clip;
  if quad.clip.active {
    (left, top) = (left.max(x), top.max(y));
    (right, bottom) = (right.min(x + width), bottom.min(y + height));
  }
  (left < right && top < bottom).then_some([left, top, right, bottom])
}

/// Every rectangle that is seen, in the order they are painted.
fn painted(window: &Window) -> Vec<(Color, [f32; 4])> {
  let quads = window.tree.painted_quads();
  quads
    .iter()
    .filter_map(|quad| match &quad.content {
      QuadContent::Rect { color, .. } => Some((*color, seen(quad)?)),
      _ => None,
    })
    .collect()
}

/// Where the mark of the row `index` is seen.
fn mark(window: &Window, index: usize) -> Option<[f32; 4]> {
  let found = painted(window)
    .into_iter()
    .find(|(color, _)| *color == mark_color(index));
  found.map(|(_, seen)| seen)
}

#[test]
fn a_row_that_shows_its_overflow_is_drawn_whole() {
  let plain = column_window(lines(5), 100.0, 200.0);
  let (list, _) = list_window(lines(5), 100.0, 200.0);
  assert_eq!(mark(&plain, 1), Some([0.0, 30.0, 30.0, 60.0]), "in a plain column");
  assert_eq!(mark(&list, 1), Some([0.0, 30.0, 30.0, 60.0]), "in a list");
  // Past the last row too, where the list has room left, and under the row after it as in the column.
  assert_eq!(mark(&list, 4), Some([0.0, 90.0, 30.0, 120.0]));
  assert_eq!(painted(&list), painted(&plain));
}

#[test]
fn a_row_draws_past_its_upper_edge_and_its_sides() {
  let rows = |x: f32, y: f32| -> Vec<Line> {
    lines(5)
      .into_iter()
      .map(|line| Line {
        width: 50.0,
        mark: Some((x, y)),
        ..line
      })
      .collect()
  };
  for (x, y) in [(40.0, -5.0), (-10.0, -20.0)] {
    let plain = column_window(rows(x, y), 100.0, 200.0);
    let (list, _) = list_window(rows(x, y), 100.0, 200.0);
    assert_eq!(painted(&list), painted(&plain), "a mark at {x}, {y}");
  }
  let (list, _) = list_window(rows(40.0, -5.0), 100.0, 200.0);
  assert_eq!(mark(&list, 1), Some([40.0, 15.0, 70.0, 45.0]));
}

#[test]
fn what_reaches_out_of_a_row_is_cut_at_the_edge_of_the_list() {
  let (mut list, state) = list_window(lines(1000), 100.0, 50.0);
  assert_eq!(mark(&list, 1), Some([0.0, 30.0, 30.0, 50.0]), "at the lower edge");
  assert_eq!(mark(&list, 2), None, "past it");

  scroll_to(&mut list, &state, 0.0, 35.0);
  assert_eq!(mark(&list, 1), Some([0.0, 0.0, 30.0, 25.0]), "at the upper edge");

  // The row itself is out of the view, over it, and still built: what reaches out of it into the view is seen.
  scroll_to(&mut list, &state, 0.0, 2025.0);
  assert_eq!(mark(&list, 100), Some([0.0, 0.0, 30.0, 15.0]), "of a row over the view");
  assert_eq!(mark(&list, 99), None, "past the upper edge");
}

#[test]
fn rows_that_do_not_show_their_overflow_are_cut() {
  let mut rows = lines(5);
  rows.iter_mut().for_each(|row| row.shows = false);
  let (list, _) = list_window(rows, 100.0, 200.0);
  for index in 0..5 {
    let top = index as f32 * HIGH + 10.0;
    assert_eq!(mark(&list, index), Some([0.0, top, 30.0, top + 10.0]), "row {index}");
  }
}

#[test]
fn a_row_is_cut_or_not_whatever_the_rows_beside_it_are() {
  let mut rows = lines(5);
  rows[1].shows = false;
  rows[3].shows = false;
  let (list, _) = list_window(rows, 100.0, 200.0);
  for (index, bottom) in [(0, 40.0), (1, 40.0), (2, 80.0), (3, 80.0), (4, 120.0)] {
    let top = index as f32 * HIGH + 10.0;
    assert_eq!(mark(&list, index), Some([0.0, top, 30.0, bottom]), "row {index}");
  }
}

/// The row is rendered again by itself: the list, which is not, goes by what the row says now.
#[test]
fn a_row_may_change_what_it_shows() {
  let shows = Signal::new(false);
  let shared = shows.clone();
  let renders = Arc::new(Mutex::new(0));
  let counted = renders.clone();
  let mut list = Window::of(300, 300, move |ctx| {
    *counted.lock().unwrap() += 1;
    ctx.provide(Shows(shared.clone()));
    listed(VirtualizedList::new(ctx, lines(5)).size(100.0, 200.0))
  });
  let rendered = *renders.lock().unwrap();
  assert_eq!(mark(&list, 1), Some([0.0, 30.0, 30.0, 40.0]));
  for (shown, bottom) in [(true, 60.0), (false, 40.0), (true, 60.0)] {
    shows.set(shown);
    list.turn();
    assert_eq!(mark(&list, 1), Some([0.0, 30.0, 30.0, bottom]), "shown: {shown}");
  }
  assert_eq!(
    *renders.lock().unwrap(),
    rendered,
    "what holds the list was not rendered"
  );
}

#[test]
fn what_reaches_out_of_a_row_is_pressed_as_in_a_plain_column() {
  let rows = |shows: bool| -> Vec<Line> {
    lines(5)
      .into_iter()
      .map(|line| Line {
        width: 50.0,
        mark: Some((40.0, 10.0)),
        shows,
        ..line
      })
      .collect()
  };
  /// What each press of a grid of points over the window reaches.
  fn presses(shown: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) -> Vec<Vec<String>> {
    let pressed = Pressed::default();
    let log = pressed.clone();
    let mut window = Window::of(300, 300, move |ctx| {
      ctx.provide(log.clone());
      shown(ctx)
    });
    let mut heard = Vec::new();
    for y in (5..140).step_by(10) {
      for x in [20.0, 45.0, 65.0, 90.0, 110.0] {
        window.click_at(x, y as f32);
        heard.push(std::mem::take(&mut *pressed.0.lock().unwrap()));
      }
    }
    heard
  }
  for shows in [true, false] {
    let (of_plain, of_list) = (rows(shows), rows(shows));
    let plain = presses(move |ctx| plain(ctx, &of_plain).size(100.0, 110.0).into());
    let list = presses(move |ctx| listed(VirtualizedList::new(ctx, of_list.clone()).size(100.0, 110.0)));
    assert_eq!(list, plain, "rows that show what is outside them: {shows}");
    // At 65, 35: beside the rows, on the marks of the first and the second.
    assert_eq!(!list[3 * 5 + 2].is_empty(), shows, "{:?}", list[3 * 5 + 2]);
  }
}

/// A list that scrolls both ways in a box with round corners, beside a column in a scroll container there.
#[test]
fn a_list_that_scrolls_both_ways_cuts_as_a_scroll_container_does() {
  let rows = || -> Vec<Line> {
    lines(12)
      .into_iter()
      .map(|line| Line {
        width: 300.0,
        mark: Some((80.0, 10.0)),
        ..line
      })
      .collect()
  };
  let round = |held: Element| -> Element { Column::new().size(100.0, 100.0).clip().rounded(16.0).child(held).into() };
  let (of_plain, of_list) = (ScrollState::new(), ScrollState::new());
  let mut plain = {
    let state = of_plain.clone();
    Window::of(300, 300, move |ctx| {
      let rows = plain(ctx, &rows()).overflow_visible();
      round(
        ScrollBoth::new(rows)
          .with_scroll_state(state.clone())
          .size(100.0, 100.0)
          .into(),
      )
    })
  };
  let mut list = {
    let state = of_list.clone();
    Window::of(300, 300, move |ctx| {
      let list = VirtualizedList::new(ctx, rows())
        .with_scroll_state(state.clone())
        .horizontal_scroll(true)
        .size(100.0, 100.0);
      round(listed(list))
    })
  };
  let rounded = |window: &Window, index: usize| {
    let quads = window.tree.painted_quads();
    let mark = quads
      .iter()
      .find(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == mark_color(index)));
    mark.expect("the mark is painted").clip.rounded
  };
  assert_eq!(mark(&list, 1), Some([80.0, 30.0, 100.0, 60.0]));
  for (x, y) in [(0.0, 0.0), (60.0, 0.0), (90.0, 35.0), (200.0, 140.0)] {
    scroll_to(&mut plain, &of_plain, x, y);
    scroll_to(&mut list, &of_list, x, y);
    // The bars fade by the clock: only what is in the rows is compared.
    let rows_of = |window: &Window| -> Vec<(Color, [f32; 4])> {
      let mut painted = painted(window);
      painted.retain(|(color, _)| (0..12).any(|index| *color == row_color(index) || *color == mark_color(index)));
      painted
    };
    assert_eq!(rows_of(&list), rows_of(&plain), "scrolled to {x}, {y}");
  }
  scroll_to(&mut plain, &of_plain, 60.0, 0.0);
  scroll_to(&mut list, &of_list, 60.0, 0.0);
  assert!(
    rounded(&list, 0)[0].is_some(),
    "the round corners of the box cut the mark"
  );
  assert_eq!(rounded(&list, 0), rounded(&plain, 0));
}
