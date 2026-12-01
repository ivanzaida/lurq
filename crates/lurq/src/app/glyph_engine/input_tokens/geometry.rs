use std::mem::size_of;

use cosmic_text::LayoutLine;

use super::{
  rows::{padding::Padding, row_extent},
  *,
};
use crate::layout::text_style::TextAlign;

impl DecoratedInputLayout {
  pub(super) fn append_empty_row(&mut self, start: usize, end: usize) {
    let height = (self.config.base.font_size * self.config.base.line_height).max(1.0);
    let x = self.alignment_offset(0.0);
    let row = self.rows.len();
    self.carets.push(InputCaret {
      byte: start,
      x,
      y: self.size.height,
      height,
      font_size: self.config.base.font_size,
      row,
    });
    if start != end {
      self.carets.push(InputCaret {
        byte: end,
        x,
        y: self.size.height,
        height,
        font_size: self.config.base.font_size,
        row,
      });
    }
    self.rows.push(InputRow {
      range: start..end,
      ending: None,
      y: self.size.height,
      height,
      band_top: 0.0,
      band_height: self.config.base.font_size,
      left: x,
      width: 0.0,
      rtl: false,
      indent: 0.0,
    });
    self.size.height += height;
    self.line_height = self.line_height.max(height);
  }

  /// A paragraph that takes no room and draws nothing, from the byte `start` to the byte `end`: a row of no
  /// height where the layout has come to, which the carets of its ends stand on. A line of a block past its fold.
  pub(super) fn append_hidden_row(&mut self, start: usize, end: usize) {
    let (row, y) = (self.rows.len(), self.size.height);
    let caret = |byte| InputCaret {
      byte,
      x: 0.0,
      y,
      height: 0.0,
      font_size: self.config.base.font_size,
      row,
    };
    let ends = [caret(start), caret(end)];
    self
      .carets
      .extend(ends.into_iter().take(if start == end { 1 } else { 2 }));
    self.rows.push(InputRow {
      range: start..end,
      ending: None,
      y,
      height: 0.0,
      band_top: 0.0,
      band_height: 0.0,
      left: 0.0,
      width: 0.0,
      rtl: false,
      indent: 0.0,
    });
  }

  pub(super) fn append_row(
    &mut self,
    row: LayoutLine,
    styles: &[usize],
    metrics: &[(f32, f32)],
    padding: &Padding,
    offset: usize,
    coverage: Range<usize>,
    rtl: bool,
  ) {
    let line = row
      .line_height_opt
      .unwrap_or(self.config.base.font_size * self.config.base.line_height);
    // The line of the row's text: what the row is as high as where it holds no box.
    let line = if self.config.exact_rows {
      line.max(1.0)
    } else {
      line.max(row.max_ascent + row.max_descent).max(1.0)
    };
    let text_top = (line - row.max_ascent - row.max_descent) * 0.5;
    // A box stands on the baseline, and the text keeps its line at the foot of the row: the row grows upward
    // by what its tallest box rises over that line.
    let tallest = row
      .glyphs
      .iter()
      .filter_map(|glyph| self.config.object_size(styles[glyph.metadata].checked_sub(1)?))
      .map(|(_, height)| height)
      .fold(0.0_f32, f32::max);
    // A row of a block alone is as high as the block: it stands on the row's foot, with no line of text under it.
    let block = !row.glyphs.is_empty()
      && row.glyphs.iter().all(|glyph| {
        styles[glyph.metadata]
          .checked_sub(1)
          .and_then(|token| self.config.styles.get(token))
          .is_some_and(|token| token.chip.block)
      });
    let (lift, height) = if block && tallest > 0.0 {
      (tallest - (text_top + row.max_ascent), tallest)
    } else {
      let lift = (tallest - (text_top + row.max_ascent)).max(0.0);
      (lift, line + lift)
    };
    let top = self.size.height;
    let band_top = lift + text_top;
    let baseline = top + band_top + row.max_ascent;
    let (left, right) = row_extent(&row.glyphs);
    let width = (right - left).max(0.0);
    let shift = 0.0;
    // Code that starts a row hangs the room before its text into the margin, as a document draws it: the row's
    // text starts where every other row's does, and the code's fill reaches out before it.
    let hang = if rtl {
      0.0
    } else {
      row_clusters(&row.glyphs, metrics)
        .first()
        .filter(|cluster| {
          styles[cluster.glyph.metadata]
            .checked_sub(1)
            .and_then(|token| self.config.styles.get(token))
            .is_some_and(|token| token.chip.hangs && !token.chip.atomic)
        })
        .and_then(|cluster| padding.edges.get(&cluster.range))
        .map_or(0.0, |(before, _)| *before)
    };
    // The caret beside a box is as high as the text's line, not as the box.
    let caret_box = if block && tallest > 0.0 {
      (top + (tallest - line).max(0.0), line.min(tallest))
    } else {
      (top + lift, line)
    };
    self.append_clusters(
      &row,
      styles,
      metrics,
      padding,
      offset,
      (top, caret_box),
      baseline,
      shift,
    );
    self.ensure_row_boundaries(offset, coverage.clone(), caret_box.0, caret_box.1, shift);
    for mut glyph in row.glyphs {
      let style = styles[glyph.metadata];
      // A box draws nothing of the character it stands for.
      if style > 0 && self.config.styles[style - 1].chip.object.is_some() {
        continue;
      }
      let text = if style == 0 {
        &self.config.base
      } else {
        &self.config.styles[style - 1].text
      };
      let source = &self.config.source[offset + glyph.start..offset + glyph.end];
      // Whitespace/control glyphs retain source geometry but paint no ink.
      if source.chars().all(|ch| {
        ch.is_whitespace()
          || ch.is_control()
          || matches!(ch, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2066}'..='\u{2069}')
      }) {
        continue;
      }
      glyph.x += shift;
      glyph.start += offset;
      glyph.end += offset;
      self.glyphs.push(InputGlyph {
        glyph,
        baseline,
        row: self.rows.len(),
        color: text.color,
        shadow: text.shadow,
      });
    }
    self.rows.push(InputRow {
      range: offset + coverage.start..offset + coverage.end,
      ending: None,
      y: top,
      height,
      band_top,
      band_height: row.max_ascent + row.max_descent,
      left: left + hang,
      width: width - hang,
      rtl,
      indent: 0.0,
    });
    self.size.width = self.size.width.max(width);
    self.size.height += height;
    self.line_height = self.line_height.max(height);
  }

  fn append_clusters(
    &mut self,
    row: &LayoutLine,
    styles: &[usize],
    metrics: &[(f32, f32)],
    padding: &Padding,
    offset: usize,
    (top, (caret_top, caret_height)): (f32, (f32, f32)),
    baseline: f32,
    shift: f32,
  ) {
    let visual = row_clusters(&row.glyphs, metrics);
    let mut fragment: Option<(usize, f32, f32, f32, f32)> = None;
    for RowCluster {
      range,
      glyph,
      left,
      right,
      band,
    } in visual
    {
      let token = styles[glyph.metadata].checked_sub(1);
      let (left_pad, right_pad) = padding.edges.get(&range).copied().unwrap_or((0.0, 0.0));
      // The caret at an end of a token stands where its text ends, inside its padding: what is typed there is
      // the token's. An atomic token takes no caret in: the caret at its end is past its fill, clear of the room
      // it keeps there for its icon.
      let (left_pad, right_pad) = if token.is_some_and(|token| self.config.styles[token].chip.atomic) {
        (0.0, 0.0)
      } else {
        (left_pad, right_pad)
      };
      let body_left = left + left_pad + shift;
      let body_right = right - right_pad + shift;
      let (start, end) = if glyph.level.is_rtl() {
        (body_right, body_left)
      } else {
        (body_left, body_right)
      };
      for (byte, x) in [(range.0 + offset, start), (range.1 + offset, end)] {
        self.carets.push(InputCaret {
          byte,
          x,
          y: caret_top,
          height: caret_height,
          font_size: glyph.font_size,
          row: self.rows.len(),
        });
      }
      if let Some((_, height)) = token.and_then(|token| self.config.object_size(token)) {
        self.objects.push(InputObjectBox {
          byte: range.0 + offset,
          x: left + shift,
          y: baseline - height,
          width: (right - left).max(0.0),
          height,
          row: self.rows.len(),
        });
      }
      self.intervals.push(ClusterInterval {
        range: range.0 + offset..range.1 + offset,
        x: left + shift,
        right: right + shift,
        y: top,
      });
      if fragment.as_ref().map(|part| part.0) != token
        && let Some(part) = fragment.take()
      {
        self.push_fragment(part, baseline);
      }
      if let Some(token) = token {
        let (ascent, descent) = band;
        fragment = Some(
          fragment.map_or((token, left + shift, right + shift, ascent, descent), |old| {
            (
              token,
              old.1.min(left + shift),
              old.2.max(right + shift),
              old.3.max(ascent),
              old.4.max(descent),
            )
          }),
        );
      }
    }
    if let Some(part) = fragment {
      self.push_fragment(part, baseline);
    }
  }

  pub(super) fn append_ending(&mut self, ending: Range<usize>) {
    let row = self.rows.len() - 1;
    let edge = self
      .carets
      .iter()
      .find(|caret| caret.row == row && caret.byte == ending.start)
      .copied()
      .expect("every completed row has its raw content-end caret");
    // Ending interiors have no independent ink. They retain their raw byte
    // endpoint at the last shaped row's logical edge, even after soft wraps.
    for byte in ending.start + 1..ending.end {
      self.carets.push(InputCaret { byte, ..edge });
    }
    // The row's own top, which is not the caret's where a box made the row higher than its line.
    self.intervals.push(ClusterInterval {
      range: ending.clone(),
      x: edge.x,
      right: edge.x,
      y: self.rows[row].y,
    });
    self.rows[row].ending = Some(ending);
  }

  fn push_fragment(&mut self, (token, left, right, ascent, descent): (usize, f32, f32, f32, f32), baseline: f32) {
    let width = (right - left).max(0.0);
    let style = &self.config.styles[token];
    let (font_size, line_height, color, lines) = (
      style.text.font_size,
      style.text.line_height,
      style.text.color,
      style.lines,
    );
    if let Some((fill, radius)) = style.fill {
      let line = (font_size * line_height).max(ascent + descent);
      let (height, border) = (style.chip.height.unwrap_or(line), style.chip.border);
      // A fill of its own height is centred where the line's would be.
      let y = baseline - ascent - (line - ascent - descent) * 0.5 + (line - height) * 0.5;
      self.push_rect(left, y, width, height, fill, radius);
      if let Some(part) = self.fragments.last_mut() {
        part.token = Some((token, border));
      }
    }
    // The font's own line metrics are not at hand here; these are the usual
    // positions in ems, kept at least a pixel thick.
    let thickness = (font_size / 14.0).max(1.0);
    if lines.underline {
      self.push_rect(left, baseline + font_size * 0.08, width, thickness, color, 0.0);
    }
    if lines.strikethrough {
      self.push_rect(
        left,
        baseline - font_size * 0.28 - thickness * 0.5,
        width,
        thickness,
        color,
        0.0,
      );
    }
  }

  fn push_rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color, radius: f32) {
    self.fragments.push(InputFragment {
      x,
      y,
      width,
      height,
      color,
      radius,
      token: None,
      edge: None,
      check: false,
      row: self.rows.len(),
    });
  }

  fn ensure_row_boundaries(&mut self, offset: usize, coverage: Range<usize>, y: f32, height: f32, shift: f32) {
    for byte in [offset + coverage.start, offset + coverage.end] {
      if self
        .carets
        .iter()
        .rev()
        .take_while(|caret| caret.row == self.rows.len())
        .any(|caret| caret.byte == byte)
      {
        continue;
      }
      let nearest = self
        .carets
        .iter()
        .rev()
        .take_while(|caret| caret.row == self.rows.len())
        .min_by_key(|caret| caret.byte.abs_diff(byte))
        .copied();
      self.carets.push(nearest.map_or(
        InputCaret {
          byte,
          x: shift,
          y,
          height,
          font_size: self.config.base.font_size,
          row: self.rows.len(),
        },
        |caret| InputCaret { byte, ..caret },
      ));
    }
  }

  fn alignment_offset(&self, used: f32) -> f32 {
    if !self.config.width.is_finite() || self.config.width >= f32::MAX {
      return 0.0;
    }
    let available = (self.config.width - used).max(0.0);
    match self.config.base.text_align {
      TextAlign::Left | TextAlign::Justified => 0.0,
      TextAlign::Center => available * 0.5,
      TextAlign::Right | TextAlign::End => available,
    }
  }

  pub(super) fn finish_carets(&mut self) {
    if self.carets.is_empty() {
      self.append_empty_row(0, self.config.source.len());
    }
  }

  pub(crate) fn positions(&self) -> CaretPositions {
    self
      .carets
      .iter()
      .map(|caret| CaretPosition {
        index: caret.byte,
        x: caret.x,
        y: caret.y,
      })
      .collect::<Vec<_>>()
      .into()
  }

  pub(crate) fn same_geometry(&self, other: &Self) -> bool {
    self.revision == other.revision && self.config == other.config
  }
  pub(crate) fn default_caret(&self, byte: usize) -> usize {
    let row = self
      .rows
      .iter()
      .position(|row| row.ending.as_ref().is_some_and(|ending| ending.contains(&byte)))
      .or_else(|| {
        self
          .rows
          .iter()
          .position(|row| byte >= row.range.start && byte <= row.range.end)
      })
      .unwrap_or(self.rows.len() - 1);
    self
      .carets
      .iter()
      .enumerate()
      .filter(|(_, caret)| caret.row == row)
      .min_by_key(|(_, caret)| caret.byte.abs_diff(byte))
      .map_or(0, |(index, _)| index)
  }
  pub(crate) fn hit(&self, x: f32, y: f32) -> usize {
    let bottom = self.rows.last().map_or(0.0, |row| row.y + row.height);
    let row = self
      .rows
      .partition_point(|row| row.y <= y.min(bottom))
      .saturating_sub(1);
    self
      .carets
      .iter()
      .enumerate()
      .filter(|(_, caret)| caret.row == row)
      .min_by(|a, b| (a.1.x - x).abs().total_cmp(&(b.1.x - x).abs()))
      .map_or(0, |(index, _)| index)
  }
  /// The source range of the character cluster drawn under a point, if any.
  #[cfg(feature = "markdown")]
  pub(crate) fn cluster_at(&self, x: f32, y: f32) -> Option<Range<usize>> {
    let row = self.rows.iter().find(|row| row.y <= y && y < row.y + row.height)?;
    self
      .intervals
      .iter()
      .find(|part| part.y == row.y && part.x <= x && x < part.right && !part.range.is_empty())
      .map(|part| part.range.clone())
  }

  pub(crate) fn vertical(&self, caret: usize, down: bool) -> usize {
    let position = self.carets[caret];
    let row = if down {
      (position.row + 1).min(self.rows.len() - 1)
    } else {
      position.row.saturating_sub(1)
    };
    self.hit(position.x, self.rows[row].y)
  }
  pub(crate) fn selection(&self, range: Range<usize>, scroll: (f32, f32)) -> Vec<TextSelectionRange> {
    // A box has no band of text to highlight: what is selected of it is shown over it, by what draws it.
    let mut selected: Vec<_> = self
      .intervals
      .iter()
      .filter(|part| part.range.start < range.end && part.range.end > range.start)
      .filter(|part| !self.objects.iter().any(|object| object.byte == part.range.start))
      .collect();
    selected.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut result: Vec<TextSelectionRange> = Vec::new();
    for part in selected {
      let x = part.x - scroll.0;
      let y = part.y - scroll.1;
      if let Some(previous) = result
        .last_mut()
        .filter(|previous| previous.y == y && x <= previous.x + previous.width + 0.01)
      {
        previous.width = previous.width.max(part.right - scroll.0 - previous.x);
      } else {
        result.push(TextSelectionRange {
          x,
          y,
          width: (part.right - part.x).max(1.0),
        });
      }
    }
    result
  }
  /// Where the band of the text is in the row `y` is in, from `y` down, and how high it is. `y` is the top of
  /// a row, or of the line a caret stands in: in a row that a box made higher than its line the two differ, and
  /// the band is given from the one that was asked.
  pub(crate) fn selection_band(&self, y: f32) -> (f32, f32) {
    let index = self.rows.partition_point(|row| row.y <= y + 0.01).saturating_sub(1);
    let row = &self.rows[index];
    let inside = y - row.y;
    let top = if inside > 0.01 && inside < row.height {
      row.band_top - inside
    } else {
      row.band_top
    };
    (top, row.band_height)
  }
  /// The color the glyph of the byte `byte` of the text is drawn in, where a glyph is drawn for it: what a test
  /// reads a mark's or a link's color by.
  #[doc(hidden)]
  pub fn ink_at(&self, byte: usize) -> Option<Color> {
    self
      .glyphs
      .iter()
      .find(|glyph| {
        glyph.glyph.start <= byte
          && byte < glyph.glyph.end
          && self
            .rows
            .get(glyph.row)
            .is_some_and(|row| row.range.start <= byte && byte < row.range.end)
      })
      .map(|glyph| glyph.color)
  }

  /// How high the row is whose top is `y`.
  pub(crate) fn row_height(&self, y: f32) -> f32 {
    let index = self.rows.partition_point(|row| row.y <= y + 0.01).saturating_sub(1);
    self.rows.get(index).map_or(self.line_height, |row| row.height)
  }

  pub(crate) fn allocated_bytes(&self) -> usize {
    size_of::<Self>()
      + self.config.source.len()
      // The source allocation and the retained layout each have an Arc header.
      + 4 * size_of::<usize>()
      + style_heap(&self.config.base)
      + self
        .config
        .styles
        .iter()
        .map(|style| style_heap(&style.text))
        .sum::<usize>()
      + self.glyphs.capacity() * size_of::<InputGlyph>()
      + self.fragments.capacity() * size_of::<InputFragment>()
      + self.carets.capacity() * size_of::<InputCaret>()
      + self.objects.capacity() * size_of::<InputObjectBox>()
      + self.slots.capacity() * size_of::<InputSlot>()
      + self.intervals.capacity() * size_of::<ClusterInterval>()
      + self.rows.capacity() * size_of::<InputRow>()
      + self.config.styles.capacity() * size_of::<TokenStyle>()
  }
  pub(crate) fn estimated_shared_memory_bytes(layout: &Arc<Self>) -> usize {
    layout.allocated_bytes() / Arc::strong_count(layout)
  }
}

fn style_heap(style: &crate::layout::text_style::TextStyle) -> usize {
  // Charge each retained shared allocation in full: sharing may save memory,
  // but cannot permit the cache to exceed its allocation budget.
  style.font_family.len()
    + 2 * size_of::<usize>()
    + style.font_features.iter().count() * size_of::<crate::layout::text_style::FontFeature>()
    + if style.font_features.is_empty() {
      0
    } else {
      2 * size_of::<usize>()
    }
}

/// A cluster of a laid-out row: its source range, its first glyph, its
/// left and right, and the tallest ascent and descent of its glyphs.
struct RowCluster<'a> {
  range: (usize, usize),
  glyph: &'a LayoutGlyph,
  left: f32,
  right: f32,
  band: (f32, f32),
}

/// A row's clusters from left to right (ties in source order).
fn row_clusters<'a>(glyphs: &'a [LayoutGlyph], metrics: &[(f32, f32)]) -> Vec<RowCluster<'a>> {
  let mut order: Vec<usize> = (0..glyphs.len()).collect();
  order.sort_unstable_by_key(|&index| (glyphs[index].start, glyphs[index].end, index));
  let mut clusters: Vec<RowCluster<'a>> = Vec::with_capacity(glyphs.len());
  for index in order {
    let glyph = &glyphs[index];
    let range = (glyph.start, glyph.end);
    let left = glyph.x.min(glyph.x + glyph.w);
    let right = glyph.x.max(glyph.x + glyph.w);
    let (ascent, descent) = metrics[glyph.metadata];
    match clusters.last_mut() {
      Some(cluster) if cluster.range == range => {
        cluster.left = cluster.left.min(left);
        cluster.right = cluster.right.max(right);
        cluster.band = (cluster.band.0.max(ascent), cluster.band.1.max(descent));
      }
      _ => clusters.push(RowCluster {
        range,
        glyph,
        left,
        right,
        band: (ascent.max(0.0), descent.max(0.0)),
      }),
    }
  }
  clusters.sort_by(|a, b| a.left.total_cmp(&b.left).then(a.range.cmp(&b.range)));
  clusters
}
