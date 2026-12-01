//! Exact input glyph paint; no string shaping or wrapping after layout.
use super::*;
use crate::{app::glyph_engine::GlyphEngine, layout::quad::DecoratedInputLayout};

#[cfg(test)]
#[path = "../../../tests/input/text_input/token_paint.rs"]
mod tests;

/// `ink` are colors that ranges of the layout's text are painted in, in place of its own: see
/// `QuadContent::DecoratedInput`.
#[allow(clippy::too_many_arguments)]
fn paint_input_glyphs(
  engine: &mut GlyphEngine,
  layout: &std::sync::Arc<DecoratedInputLayout>,
  ink: Option<&[(std::ops::Range<usize>, crate::node::color::Color)]>,
  quad: &Quad,
  scale: f32,
  order: usize,
  clip: ClipRect,
  out: &mut Vec<GlyphCmd>,
) {
  let raster = if quad.transform.is_identity() {
    1.0
  } else {
    transformed_text_raster_scale(quad.transform)
  };
  let origin = (quad.x, quad.y);
  // The common case, an untransformed input without text shadows, reuses
  // the glyph commands of the frame before.
  let ink = ink.filter(|ink| !ink.is_empty());
  if ink.is_none() && quad.transform.is_identity() && layout.glyphs.iter().all(|glyph| glyph.shadow.is_none()) {
    let start = out.len();
    engine.rasterize_input_glyphs(layout, origin, scale, out);
    for command in &mut out[start..] {
      command.order = order;
      command.clip = clip;
      if quad.opacity < 1.0 {
        command.color[3] *= quad.opacity.clamp(0.0, 1.0);
      }
    }
    return;
  }
  let xf_origin = quad
    .transform_origin
    .map(|[x, y]| [(quad.x + x) * scale, (quad.y + y) * scale])
    .unwrap_or([
      (quad.x + quad.width * 0.5) * scale,
      (quad.y + quad.height * 0.5) * scale,
    ]);
  for glyph in &layout.glyphs {
    let start = out.len();
    engine.rasterize_input_glyph(glyph, origin, scale * raster, out);
    let inked = ink.and_then(|ink| {
      let at = glyph.glyph.start;
      ink
        .iter()
        .find(|(range, _)| range.contains(&at))
        .map(|(_, color)| *color)
    });
    for command in &mut out[start..] {
      if let Some(color) = inked {
        command.color = color.to_linear_f32_array();
      }
      command.x /= raster;
      command.y /= raster;
      command.width /= raster;
      command.height /= raster;
      command.order = order;
      command.clip = clip;
      if !quad.transform.is_identity() {
        command.transform = quad.transform.matrix_2x2();
        command.transform_origin = [xf_origin[0] - command.x, xf_origin[1] - command.y];
      }
    }
    if let Some(shadow) = glyph.shadow {
      append_text_shadow_glyphs(out, start, &shadow, scale);
    }
    if quad.opacity < 1.0 {
      for command in &mut out[start..] {
        command.color[3] *= quad.opacity.clamp(0.0, 1.0);
      }
    }
  }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_input_quad(
  engine: &mut GlyphEngine,
  layout: &std::sync::Arc<DecoratedInputLayout>,
  ink: Option<&[(std::ops::Range<usize>, crate::node::color::Color)]>,
  quad: &Quad,
  scale: f32,
  order: usize,
  clip: ClipRect,
  out: &mut Vec<GlyphCmd>,
) -> std::ops::Range<usize> {
  let start = out.len();
  paint_input_glyphs(engine, layout, ink, quad, scale, order, clip, out);
  start..out.len()
}
