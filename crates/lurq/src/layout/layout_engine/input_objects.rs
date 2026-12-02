//! The objects of a styled text input: child nodes placed on the boxes its text keeps for them.
//!
//! An object is one character of the input's text and a child node of the input, the element the app gave for
//! it ([`crate::components::TextInput::objects`]). Before the text is laid out each child is measured in the room
//! the text has, and its size is the box its character takes in its row. Once the input's own box is known the
//! children are laid out at their boxes and placed on them, inside the input's padding and past what it has
//! scrolled: the input lays out again when it scrolls, so they move with its text, and they are cut by its box as
//! anything in it is. As a paragraph places its links ([`super::inline_links`]), so an input places its objects.

use std::{ops::Range, sync::Arc};

use super::{DEFAULT_TEXT_SELECTION_COLOR, LayoutEngine, intersect_clip, text_input_vertical_offset};
use crate::{
  app::{glyph_engine::GlyphEngine, theme::PaletteColor},
  layout::{
    Constraints, Offset, Size,
    layout_result::{ChildLayout, LayoutResult, SubtreeHolds},
    quad::{ClipRect, Quad, QuadContent},
  },
  node::{
    border::{BorderPlacement, BorderRadius, ResolvedBorder, ResolvedBorders},
    node::Node,
    node_kind::{NodeKind, TextInputState},
    transform::Transform2D,
  },
};

/// How round the veil over a selected object is, and how much of what is under it it hides.
const OBJECT_VEIL_RADIUS: f32 = 2.0;
const OBJECT_VEIL_OPACITY: f32 = 0.4;
/// The handle on the corner of an object that is resized: a disc this wide with an edge this wide.
const OBJECT_HANDLE_SIZE: f32 = 12.0;
const OBJECT_HANDLE_EDGE: f32 = 2.0;

impl LayoutEngine {
  /// The size of each object the input shows, in the order of its text: what its child node takes in `room`,
  /// the width the text is laid out in. `None` for an object no child was built for yet. Empty for an input
  /// without objects.
  ///
  /// A child is first asked how large it is by itself. One no wider than the room is that large, unless it takes
  /// no width by itself and has a height (it fills what it is in, as a document of Markdown does): that one, and
  /// one that is wider, is asked again in the room: where it makes itself fit (a picture keeps its shape), it is as
  /// large as it then says, and where it does not, it is as wide as the room and as high as keeps the shape it had.
  pub(super) fn measure_input_objects(
    &self,
    glyph_engine: &mut GlyphEngine,
    node: &Node,
    state: &TextInputState,
    room: f32,
  ) -> Vec<Option<Size>> {
    let children = node.children();
    let room = room.max(0.0);
    let finite = |size: Size| size.width.is_finite() && size.height.is_finite();
    #[cfg(feature = "markdown")]
    let kinds: Vec<_> = state
      .shown_objects()
      .map(|objects| objects.iter().map(|object| object.kind).collect())
      .unwrap_or_default();
    state
      .object_children()
      .into_iter()
      .enumerate()
      .map(|(index, child)| {
        let child = children.get(child?)?;
        // A block of code of a document is as wide as the room, and as high as it is in it. In a document as
        // wide as its text it is as wide as its own lines, at most the room: it scrolls what is wider.
        #[cfg(feature = "markdown")]
        if matches!(
          kinds.get(index),
          Some(crate::components::InlineObjectKind::Code | crate::components::InlineObjectKind::View)
        ) {
          let fitted = self
            .layout_node(glyph_engine, child, Constraints::loose(Size::new(room, f32::INFINITY)))
            .size;
          let height = if fitted.height.is_finite() { fitted.height } else { 0.0 };
          if !state.document_fits() {
            return Some(Size::new(room, height));
          }
          let own = self.layout_node(glyph_engine, child, Constraints::unbounded()).size;
          let width = if own.width.is_finite() {
            own.width.min(room)
          } else {
            room
          };
          return Some(Size::new(width, height));
        }
        #[cfg(not(feature = "markdown"))]
        let _ = index;
        let own = self.layout_node(glyph_engine, child, Constraints::unbounded()).size;
        // One that takes no width by itself fills what it is in, as a document does: it is laid out in the room.
        if finite(own) && own.width <= room && (own.width > 0.0 || own.height <= 0.0) {
          return Some(own);
        }
        let fitted = self
          .layout_node(glyph_engine, child, Constraints::loose(Size::new(room, f32::INFINITY)))
          .size;
        if !finite(fitted) {
          return Some(Size::default());
        }
        let kept_its_height = finite(own) && own.width > 0.0 && (fitted.height - own.height).abs() < 0.01;
        Some(if kept_its_height {
          Size::new(fitted.width.min(room), own.height * (room / own.width))
        } else {
          fitted
        })
      })
      .collect()
  }

  /// Places the input's child nodes on the boxes of their objects, once `result` holds the input's box. A child
  /// whose object is gone from the text, or is not laid out, takes no room and is not painted.
  pub(super) fn lay_out_input_objects(&self, glyph_engine: &mut GlyphEngine, node: &Node, result: &mut LayoutResult) {
    let NodeKind::TextInput { state, .. } = node.node_kind() else {
      return;
    };
    let children = node.children();
    if children.is_empty() {
      return;
    }
    let mut placed: Vec<Option<ChildLayout>> = children.iter().map(|_| None).collect();
    let padding = self.resolved_padding_for_size(node, result.size);
    let content_height = (result.size.height - padding.top - padding.bottom).max(0.0);
    let origin = (
      padding.left - state.scroll_x(),
      padding.top + text_input_vertical_offset(state, content_height) - state.scroll_y(),
    );
    #[cfg(feature = "markdown")]
    if let Some(layout) = state.painted_layout() {
      self.place_input_links(node, state, &layout, result.size, origin, &mut placed);
      // The elements over and under the runs drawn as blocks, each in the room its run keeps for it.
      for slot in &layout.slots {
        if placed.get(slot.child).is_some_and(Option::is_none) {
          let size = Size::new(slot.width.max(0.0), slot.height.max(0.0));
          placed[slot.child] = Some(ChildLayout {
            offset: Offset {
              x: origin.0 + slot.x,
              y: origin.1 + slot.y,
            },
            result: self.layout_node(glyph_engine, &children[slot.child], Constraints::tight(size)),
          });
        }
      }
    }
    if let (Some(layout), Some(objects)) = (state.painted_layout(), state.shown_objects()) {
      for (object, child) in objects.iter().zip(state.object_children()) {
        let Some(index) = child.filter(|index| *index < children.len()) else {
          continue;
        };
        let Some(room) = layout.objects.iter().find(|room| room.byte == object.at) else {
          continue;
        };
        let size = Size::new(room.width, room.height);
        placed[index] = Some(ChildLayout {
          offset: Offset {
            x: origin.0 + room.x,
            y: origin.1 + room.y,
          },
          result: self.layout_node(glyph_engine, &children[index], Constraints::tight(size)),
        });
      }
    }
    result.children = children
      .iter()
      .zip(placed)
      .map(|(child, placed)| {
        placed.unwrap_or_else(|| {
          // Nothing lays it out: the marks that asked for its layout are the input's to consume.
          child.layout_cache.mark_placed_by_parent();
          ChildLayout {
            offset: Offset::default(),
            result: Arc::new(LayoutResult {
              size: Size::default(),
              children: Vec::new(),
              text_layout: None,
              dropped: true,
              holds: SubtreeHolds::UNKNOWN,
              generation: 0,
              sticky_shifts: None,
              reach: crate::layout::layout_result::Reach::UNKNOWN,
            }),
          }
        })
      })
      .collect();
  }

  /// Places the nodes of the input's links ([`crate::components::TextInput::links`]) on the rows of their words:
  /// a rectangle for each row a link is on, as high as the row, in the input's box, cut where the input shows its
  /// text. The links are those of the text as it is now, each on the node it was built with; a link no node was
  /// built for, and a node whose link is gone or out of sight, is left out.
  #[cfg(feature = "markdown")]
  fn place_input_links(
    &self,
    node: &Node,
    state: &TextInputState,
    layout: &crate::app::glyph_engine::input_tokens::DecoratedInputLayout,
    size: Size,
    origin: (f32, f32),
    placed: &mut [Option<ChildLayout>],
  ) {
    use super::inline_links::{InlineRect, placed_link};
    let looks = state.link_looks();
    if !looks.iter().any(|look| look.child.is_some()) {
      return;
    }
    let children = node.children();
    let links = state.current_links();
    let matched = crate::components::styled_text::looks_of(&links, &looks);
    // The links that have a node, each with the bytes of its words and of what the pointer takes as the link's:
    // in a document, the words, what it shows after them and the marks between.
    let found: Vec<(usize, Range<usize>, Range<usize>)> = links
      .iter()
      .zip(matched)
      .filter_map(|((range, ..), look)| {
        let index = look?.child?;
        let NodeKind::InlineLink { link } = children.get(index)?.node_kind() else {
          return None;
        };
        let reach = if link.target != link.label && state.is_document() {
          link.target.clone()
        } else {
          range.clone()
        };
        placed
          .get(index)
          .is_some_and(Option::is_none)
          .then(|| (index, range.clone(), reach))
      })
      .collect();
    // The rows of every link are read from the layout at once: a document may hold thousands.
    let rows_of = |ranges: Vec<Range<usize>>| -> Vec<Vec<InlineRect>> {
      let mut rows: Vec<Vec<InlineRect>> = vec![Vec::new(); ranges.len()];
      for row in layout.span_rows(&ranges) {
        // Cut by the input's box: what is scrolled out of it is not under the pointer.
        let (left, top) = ((origin.0 + row.x).max(0.0), (origin.1 + row.top).max(0.0));
        let right = (origin.0 + row.x + row.width).min(size.width);
        let bottom = (origin.1 + row.top + row.height).min(size.height);
        if right > left && bottom > top {
          rows[row.span].push(InlineRect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
          });
        }
      }
      rows
    };
    let labels = rows_of(found.iter().map(|(_, label, _)| label.clone()).collect());
    let reaches = rows_of(found.iter().map(|(.., reach)| reach.clone()).collect());
    for (((index, label, reach), rows), reached) in found.into_iter().zip(labels).zip(reaches) {
      if rows.is_empty() {
        continue;
      }
      let rows: Box<[InlineRect]> = rows.into();
      let reached: Box<[InlineRect]> = if reach == label { rows.clone() } else { reached.into() };
      // The input places it: nothing lays it out by itself.
      children[index].layout_cache.mark_placed_by_parent();
      placed[index] = Some(placed_link(rows, reached));
    }
  }

  /// The veil over each object the selection covers, in the selection's color: drawn over the input's children,
  /// which a highlight behind the text would lie under. It is the object's whole sign of the selection (the
  /// highlight of the text leaves its box out), shown as the highlight is, while the input has the focus, and cut
  /// where the text is.
  pub(super) fn push_input_object_veils(
    &self,
    node: &Node,
    result: &LayoutResult,
    origin: (f32, f32),
    transform: Transform2D,
    clip: ClipRect,
    quads: &mut Vec<Quad>,
  ) {
    let NodeKind::TextInput { state, .. } = node.node_kind() else {
      return;
    };
    if !state.is_focused() || state.is_composing() {
      return;
    }
    let (Some((start, end)), Some(layout)) = (state.selection_bounds(), state.painted_layout()) else {
      return;
    };
    let character = crate::components::OBJECT_CHARACTER.len_utf8();
    let mut selected = layout
      .objects
      .iter()
      .filter(|room| start <= room.byte && room.byte + character <= end)
      .peekable();
    if selected.peek().is_none() {
      return;
    }
    let color = {
      let palette = self.palette.borrow();
      node
        .selection_color_value()
        .and_then(|color| color.resolve(&palette))
        .or_else(|| palette.try_get(&PaletteColor::Selection))
        .unwrap_or(DEFAULT_TEXT_SELECTION_COLOR)
        .with_opacity(OBJECT_VEIL_OPACITY)
    };
    let padding = self.resolved_padding_for_size(node, result.size);
    let clip = intersect_clip(
      clip,
      self
        .text_input_viewport(node, state, result, origin, padding)
        .transformed(transform),
    );
    let content_height = (result.size.height - padding.top - padding.bottom).max(0.0);
    let text = (
      origin.0 + padding.left - state.scroll_x(),
      origin.1 + padding.top + text_input_vertical_offset(state, content_height) - state.scroll_y(),
    );
    for room in selected {
      let (width, height) = (room.width, room.height);
      let (x, y, transform, transform_origin) =
        super::transformed_quad_frame(text.0 + room.x, text.1 + room.y, transform);
      quads.push(Quad {
        x,
        y,
        width,
        height,
        opacity: 1.0,
        transform,
        transform_origin,
        content: QuadContent::Rect { color, gradient: None },
        border_radius: Some(BorderRadius::all(OBJECT_VEIL_RADIUS).clamped_to_rect(width, height)),
        border: None,
        clip,
      });
    }
    // An object selected alone, in an input whose objects are resized, has its handle on its lower corner at
    // the end: a disc of the primary color with an edge of the background's.
    let Some((room, _)) = state.resized_object() else {
      return;
    };
    let (fill, edge) = {
      let palette = self.palette.borrow();
      (
        palette.try_get(&PaletteColor::Primary),
        palette.try_get(&PaletteColor::Background),
      )
    };
    let (Some(fill), Some(edge)) = (fill, edge) else {
      return;
    };
    let half = OBJECT_HANDLE_SIZE * 0.5;
    let (x, y, transform, transform_origin) = super::transformed_quad_frame(
      text.0 + room.x + room.width - half,
      text.1 + room.y + room.height - half,
      transform,
    );
    let side = Some(ResolvedBorder {
      width: OBJECT_HANDLE_EDGE,
      color: edge,
      placement: BorderPlacement::Inside,
      dash: [0.0, 0.0],
    });
    quads.push(Quad {
      x,
      y,
      width: OBJECT_HANDLE_SIZE,
      height: OBJECT_HANDLE_SIZE,
      opacity: 1.0,
      transform,
      transform_origin,
      content: QuadContent::Rect {
        color: fill,
        gradient: None,
      },
      border_radius: Some(BorderRadius::all(half)),
      border: Some(ResolvedBorders {
        top: side,
        right: side,
        bottom: side,
        left: side,
      }),
      clip,
    });
  }
}
