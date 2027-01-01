//! `VirtualizedList::estimate_height` is asked for once for each item: for the rows that are new and those whose item
//! was replaced, and for no other, whatever else changes (#563).

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{App, Tree, component::Component, ctx::Ctx},
  components::{Rect, VirtualizedList},
  core::Signal,
  layout::layout_kind::ScrollState,
  node::Element,
};

use crate::support::TestSurface;

#[derive(Clone, PartialEq)]
struct Line {
  key: usize,
  text: u32,
  height: f32,
}

fn lines(keys: std::ops::Range<usize>) -> Vec<Line> {
  keys
    .map(|key| Line {
      key,
      text: 0,
      height: 20.0,
    })
    .collect()
}

#[derive(Clone)]
struct RowProps {
  line: Line,
  unfolded: Signal<Option<(usize, f32)>>,
}

impl PartialEq for RowProps {
  fn eq(&self, other: &Self) -> bool {
    self.line == other.line && self.unfolded.id() == other.unfolded.id()
  }
}

#[cfg(feature = "devtools")]
impl lurq::app::component::DevtoolsInspectable for RowProps {}

struct Row;

impl Component for Row {
  type Props = RowProps;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let RowProps { line, unfolded } = ctx.props::<RowProps>().clone();
    let height = match unfolded.get() {
      Some((key, height)) if key == line.key => height,
      _ => line.height,
    };
    Rect::new(100.0, height)
  }
}

#[derive(Clone)]
struct ListProps {
  items: Signal<Arc<Vec<Line>>>,
  unfolded: Signal<Option<(usize, f32)>>,
  asked: Arc<AtomicUsize>,
  scroll: ScrollState,
}

impl PartialEq for ListProps {
  fn eq(&self, other: &Self) -> bool {
    self.items.id() == other.items.id()
  }
}

#[cfg(feature = "devtools")]
impl lurq::app::component::DevtoolsInspectable for ListProps {}

struct List;

impl Component for List {
  type Props = ListProps;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let ListProps {
      items,
      unfolded,
      asked,
      scroll,
    } = ctx.props::<ListProps>().clone();
    VirtualizedList::new_shared(ctx, items.get())
      .estimate_height(move |line| {
        asked.fetch_add(1, Ordering::Relaxed);
        line.height
      })
      .size(100.0, 300.0)
      .with_scroll_state(scroll)
      .mount_keyed::<Row, _, _, _>(
        |line| line.key,
        move |line| RowProps {
          line: line.clone(),
          unfolded: unfolded.clone(),
        },
      )
  }
}

struct Log {
  tree: Tree,
  app: App,
  props: ListProps,
}

impl Log {
  fn open(items: &[Line]) -> Self {
    let props = ListProps {
      items: Signal::new(Arc::new(items.to_vec())),
      unfolded: Signal::new(None),
      asked: Arc::default(),
      scroll: ScrollState::new(),
    };
    let (mut app, mut tree) = (App::new(), Tree::new());
    tree.mount_root::<List>(&mut app, props.clone());
    tree.resize(100, 300);
    Self { tree, app, props }
  }

  fn show(&mut self, items: &[Line]) -> (usize, f32) {
    self.props.items.set(Arc::new(items.to_vec()));
    self.settle()
  }

  /// How often an estimate was asked for until the list came to rest, and how high its content is then.
  fn settle(&mut self) -> (usize, f32) {
    for _ in 0..6 {
      self.tree.request_redraw();
      self.tree.pass(&mut self.app, &TestSurface);
    }
    (
      self.props.asked.swap(0, Ordering::Relaxed),
      self.props.scroll.content_height(),
    )
  }
}

#[test]
fn an_estimate_is_asked_for_once_for_each_item() {
  let mut items = lines(0..1_000);
  let mut log = Log::open(&items);
  assert_eq!(log.settle(), (1_000, 20_000.0));

  for text in 1..4 {
    items[999].text = text;
    assert_eq!(log.show(&items), (1, 20_000.0), "the last line is being written");
  }
  items.extend(lines(1_000..1_002));
  assert_eq!(log.show(&items), (2, 20_040.0), "two lines came");
  items.remove(700);
  assert_eq!(log.show(&items), (0, 20_020.0), "one went");
  assert_eq!(log.show(&items), (0, 20_020.0), "the same lines in a list made anew");

  log.props.scroll.set_scroll(0.0, 9_000.0);
  assert_eq!(log.settle().0, 0, "scrolled to rows not measured yet");
}

#[test]
fn a_row_that_unfolds_asks_for_no_estimate() {
  let mut log = Log::open(&lines(0..1_000));
  log.settle();
  for height in [30.0, 40.0, 50.0] {
    log.props.unfolded.set(Some((2, height)));
    assert_eq!(log.settle(), (0, 19_980.0 + height));
  }
}

#[test]
fn a_height_held_in_the_item_is_asked_for_again_when_it_changes() {
  let mut items = lines(0..1_000);
  let mut log = Log::open(&items);
  log.settle();
  for line in &mut items {
    line.height = 30.0;
  }
  assert_eq!(log.show(&items), (1_000, 30_000.0));
}
