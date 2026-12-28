//! What a component's handlers move the focus with: `FocusHandle::tab`, and the element marked `autofocus` in one that
//! is focused.

use std::sync::{
  Arc, Mutex,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{
    App, Tree,
    component::{Component, DevtoolsInspectable},
    ctx::{Ctx, FocusHandle},
  },
  components::{Button, Column, Row},
  core::ElementRef,
  node::Element,
};

#[derive(Clone)]
struct Given {
  /// How many buttons stand before the one that takes the Tab key.
  before: usize,
  told: Arc<Mutex<Option<(FocusHandle, ElementRef)>>>,
  came: Arc<AtomicUsize>,
}

impl PartialEq for Given {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.came, &other.came)
  }
}

impl DevtoolsInspectable for Given {}

struct Page(ElementRef);

impl Component for Page {
  type Props = Given;

  fn create(ctx: &mut Ctx) -> Self {
    let asks = ctx.element_ref();
    let told = ctx.props::<Given>().told.clone();
    *told.lock().unwrap() = Some((ctx.focus_handle(), asks.clone()));
    Self(asks)
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let given = ctx.props::<Given>().clone();
    let button = |id: &str| Button::new("b").id(id).tab_index(0).size(50.0, 20.0);
    let before = (0..given.before).map(|n| button(&format!("before-{n}")));
    let asks = Row::new()
      .ref_element(self.0.clone())
      .child(button("first").tab_stop(false))
      .child(button("marked").tab_stop(false).autofocus(true));
    Column::new()
      .with_children(before)
      .child(button("own").on_focus(move || {
        given.came.fetch_add(1, Ordering::Relaxed);
      }))
      .child(asks)
  }
}

struct Window {
  app: App,
  tree: Tree,
  focus: FocusHandle,
  asks: ElementRef,
  came: Arc<AtomicUsize>,
}

impl Window {
  fn new(before: usize) -> Self {
    let (mut app, mut tree) = (App::new(), Tree::new());
    let (told, came) = (Arc::new(Mutex::new(None)), Arc::<AtomicUsize>::default());
    tree.mount_root::<Page>(
      &mut app,
      Given {
        before,
        told: told.clone(),
        came: came.clone(),
      },
    );
    tree.pass_headless(&mut app);
    let (focus, asks) = told.lock().unwrap().take().expect("the page was made");
    Self {
      app,
      tree,
      focus,
      asks,
      came,
    }
  }

  fn at(&mut self) -> Option<String> {
    self.tree.pass_headless(&mut self.app);
    self.tree.focused_element()?.id().map(str::to_owned)
  }
}

#[test]
fn it_goes_as_tab_does_and_as_tab_with_shift() {
  let mut window = Window::new(2);
  for (back, to) in [(true, "own"), (true, "before-1"), (false, "own"), (false, "before-0")] {
    window.focus.tab(back);
    assert_eq!(window.at().as_deref(), Some(to));
  }
}

#[test]
fn the_only_stop_is_left_and_comes_back() {
  let mut window = Window::new(0);
  for times in 1..4 {
    window.focus.tab(false);
    assert_eq!(window.at().as_deref(), Some("own"));
    assert_eq!(window.came.load(Ordering::Relaxed), times);
  }
}

#[test]
fn the_one_marked_in_what_is_focused_takes_the_focus() {
  let mut window = Window::new(0);
  let asks = window.asks.clone();
  window.focus.focus(&asks);
  assert_eq!(window.at().as_deref(), Some("marked"));
}
