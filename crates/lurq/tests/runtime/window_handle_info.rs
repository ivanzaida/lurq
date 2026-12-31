//! What a kept window handle tells (#523): `info()` the window as it is at the call, and the fields read through the
//! handle the window as it was when the handle was made.

use std::sync::{
  Arc, Mutex,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{App, Tree, component::Component, ctx::Ctx, window::WindowHandle},
  components::Rect,
  node::Element,
};

#[test]
fn a_kept_handle_tells_the_size_of_now() {
  let mut tree = Tree::new();
  tree.resize(200, 100);
  let window = tree.window().handle();
  tree.resize(800, 600);
  assert_eq!(window.info().logical_width(), 800.0);
  assert_eq!(
    window.logical_width(),
    200.0,
    "read through the handle, the window it was made with"
  );
}

#[derive(Default, Clone)]
struct Seen {
  window: Arc<Mutex<Option<WindowHandle>>>,
  renders: Arc<AtomicUsize>,
}

impl PartialEq for Seen {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.window, &other.window) && Arc::ptr_eq(&self.renders, &other.renders)
  }
}

impl lurq::app::component::DevtoolsInspectable for Seen {
  fn write_info(&self, _buffer: &mut Vec<lurq::app::component::ComponentInfo>) {}
}

/// Asks the window it was given in every render, and never `ctx.window()`.
struct Page;

impl Component for Page {
  type Props = Seen;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let seen = ctx.props::<Seen>();
    seen.renders.fetch_add(1, Ordering::Relaxed);
    let window = seen.window.lock().unwrap().clone().expect("a window");
    let _ = window.info();
    Rect::new(10.0, 10.0)
  }
}

#[test]
fn asking_a_kept_handle_follows_nothing() {
  let seen = Seen::default();
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.resize(200, 100);
  *seen.window.lock().unwrap() = Some(tree.window().handle());
  tree.mount_root::<Page>(&mut app, seen.clone());
  tree.pass_headless(&mut app);
  let before = seen.renders.load(Ordering::Relaxed);
  tree.set_window_position(40, 50);
  tree.pass_headless(&mut app);
  assert_eq!(seen.window.lock().unwrap().as_ref().unwrap().info().x, 40);
  assert_eq!(
    seen.renders.load(Ordering::Relaxed),
    before,
    "the window moved, and the page follows none of it"
  );
}
