//! Input while another thread writes signals: a press, a tap and a wheel are looked up in the layout of the tree they
//! reach, whatever was written between the layout and the look-up. A button that is under the pointer in every state
//! of the page hears every click (#516).

use std::{
  sync::atomic::{AtomicBool, Ordering},
  time::Duration,
};

use lurq::{
  app::{
    App, Tree,
    component::Component,
    ctx::Ctx,
    events::{MouseButton, ScrollPhase},
  },
  components::{Column, Rect},
  core::Signal,
  node::Element,
};

const TIMES: u32 = 1_500;

#[derive(Clone, lurq::DevtoolsInspectable)]
struct Props {
  beside: Signal<bool>,
  heard: Signal<u32>,
}

impl PartialEq for Props {
  fn eq(&self, other: &Self) -> bool {
    self.beside.id() == other.beside.id() && self.heard.id() == other.heard.id()
  }
}

/// A button that hears clicks and the wheel, with a line above it that comes and goes.
struct Button;

impl Component for Button {
  type Props = Props;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Props { beside, heard } = ctx.props::<Props>().clone();
    let above = beside.get().then(|| Rect::new(9.0, 1.0).key("above"));
    let clicked = heard.clone();
    Column::new().spacing(0.0).with_children(above).child(
      Rect::new(100.0, 40.0)
        .key("button")
        .on_click(move |_| clicked.update(|times| *times += 1))
        .on_wheel(move |_| heard.update(|times| *times += 1)),
    )
  }
}

/// How many of [`TIMES`] inputs the button heard while another thread added and removed the line above it.
fn heard(input: impl Fn(&mut Tree)) -> u32 {
  let props = Props {
    beside: Signal::new(false),
    heard: Signal::new(0),
  };
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.resize(200, 100);
  tree.mount_root::<Button>(&mut app, props.clone());
  tree.pass_headless(&mut app);
  let goes_on = AtomicBool::new(true);
  std::thread::scope(|threads| {
    threads.spawn(|| {
      while goes_on.load(Ordering::Relaxed) {
        props.beside.update(|beside| *beside = !*beside);
        std::thread::yield_now();
      }
    });
    for _ in 0..TIMES {
      input(&mut tree);
      tree.pass_headless(&mut app);
    }
    goes_on.store(false, Ordering::Relaxed);
  });
  props.heard.get_untracked()
}

#[test]
fn every_click_is_heard() {
  let clicks = heard(|tree| {
    tree.mouse_move(50.0, 20.0);
    tree.mouse_down(50.0, 20.0, MouseButton::Left);
    tree.mouse_up(50.0, 20.0, MouseButton::Left);
  });
  assert_eq!(clicks, TIMES);
}

#[test]
fn every_tap_is_heard() {
  let taps = heard(|tree| tree.touch_tap(50.0, 20.0, Duration::ZERO));
  assert_eq!(taps, TIMES);
}

#[test]
fn every_turn_of_the_wheel_is_heard() {
  let turns = heard(|tree| tree.wheel(50.0, 20.0, 0.0, -10.0, ScrollPhase::Scroll));
  assert_eq!(turns, TIMES);
}
