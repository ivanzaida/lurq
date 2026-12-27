use std::sync::Arc;

use lurq_browser_engine::{Frame, Picture};
use objc2_core_video::{
  CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferLockBaseAddress,
  CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};

pub struct Card;

#[derive(Clone)]
pub struct Shown {
  pub size: (u32, u32),
  picture: Arc<Picture>,
}

impl Shown {
  pub fn is_ready(&self) -> bool {
    true
  }
}

impl Card {
  pub fn new() -> Self {
    Self
  }

  pub fn colors(&self, frame: &Shown, points: &[(u32, u32)]) -> Vec<[u8; 3]> {
    let how = CVPixelBufferLockFlags::ReadOnly;
    unsafe {
      let buffer = frame.picture.as_ptr().cast::<CVPixelBuffer>().as_ref();
      assert_eq!(CVPixelBufferLockBaseAddress(buffer, how), 0);
      let (bytes, line) = (
        CVPixelBufferGetBaseAddress(buffer).cast::<u8>(),
        CVPixelBufferGetBytesPerRow(buffer),
      );
      let color = |(x, y): &(u32, u32)| {
        let at = bytes.add(*y as usize * line + *x as usize * 4);
        [at.add(2).read(), at.add(1).read(), at.read()]
      };
      let colors = points.iter().map(color).collect();
      CVPixelBufferUnlockBaseAddress(buffer, how);
      colors
    }
  }

  pub fn opens(&self, frame: Frame) -> Shown {
    Shown {
      size: frame.size,
      picture: Arc::new(frame.picture),
    }
  }
}
