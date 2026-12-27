//! A small window without a screen: an app and a tree drawn by a closure, driven by a mouse and a keyboard.

use std::{
  sync::{Arc, Mutex},
  time::Instant,
};

use lurq::{
  app::{
    App, Tree,
    component::Component,
    ctx::Ctx,
    events::{MouseButton, ScrollPhase},
    runtime::ClipboardWriter,
  },
  core::ElementRect,
  layout::quad::QuadContent,
  node::{Element, color::Color},
};

#[derive(Clone)]
struct Draws(Arc<dyn Fn(&mut Ctx) -> Element + Send + Sync>);

impl PartialEq for Draws {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.0, &other.0)
  }
}

#[cfg(feature = "devtools")]
impl lurq::app::component::DevtoolsInspectable for Draws {
  fn write_info(&self, _: &mut Vec<lurq::app::component::ComponentInfo>) {}
}

struct Page;

impl Component for Page {
  type Props = Draws;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let draws = ctx.props::<Draws>().clone();
    (draws.0)(ctx)
  }
}

/// A clipboard of the test's own: its copies stay off the machine's.
#[derive(Clone, Default)]
struct Clipboard(Arc<Mutex<Option<String>>>);

impl ClipboardWriter for Clipboard {
  fn write_text(&self, text: &str) -> bool {
    *self.0.lock().unwrap() = Some(text.to_owned());
    true
  }
}

pub struct Window {
  pub app: App,
  pub tree: Tree,
  clipboard: Clipboard,
}

impl Window {
  pub fn of(width: u32, height: u32, draws: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) -> Self {
    let (mut app, mut tree, clipboard) = (App::new(), Tree::new(), Clipboard::default());
    tree.resize(width, height);
    tree.set_timer_clock(Some(Instant::now()));
    tree.set_clipboard_writer(Some(Arc::new(clipboard.clone())));
    tree.mount_root::<Page>(&mut app, Draws(Arc::new(draws)));
    let mut window = Self { app, tree, clipboard };
    window.turn();
    window
  }

  /// Passes until what was asked for has been drawn.
  pub fn turn(&mut self) {
    for _ in 0..3 {
      self.tree.pass_headless(&mut self.app);
    }
  }

  pub fn bounds(&mut self, id: &str) -> ElementRect {
    self.tree.get_element_by_id_mut(id).unwrap().bounds().unwrap()
  }

  pub fn middle(&mut self, id: &str) -> (f32, f32) {
    let bounds = self.bounds(id);
    (bounds.x + bounds.width / 2.0, bounds.y + bounds.height / 2.0)
  }

  pub fn press(&mut self, x: f32, y: f32) {
    self.tree.mouse_move(x, y);
    self.tree.mouse_down(x, y, MouseButton::Left);
    self.turn();
  }

  pub fn move_to(&mut self, x: f32, y: f32) {
    self.tree.mouse_move(x, y);
    self.turn();
  }

  pub fn release(&mut self, x: f32, y: f32) {
    self.tree.mouse_up(x, y, MouseButton::Left);
    self.turn();
  }

  pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
    self.press(from.0, from.1);
    if from != to {
      self.move_to(to.0, to.1);
    }
    self.release(to.0, to.1);
  }

  pub fn click_at(&mut self, x: f32, y: f32) {
    self.drag((x, y), (x, y));
  }

  pub fn click(&mut self, id: &str) {
    let (x, y) = self.middle(id);
    self.click_at(x, y);
  }

  pub fn scroll(&mut self, x: f32, y: f32, delta_y: f32) {
    self.tree.scroll(x, y, 0.0, delta_y, ScrollPhase::Scroll);
    self.turn();
  }

  pub fn key(&mut self, key: &str) {
    self.tree.key_down(key.into(), key.into(), false, false, false);
    self.tree.key_up(key.into(), key.into(), false, false, false);
    self.turn();
  }

  /// What the platform's shortcut for a copy puts on the clipboard now, if anything.
  pub fn copied(&mut self) -> Option<String> {
    self.clipboard.0.lock().unwrap().take();
    super::shortcut(&mut self.tree, "c", "KeyC", false);
    self.clipboard.0.lock().unwrap().take()
  }

  pub fn focus(&self) -> Option<String> {
    self.tree.focused_element()?.id().map(str::to_owned)
  }

  /// The place of the first rectangle of `color` in the order of painting.
  pub fn painted(&self, color: Color) -> Option<usize> {
    let quads = self.tree.painted_quads();
    quads
      .iter()
      .position(|quad| matches!(&quad.content, QuadContent::Rect { color: it, .. } if *it == color))
  }
}

/// What `work` gives, run on a thread of its own: a work that hangs fails the test after `seconds` and leaves its
/// thread behind.
pub fn within<T: Send + 'static>(seconds: u64, work: impl FnOnce() -> T + Send + 'static) -> T {
  let (done, answer) = std::sync::mpsc::channel();
  let thread = std::thread::spawn(move || {
    let _ = done.send(work());
  });
  match answer.recv_timeout(std::time::Duration::from_secs(seconds)) {
    Ok(answer) => answer,
    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("it still hangs after {seconds} seconds"),
    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => match thread.join() {
      Err(panic) => std::panic::resume_unwind(panic),
      Ok(()) => unreachable!("the work ended with no answer"),
    },
  }
}
