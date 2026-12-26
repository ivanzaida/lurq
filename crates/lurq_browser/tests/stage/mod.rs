//! A window nobody sees, for a tree to be driven in.
#![allow(dead_code)]

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod sys;
#[cfg(windows)]
#[path = "win.rs"]
mod sys;

use std::{
  cell::RefCell,
  time::{Duration, Instant},
};

use lurq::app::{App, Tree, events::MouseButton};
#[allow(unused_imports)]
pub use sys::UNSEEN;
pub use sys::{Away, pass};

pub struct Stage {
  pub app: App,
  pub tree: Tree,
  pub window: Away,
}

impl Stage {
  pub fn new(app: App, mut tree: Tree) -> Self {
    tree.resize(1280, 760);
    Self {
      app,
      tree,
      window: Away::new(),
    }
  }

  pub fn pass(&mut self) {
    pass(&mut self.tree, &mut self.app, &self.window);
  }

  pub fn until<T>(&mut self, what: &str, is: impl Fn(&mut Self) -> Option<T>) -> T {
    let from = Instant::now();
    loop {
      self.pass();
      if let Some(is) = is(self) {
        return is;
      }
      if from.elapsed() > Duration::from_secs(10) {
        panic!("not so in time: {what}; shown: {:?}", self.texts());
      }
      std::thread::sleep(Duration::from_millis(20));
    }
  }

  pub fn press(&mut self, x: f32, y: f32, button: MouseButton) {
    self.tree.mouse_move(x, y);
    self.tree.mouse_down(x, y, button);
    self.tree.mouse_up(x, y, button);
  }

  /// The middle of what says this, where it is drawn.
  pub fn says(&mut self, text: &str) -> Option<(f32, f32)> {
    let found = self.tree.find_element(|element| element.text_content() == Some(text))?;
    let at = found.bounds();
    (at.width > 0.0 && at.height > 0.0).then_some((at.x + at.width / 2.0, at.y + at.height / 2.0))
  }

  /// All that is said, for a test that fails.
  pub fn texts(&mut self) -> Vec<String> {
    let all = RefCell::new(Vec::new());
    self.tree.find_element(|element| {
      all.borrow_mut().extend(element.text_content().map(str::to_owned));
      false
    });
    all.into_inner()
  }

  /// Waits for it to stand still, for what opens comes with a motion, and presses it.
  pub fn press_what_says(&mut self, text: &str) {
    let still = |stage: &mut Self| {
      let first = stage.says(text)?;
      std::thread::sleep(Duration::from_millis(60));
      stage.pass();
      (stage.says(text) == Some(first)).then_some(first)
    };
    let (x, y) = self.until(text, still);
    self.press(x, y, MouseButton::Left);
  }

  pub fn key(&mut self, name: &str) {
    self.tree.key_down(name.into(), name.into(), false, false, false);
    self.tree.key_up(name.into(), name.into(), false, false, false);
  }
}
