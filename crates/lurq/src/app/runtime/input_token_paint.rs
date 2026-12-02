//! Exact input glyph paint; no string shaping or wrapping after layout.
use super::*;
use crate::{app::glyph_engine::GlyphEngine, layout::quad::DecoratedInputLayout};

#[cfg(test)]
#[path = "../../../tests/input/text_input/token_paint.rs"]
mod tests;

/// A text of more glyphs than this draws those in view alone, and keeps no commands for all of them.
const LONG_TEXT_GLYPHS: usize = 4096;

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
  let ink = ink.filter(|ink| !ink.is_empty());
  // A long text (a document) draws the glyphs of what is seen of it: those in the band its clip shows, and
  // a row beside it. Its glyphs are rasterized as they come into view, never all at once.
  let seen = (clip.active && quad.transform.is_identity() && layout.glyphs.len() > LONG_TEXT_GLYPHS).then(|| {
    let top = clip.y / scale - quad.y;
    let beside = (layout.line_height * 4.0).max(128.0);
    layout.glyphs_between(top - beside, top + clip.height / scale + beside)
  });
  // The common case, an untransformed input without text shadows, reuses
  // the glyph commands of the frame before.
  if seen.is_none()
    && ink.is_none()
    && quad.transform.is_identity()
    && layout.glyphs.iter().all(|glyph| glyph.shadow.is_none())
  {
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
  for glyph in seen.unwrap_or(&layout.glyphs) {
    let start = out.len();
    engine.rasterize_input_glyph(glyph, origin, scale * raster, out);
    // A glyph of what the layout draws beside its text has the bytes of its own word, and is no part of a range.
    let inked = ink.filter(|_| !glyph.label).and_then(|ink| {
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
