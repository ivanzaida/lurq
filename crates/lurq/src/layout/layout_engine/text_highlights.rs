//! The fills behind highlighted ranges of a `Text` or `RichText` leaf
//! (`Text::highlights`) and of a text input (`TextInput::highlights`): one
//! per laid-out line a range covers, from the carets of the painted layout,
//! as a selection is drawn. They go under the glyphs and under a selection.

use super::{LayoutEngine, intersect_clip, text_input_vertical_offset, transformed_quad_frame};
use crate::{
  layout::{
    layout_result::LayoutResult,
    quad::{ClipRect, Quad, QuadContent},
  },
  node::{
    border::{BorderPlacement, BorderRadius, ResolvedBorder, ResolvedBorders},
    node::Node,
    node_kind::{NodeKind, TextInputState, TextState},
    text_highlight::TextHighlight,
    transform::Transform2D,
  },
};

impl LayoutEngine {
  /// The text a highlight of `node` is in: its state, its value, and the
  /// height of one of its lines. `None` for a node that is not text.
  fn highlighted_text<'n>(&self, node: &'n Node) -> Option<(&'n TextState, String, f32)> {
    match node.node_kind() {
      NodeKind::Text { state, style, .. } => {
        let style = style.resolve(&self.typography.borrow(), &self.palette.borrow());
        Some((
          state,
          node.text_content().unwrap_or_default().to_owned(),
          style.font_size * style.line_height,
        ))
      }
      NodeKind::RichText { state, spans, .. } => Some((
        state,
        node.rich_text_value().unwrap_or_default(),
        spans
          .first()
          .map_or(16.0, |span| span.style.font_size * span.style.line_height),
      )),
      _ => None,
    }
  }

  /// Where bytes `range` of the text `node` are drawn, in its box: from the
  /// start of the first line they cover to the end of the last, as one
  /// rectangle. `None` where the node is not text or the range is empty.
  pub(crate) fn text_range_rect(
    &self,
    node: &Node,
    result: &LayoutResult,
    range: std::ops::Range<usize>,
  ) -> Option<(f32, f32, f32, f32)> {
    // Of a text input (a document): where the caret before the range's first byte would stand, a line high.
    if let NodeKind::TextInput { state, .. } = node.node_kind() {
      let padding = self.resolved_padding_for_size(node, result.size);
      let content_height = (result.size.height - padding.top - padding.bottom).max(0.0);
      let (x, y, height) = state.controller_point(range.start);
      return Some((
        padding.left + x,
        padding.top + super::text_input_vertical_offset(state, content_height) + y,
        1.0,
        height.max(1.0),
      ));
    }
    let (state, value, line_height) = self.highlighted_text(node)?;
    let lines = state.range_lines(&value, range);
    let height = line_height.min(result.size.height).max(1.0);
    let left = lines.iter().map(|line| line.x).reduce(f32::min)?;
    let right = lines.iter().map(|line| line.x + line.width).reduce(f32::max)?;
    let top = lines.iter().map(|line| line.y).reduce(f32::min)?;
    let bottom = lines.iter().map(|line| line.y + height).reduce(f32::max)?;
    Some((left, top, right - left, bottom - top))
  }

  #[allow(clippy::too_many_arguments)]
  pub(super) fn push_text_highlights(
    &self,
    node: &Node,
    result: &LayoutResult,
    origin: (f32, f32),
    transform: Transform2D,
    clip: ClipRect,
    opacity: f32,
    quads: &mut Vec<Quad>,
  ) {
    let Some((state, value, line_height)) = self.highlighted_text(node) else {
      return;
    };
    let mut highlights = state.highlight_ranges(&value);
    if highlights.is_empty() {
      return;
    }
    // A paragraph set by the engine of a text input is highlighted where that layout drew its glyphs.
    for (highlight, lines) in &mut highlights {
      let end = highlight.range.end.min(value.len());
      if let Some(rows) = Self::typeset_rows(result, highlight.range.start.min(end)..end) {
        *lines = rows;
      }
    }
    let height = line_height.min(result.size.height).max(1.0);
    let generated = Self::generated_span_rects(node, result);
    let palette = self.palette.borrow();
    for (highlight, lines) in highlights {
      // A rich text's presentation spans (a link's isolate marks) are not
      // its text: a highlight leaves them out, as a selection does.
      let pieces = lines.into_iter().flat_map(|line| {
        super::inline_links::without_rects(line.x, line.y, line.width, height, &generated)
          .into_iter()
          .map(move |(x, width)| (x, line.y, width, height))
      });
      push_highlight(&highlight, pieces, origin, transform, clip, opacity, &palette, quads);
    }
  }

  /// The fills behind the ranges a text input marks ([`crate::components::TextInput::highlights`]): one per row a
  /// range covers, as high as the row's line, cut where the input shows its text. They go over the fills its
  /// marks and its paragraphs draw, and under its selection and its glyphs.
  #[allow(clippy::too_many_arguments)]
  pub(super) fn push_text_input_highlights(
    &self,
    node: &Node,
    state: &TextInputState,
    result: &LayoutResult,
    (abs_x, abs_y): (f32, f32),
    transform: Transform2D,
    clip: ClipRect,
    opacity: f32,
    quads: &mut Vec<Quad>,
  ) {
    let highlights = state.highlights();
    if highlights.is_empty() {
      return;
    }
    let padding = self.resolved_padding_for_size(node, result.size);
    let content_height = (result.size.height - padding.top - padding.bottom).max(0.0);
    let clip = intersect_clip(
      clip,
      self
        .text_input_viewport(node, state, result, (abs_x, abs_y), padding)
        .transformed(transform),
    );
    let origin = (
      abs_x + padding.left,
      abs_y + padding.top + text_input_vertical_offset(state, content_height),
    );
    let palette = self.palette.borrow();
    for highlight in highlights.iter() {
      let pieces = state
        .marked_rects(highlight.range.start, highlight.range.end)
        .into_iter()
        .map(|rect| (rect.x, rect.y, rect.width, state.row_height_at(rect.y).max(1.0)));
      push_highlight(highlight, pieces, origin, transform, clip, opacity, &palette, quads);
    }
  }
}

/// Pushes the fill of `highlight` over each of `pieces`, a rectangle of a line it covers (its left, its top, its
/// width and its line's height) from `origin`: padded, rounded and edged as the highlight says.
#[allow(clippy::too_many_arguments)]
fn push_highlight(
  highlight: &TextHighlight,
  pieces: impl Iterator<Item = (f32, f32, f32, f32)>,
  origin: (f32, f32),
  transform: Transform2D,
  clip: ClipRect,
  opacity: f32,
  palette: &crate::app::theme::ThemePalette,
  quads: &mut Vec<Quad>,
) {
  let Some(color) = highlight.color.resolve(palette) else {
    return;
  };
  let radius = highlight.drawn_radius();
  let (pad_x, pad_y) = highlight.drawn_padding();
  // The line around the fill, inside it, on every side.
  let border = highlight.border.clone().and_then(|(width, color)| {
    let color = color.resolve(palette)?;
    let side = ResolvedBorder {
      width: if width.is_finite() { width.max(0.0) } else { 0.0 },
      color,
      placement: BorderPlacement::Inside,
      dash: [0.0, 0.0],
    };
    (side.width > 0.0).then_some(ResolvedBorders {
      top: Some(side),
      right: Some(side),
      bottom: Some(side),
      left: Some(side),
    })
  });
  for (x, y, width, height) in pieces {
    // A padding less than none draws inside the line, never less than a pixel.
    let (fill_width, fill_height) = ((width + 2.0 * pad_x).max(1.0), (height + 2.0 * pad_y).max(1.0));
    let (x, y) = (x + (width - fill_width) / 2.0, y + (height - fill_height) / 2.0);
    let (width, height) = (fill_width, fill_height);
    let (x, y, transform, transform_origin) = transformed_quad_frame(origin.0 + x, origin.1 + y, transform);
    quads.push(Quad {
      x,
      y,
      width,
      height,
      opacity,
      transform,
      transform_origin,
      content: QuadContent::Rect { color, gradient: None },
      border_radius: (radius > 0.0).then(|| BorderRadius::all(radius).clamped_to_rect(width, height)),
      border,
      clip,
    });
  }
}
