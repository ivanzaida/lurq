//! Who is shown a page's frames, and looks at the colors in them.

#[cfg(target_os = "macos")]
#[path = "mac_frames.rs"]
mod card;
#[cfg(windows)]
#[path = "win_frames.rs"]
mod card;

use std::{
  collections::VecDeque,
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use card::{Card, Shown};
use lurq_browser_engine::{Frame, FrameSink};

pub struct Shared {
  pub size: Mutex<(u32, u32)>,
  /// The newest is last; as many are held as `held` says.
  pub shown: Mutex<VecDeque<Shown>>,
  pub held: Mutex<usize>,
  card: Card,
}

pub struct Sink(pub Arc<Shared>);

pub const UNSEEN: (u32, u32) = (0, 0);
/// A window is drawn in the colors of its display, which round those of a page.
const ROUNDS: u8 = 4;

impl Shared {
  pub fn new(size: (u32, u32)) -> Arc<Self> {
    Arc::new(Self {
      size: Mutex::new(size),
      shown: Mutex::default(),
      held: Mutex::new(1),
      card: Card::new(),
    })
  }

  pub fn newest(&self) -> Option<Shown> {
    let shown = self.shown.lock().unwrap().back().cloned()?;
    shown.is_ready().then_some(shown)
  }

  /// Colors of the frame at the points, red first, read in one copy.
  pub fn colors(&self, frame: &Shown, points: &[(u32, u32)]) -> Vec<[u8; 3]> {
    self.card.colors(frame, points)
  }

  pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
    // Copying from outside a texture loses the device.
    let frame = self.newest().filter(|frame| x < frame.size.0 && y < frame.size.1)?;
    Some(self.colors(&frame, &[(x, y)])[0])
  }

  pub fn wait_for(&self, at: (u32, u32), wanted: [u8; 3], within: Duration) -> Duration {
    let from = Instant::now();
    let mut last = None;
    while from.elapsed() < within {
      last = self.pixel(at.0, at.1);
      if last.is_some_and(|color| color.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= ROUNDS)) {
        return from.elapsed();
      }
      std::thread::sleep(Duration::from_micros(200));
    }
    panic!("the pixel at {at:?} is {last:?}, not {wanted:?}, after {within:?}");
  }
}

impl FrameSink for Sink {
  fn size(&self) -> Option<(u32, u32)> {
    Some(*self.0.size.lock().unwrap()).filter(|size| *size != UNSEEN)
  }

  fn scale(&self) -> f64 {
    1.0
  }

  #[cfg(windows)]
  fn adapter(&self) -> Option<(u32, i32)> {
    Some(self.0.card.adapter)
  }

  fn show(&self, frame: Frame) {
    let shown = self.0.card.opens(frame);
    let mut all = self.0.shown.lock().unwrap();
    all.push_back(shown);
    let held = *self.0.held.lock().unwrap();
    while all.len() > held {
      all.pop_front();
    }
  }
}
