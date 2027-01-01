//! The two pictures of its backdrop a glass shows (see
//! [`crate::layout::glass`]): one nearly sharp, and one so blurred that only
//! colours are left of it, the haze.
//!
//! Both are made from one copy of the backdrop and kept in one texture, side
//! by side, so a glass keeps one texture as a backdrop blur does, and takes
//! as many passes: each pass draws for both pictures. The sharp one is half
//! the size of the screen's pixels where these are fine enough, which the
//! system's is too, and the haze is made from a copy reduced so far that it
//! costs next to nothing.

#[cfg(feature = "render")]
use crate::layout::opacity_layer::{BlurPlan, LayerBlur, LayerBlurPass};
use crate::layout::{
  glass::Glass,
  opacity_layer::{MAX_BLUR_RADIUS, blur_pad, blur_sigma},
};

/// The blurs of a glass, as deviations in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassPictures {
  /// Of the picture that is seen; 0 for a sharp one.
  pub near: f32,
  /// Whether that picture is half the size of the screen's pixels.
  pub halved: bool,
  /// Of the haze; 0 for a glass without one.
  pub haze: f32,
}

impl GlassPictures {
  /// The pictures of `glass`, `amount` of it there, whose lengths are
  /// multiplied by `scale`. Without `hazed` nothing of the haze shows.
  pub(crate) fn new(glass: &Glass, hazed: bool, amount: f32, scale: f32) -> Self {
    let sigma = |radius: f32| blur_sigma(radius.clamp(0.0, MAX_BLUR_RADIUS)) * scale;
    Self {
      near: sigma(glass.blur) * amount,
      // A glass that comes starts from the backdrop as it is.
      halved: glass.haze.is_some() && scale >= FINE_SCALE && amount >= 0.5,
      haze: glass.haze.filter(|_| hazed).map_or(0.0, |haze| sigma(haze.blur)),
    }
  }

  /// The one blur a render engine that draws no glass puts in its place,
  /// wide enough for words on it to be read.
  pub(crate) fn one_blur(&self) -> f32 {
    self.near.max(self.haze / 3.0).max(0.1)
  }

  /// How far past the pixels a glass shows its pictures are made from, in
  /// whole physical pixels, `reach` past them being shown (see
  /// [`GlassCmd::reach`](crate::layout::glass::GlassCmd::reach)). The haze
  /// is read two deviations out: what lies further is under a twentieth of
  /// it, and would be most of what is copied.
  pub(crate) fn pad(&self, reach: f32) -> i32 {
    let near = blur_pad(self.near, true) + reach.max(0.0).ceil() as i32;
    let haze = if self.haze > 0.0 {
      (self.haze * 2.0).ceil() as i32
    } else {
      0
    };
    near.max(haze)
  }
}

/// Physical pixels to a logical one from which half the pixels are enough
/// for the picture that is seen.
const FINE_SCALE: f32 = 1.75;

/// How a render engine makes a glass's pictures out of the copied backdrop,
/// and where they lie in the texture that is kept.
#[cfg(feature = "render")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlassPlan {
  pub near: GlassTile,
  pub haze: Option<GlassTile>,
  /// The size of the texture that holds both.
  pub size: [u32; 2],
}

/// One picture of a glass in its texture.
#[cfg(feature = "render")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlassTile {
  pub plan: BlurPlan,
  /// The texel its top left corner is at.
  pub at: [u32; 2],
  /// Whether it is blurred once it is reduced.
  pub blurred: bool,
}

/// What a pass of a glass's pictures reads.
#[cfg(feature = "render")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlassSource {
  /// The copy of the backdrop.
  Copied,
  /// What the pass before left, each picture at its place.
  Before,
}

#[cfg(feature = "render")]
impl GlassPlan {
  pub(crate) fn new(blur: &LayerBlur, pictures: &GlassPictures) -> Self {
    let of = |sigma: f32, halved: bool| {
      let (plan, blurred) = BlurPlan::of_picture(blur, sigma, if halved { 2 } else { 1 });
      GlassTile {
        plan,
        at: [0, 0],
        blurred,
      }
    };
    let near = of(pictures.near, pictures.halved);
    let [width, height] = near.plan.size;
    if pictures.haze <= 0.0 {
      return Self {
        near,
        haze: None,
        size: [width, height],
      };
    }
    let mut haze = of(pictures.haze, false);
    let [haze_width, haze_height] = haze.plan.size;
    // Below the near picture or beside it, whichever leaves less of the texture empty.
    let below = [width.max(haze_width), height + haze_height];
    let beside = [width + haze_width, height.max(haze_height)];
    let area = |size: [u32; 2]| u64::from(size[0]) * u64::from(size[1]);
    let size = if area(below) <= area(beside) {
      haze.at = [0, height];
      below
    } else {
      haze.at = [width, 0];
      beside
    };
    Self {
      near,
      haze: Some(haze),
      size,
    }
  }

  /// The pictures, each with which of the two it is.
  fn tiles(&self) -> impl Iterator<Item = (usize, GlassTile)> {
    [Some(self.near), self.haze]
      .into_iter()
      .enumerate()
      .filter_map(|(index, tile)| Some((index, tile?)))
  }

  /// Whether any picture is blurred, and whether one is reduced before it
  /// is: each takes a texture on the way.
  pub(crate) fn between(&self) -> (bool, bool) {
    let blurred = self.tiles().any(|(_, tile)| tile.blurred);
    let reduced = self.tiles().any(|(_, tile)| tile.blurred && tile.plan.reduction > 1);
    (blurred, reduced)
  }

  /// What the pass that reduces the pictures that are blurred afterwards
  /// draws, from the copy of `blur`'s rectangle in a `source` sized texture:
  /// which picture each draw is for, and its uniforms.
  pub(crate) fn reduce(&self, blur: &LayerBlur, source: [u32; 2], target: [u32; 2]) -> Vec<(usize, LayerBlurPass)> {
    self
      .tiles()
      .filter(|(_, tile)| tile.blurred && tile.plan.reduction > 1)
      .map(|(index, tile)| {
        (
          index,
          LayerBlurPass::reduce_to(blur, &tile.plan, tile.at, source, target),
        )
      })
      .collect()
  }

  /// What the horizontal pass draws, and what each draw reads: a picture
  /// that was not reduced is read from the copy. `copied` and `before` are
  /// the sizes of the two textures.
  pub(crate) fn horizontal(
    &self,
    copied: [u32; 2],
    before: [u32; 2],
    target: [u32; 2],
  ) -> Vec<(usize, GlassSource, LayerBlurPass)> {
    self
      .tiles()
      .filter(|(_, tile)| tile.blurred)
      .map(|(index, tile)| {
        if tile.plan.reduction > 1 {
          let pass = LayerBlurPass::gaussian_at(&tile.plan, tile.at, tile.at, [1.0, 0.0], before, target);
          (index, GlassSource::Before, pass)
        } else {
          let pass = LayerBlurPass::gaussian_at(&tile.plan, [0, 0], tile.at, [1.0, 0.0], copied, target);
          (index, GlassSource::Copied, pass)
        }
      })
      .collect()
  }

  /// What the last pass draws into the texture that is kept: the vertical
  /// blur of each picture that is blurred, and the others from the copy.
  pub(crate) fn finish(
    &self,
    blur: &LayerBlur,
    copied: [u32; 2],
    before: [u32; 2],
    target: [u32; 2],
  ) -> Vec<(usize, GlassSource, LayerBlurPass)> {
    self
      .tiles()
      .map(|(index, tile)| {
        if tile.blurred {
          let pass = LayerBlurPass::gaussian_at(&tile.plan, tile.at, tile.at, [0.0, 1.0], before, target);
          (index, GlassSource::Before, pass)
        } else {
          let pass = LayerBlurPass::reduce_to(blur, &tile.plan, tile.at, copied, target);
          (index, GlassSource::Copied, pass)
        }
      })
      .collect()
  }
}
