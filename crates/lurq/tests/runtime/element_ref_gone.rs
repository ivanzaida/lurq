//! What an `ElementRef` says once its element has left the tree: it is not attached, and its box is the last it had
//! (#517).

use lurq::{
  app::{App, Tree, component::Component, ctx::Ctx},
  components::{Column, Rect},
  core::{ElementRef, Signal},
  node::Element,
};

/// Which rows there are, and which of them has the ref.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
  First,
  Second,
  Neither,
}

impl lurq::app::component::DevtoolsInspectable for Shown {
  fn write_info(&self, _buffer: &mut Vec<lurq::app::component::ComponentInfo>) {}
}

#[derive(Clone)]
struct Props {
  shown: Signal<Shown>,
  row: ElementRef,
}

impl PartialEq for Props {
  fn eq(&self, _: &Self) -> bool {
    true
  }
}

impl lurq::app::component::DevtoolsInspectable for Props {
  fn write_info(&self, _buffer: &mut Vec<lurq::app::component::ComponentInfo>) {}
}

struct Rows;

impl Component for Rows {
  type Props = Props;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Props { shown, row } = ctx.props::<Props>().clone();
    let known = match shown.get() {
      Shown::First => Some(
        Column::new()
          .key("first")
          .ref_element(row)
          .child(Rect::new(10.0, 10.0).id("inside")),
      ),
      Shown::Second => Some(
        Column::new()
          .key("second")
          .ref_element(row)
          .child(Rect::new(20.0, 20.0)),
      ),
      Shown::Neither => None,
    };
    Column::new()
      .spacing(0.0)
      .child(Rect::new(50.0, 5.0))
      .with_children(known)
  }
}

fn window(props: &Props) -> (App, Tree) {
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.resize(200, 100);
  tree.mount_root::<Rows>(&mut app, props.clone());
  tree.pass_headless(&mut app);
  (app, tree)
}

fn props(shown: Shown) -> Props {
  Props {
    shown: Signal::new(shown),
    row: ElementRef::new(),
  }
}

#[test]
fn a_ref_is_attached_while_its_element_is_in_the_tree() {
  let props = props(Shown::First);
  assert!(!props.row.is_attached(), "nothing is laid out yet");
  let (mut app, mut tree) = window(&props);
  assert!(props.row.is_attached());
  let last = props.row.bounds();

  props.shown.set(Shown::Neither);
  tree.pass_headless(&mut app);
  assert!(!props.row.is_attached(), "its element is gone");
  assert_eq!(props.row.bounds(), last, "the box is the last the element had");

  props.shown.set(Shown::First);
  tree.pass_headless(&mut app);
  assert!(props.row.is_attached(), "it is back");
}

#[test]
fn a_ref_that_moves_to_another_element_stays_attached() {
  let props = props(Shown::First);
  let (mut app, mut tree) = window(&props);
  props.shown.set(Shown::Second);
  tree.pass_headless(&mut app);
  assert!(props.row.is_attached());
  assert_eq!(props.row.width(), 20.0, "the box is the other element's");
  tree.request_redraw();
  tree.pass_headless(&mut app);
  assert!(props.row.is_attached());
}

/// An element that goes from one window to another is attached in the second, whichever is laid out last.
#[test]
fn a_ref_that_moves_to_another_window_stays_attached() {
  let row = ElementRef::new();
  let of = |shown| Props {
    shown: Signal::new(shown),
    row: row.clone(),
  };
  let (from, to) = (of(Shown::First), of(Shown::Neither));
  let (mut first_app, mut first) = window(&from);
  let (mut second_app, mut second) = window(&to);
  assert!(row.is_attached());

  to.shown.set(Shown::Second);
  second.pass_headless(&mut second_app);
  from.shown.set(Shown::Neither);
  first.pass_headless(&mut first_app);
  assert!(row.is_attached());
  drop(first);
  assert!(row.is_attached());
  drop(second);
  assert!(!row.is_attached(), "the window it was in is gone");
}

/// `find_element` gives a ref to an element that was built with none.
#[test]
fn a_ref_that_was_looked_up_is_attached_while_its_element_is_there() {
  let props = props(Shown::First);
  let (mut app, mut tree) = window(&props);
  let found = tree
    .find_element(|element| element.id() == Some("inside"))
    .expect("what is in the row");
  assert!(found.is_attached());
  for width in [210, 220] {
    // Another width of the window lays all of it out again, with nothing rendered.
    tree.resize(width, 100);
    tree.pass_headless(&mut app);
    assert!(found.is_attached(), "its element is still there");
  }
  props.shown.set(Shown::Neither);
  tree.pass_headless(&mut app);
  assert!(!found.is_attached());
}
