//! What is said of a frame that stays on the graphics card, whichever system's surfaces it is in: the part of the
//! surface that is the picture, what is let go of once the card has finished with it, and how the frames were
//! found to come to the screen.

use std::{
  any::Any,
  sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
  },
};

use super::CardFramesWay;

/// The part of a texture that is the picture, in the texture's own pixels: a decoder's texture is as large as
/// what it codes (1920 by 1088), and the picture a part of it (1920 by 1080).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardCrop {
  pub left: u32,
  pub top: u32,
  pub width: u32,
  pub height: u32,
}

/// What is let go of when the card has finished with a frame.
pub type CardLease = Arc<dyn Any + Send + Sync>;

/// The way frames were found to come: nothing before they are opened, and then a [`CardFramesWay`] and one.
#[derive(Default)]
pub(super) struct FoundWay(AtomicU8);

impl FoundWay {
  pub(super) fn get(&self) -> Option<CardFramesWay> {
    match self.0.load(Ordering::Acquire) {
      1 => Some(CardFramesWay::Card),
      2 => Some(CardFramesWay::Memory),
      3 => Some(CardFramesWay::Nowhere),
      _ => None,
    }
  }

  #[cfg_attr(not(any(feature = "wgpu", feature = "dx12")), allow(dead_code))]
  pub(super) fn set(&self, way: CardFramesWay) {
    let way = match way {
      CardFramesWay::Card => 1,
      CardFramesWay::Memory => 2,
      CardFramesWay::Nowhere => 3,
    };
    self.0.store(way, Ordering::Release);
  }
}
