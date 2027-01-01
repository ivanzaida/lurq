//! What the pass that puts a glass back is told (`shaders/glass.wgsl`).

use crate::layout::{
  glass::{GlassCmd, MAX_GLASS_SHAPES},
  glass_pictures::{GlassPlan, GlassTile},
  opacity_layer::{LayerBlurPass, LayerCmd, TargetSpace},
};

/// Uniforms of the pass that puts a blurred backdrop back as glass: where
/// its two pictures are read, the clips, the material and the shapes, in the
/// pixels of the target the pass draws into.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct GlassPass {
  /// As a [`LayerBlurPass`]'s that composites a finished blur; `source` is
  /// the near picture's scale, and `limit` the texels it is in.
  pub rect: [f32; 4],
  pub target: [f32; 4],
  pub source: [f32; 4],
  pub limit: [f32; 4],
  /// The same for the haze: the offset added to a target pixel and the scale
  /// to texels, then how much of it is laid over; and the texels it is in.
  pub haze_source: [f32; 4],
  pub haze_limit: [f32; 4],
  pub clip: [f32; 4],
  pub clip_inverse: [f32; 4],
  pub clip_radii: [f32; 4],
  pub outer_clip: [f32; 4],
  pub outer_clip_radii: [f32; 4],
  /// The clips' scale, the opacity, the number of shapes, the merge
  /// distance.
  pub cut: [f32; 4],
  /// How much of what is outside shows at the edge, how far out its very
  /// edge reads, the width of that curve, and the dispersion.
  pub optics: [f32; 4],
  /// Black, white, ceiling, saturation.
  pub tone: [f32; 4],
  /// Brightness, how far the haze lifts, how far it brings down, the glow.
  pub look: [f32; 4],
  pub tint: [f32; 4],
  /// The shadow's radius, distance down and alpha, then the light a large
  /// glass takes up.
  pub shadow: [f32; 4],
  /// The vector toward the light, the rim's light, and how far round it
  /// reaches, in radians.
  pub light: [f32; 4],
  /// The dark line beside the glass and above and below it, the target
  /// pixels to a logical one, and the rim's gain.
  pub edge: [f32; 4],
  /// A touch's centre in the target's pixels, its radius and strength.
  pub touch: [f32; 4],
  /// Each shape: its centre in the target's pixels and half size, its
  /// inverse matrix, its radii, and its scale with its bend and its bezel.
  pub shapes: [[f32; 16]; MAX_GLASS_SHAPES],
}

impl GlassPass {
  /// The pass that puts `glass` back from the pictures `plan` made of its
  /// `layer`, in a texture of `size`, into `parent`.
  pub(crate) fn new(
    glass: &GlassCmd,
    layer: &LayerCmd,
    plan: &GlassPlan,
    parent: &TargetSpace,
    size: [u32; 2],
  ) -> Self {
    let origin = parent.origin;
    let mut shapes = [[0.0; 16]; MAX_GLASS_SHAPES];
    for ((slot, shape), lens) in shapes.iter_mut().zip(glass.shapes()).zip(&glass.lenses) {
      slot[..4].copy_from_slice(&[
        shape.center[0] - origin[0],
        shape.center[1] - origin[1],
        shape.half[0],
        shape.half[1],
      ]);
      slot[4..8].copy_from_slice(&shape.inverse);
      slot[8..12].copy_from_slice(&shape.radii);
      slot[12..15].copy_from_slice(&[shape.scale, lens[0], lens[1]]);
    }
    let read = |tile: &GlassTile| {
      let pass = LayerBlurPass::composite(layer, &tile.plan, parent, size);
      let (x, y) = (tile.at[0] as f32, tile.at[1] as f32);
      let reduction = tile.plan.reduction as f32;
      let offset = [pass.target[2] + x * reduction, pass.target[3] + y * reduction];
      let limit = [
        pass.limit[0] + x,
        pass.limit[1] + y,
        pass.limit[2] + x,
        pass.limit[3] + y,
      ];
      (pass, offset, limit)
    };
    let (near, offset, limit) = read(&plan.near);
    let (haze_source, haze_limit) = plan.haze.as_ref().map_or(([0.0; 4], [0.0; 4]), |tile| {
      let (pass, offset, limit) = read(tile);
      ([offset[0], offset[1], pass.source[0], glass.haze[0]], limit)
    });
    Self {
      rect: near.rect,
      target: [near.target[0], near.target[1], offset[0], offset[1]],
      source: near.source,
      limit,
      haze_source,
      haze_limit,
      clip: near.clip,
      clip_inverse: near.clip_inverse,
      clip_radii: near.clip_radii,
      outer_clip: near.outer_clip,
      outer_clip_radii: near.outer_clip_radii,
      cut: [near.mode[2], near.kernel[3], glass.count as f32, glass.merge],
      optics: [glass.outside[0], glass.outside[1], glass.outside[2], glass.dispersion],
      tone: [glass.tone.black, glass.tone.white, glass.tone.ceiling, glass.saturation],
      look: [glass.brightness, glass.haze[1], glass.haze[2], glass.glow],
      tint: glass.tint,
      shadow: [glass.shadow[0], glass.shadow[1], glass.shadow[2], glass.lift],
      light: [
        glass.light[0],
        glass.light[1],
        glass.rim,
        glass.rim_spread.max(1.0).to_radians(),
      ],
      edge: [glass.outline[0], glass.outline[1], glass.point, glass.rim_gain],
      touch: [
        glass.touch[0] - origin[0],
        glass.touch[1] - origin[1],
        glass.touch[2],
        glass.touch[3],
      ],
      shapes,
    }
  }
}
