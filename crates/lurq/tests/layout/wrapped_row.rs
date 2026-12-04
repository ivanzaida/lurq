use lurq::{
  app::Tree,
  components::{Button, Column, Rect, Row, Text},
  layout::{Constraints, Size, layout_kind::Justify, quad::QuadContent},
  node::dimension::Dimension,
};

use super::PassLayoutExt;

const CONTENT: &str = "This action is unavailable because the selected field belongs to a linked style. Edit the source style to preserve the complete original binding and its provenance.";

#[test]
fn wrapped_row_preserves_compact_buttons_and_line_spacing() {
  for scale in [1.0, 1.5, 2.0] {
    let button = || Button::new("Edit").padding_horizontal(9.0).padding_vertical(5.0);
    let mut plain = Tree::new();
    plain.set_scale_factor(scale);
    plain.set_root(Row::new().child(button()));
    let intrinsic = plain.pass_layout(Constraints::loose(Size::new(400.0, 720.0))).unwrap();
    let button_size = intrinsic.children[0].result.size;
    assert!(
      button_size.width > 18.0,
      "the ordinary button must contain measurable text"
    );

    let spacing = 7.0;
    let width = button_size.width * 2.0 + spacing + 1.0;
    let mut wrapped = Tree::new();
    wrapped.set_scale_factor(scale);
    wrapped.set_root(
      Row::new()
        .wrap()
        .spacing(spacing)
        .child(button())
        .child(button())
        .child(button()),
    );
    let result = wrapped
      .pass_layout(Constraints::tight(Size::new(width, 720.0)))
      .unwrap();

    for child in &result.children {
      assert_eq!(
        child.result.size, button_size,
        "wrapping must preserve intrinsic button size at DPI {scale}"
      );
    }
    assert_eq!(result.children[0].offset.x, 0.0);
    assert_eq!(result.children[1].offset.x, button_size.width + spacing);
    assert_eq!(result.children[0].offset.y, result.children[1].offset.y);
    assert_eq!(result.children[2].offset.x, 0.0);
    assert_eq!(result.children[2].offset.y, button_size.height + spacing);
  }
}

#[test]
fn wrapped_row_resolves_full_width_multiline_child_inside_padding() {
  for scale in [1.0, 1.5, 2.0] {
    let mut tree = Tree::new();
    tree.set_scale_factor(scale);
    tree.set_root(
      Row::new()
        .wrap()
        .spacing(4.0)
        .width(Dimension::Pct(100.0))
        .padding_horizontal(16.0)
        .child(
          Column::new()
            .width(Dimension::Pct(100.0))
            .spacing(4.0)
            .child(Button::new("Remove"))
            .child(Text::new(CONTENT).width(Dimension::Pct(100.0))),
        )
        .child(Button::new("Add")),
    );
    let result = tree.pass_layout(Constraints::loose(Size::new(264.0, 720.0))).unwrap();
    let notice = &result.children[0];
    let text = &notice.result.children[1].result;
    let button = &notice.result.children[0].result;

    assert_eq!(result.size.width, 264.0);
    assert_eq!(notice.offset.x, 16.0);
    assert_eq!(
      notice.result.size.width, 232.0,
      "percentage width must use the padded content constraint"
    );
    assert_eq!(text.size.width, 232.0);
    assert!(
      text.size.height > button.size.height,
      "the complete notice must wrap into multiple lines"
    );
    assert!(button.size.width < 232.0, "the ordinary action must remain compact");
    assert_eq!(result.children[1].offset.x, 16.0);
    assert_eq!(
      result.children[1].offset.y,
      notice.offset.y + notice.result.size.height + 4.0
    );

    let quads = tree.resolve_quads(&result);
    let quad = quads
      .iter()
      .find(|quad| matches!(&quad.content, QuadContent::Text { text, .. } if text == CONTENT))
      .expect("the entire original notice must reach rendering");
    assert!(matches!(&quad.content, QuadContent::Text { wrap: true, .. }));
    assert_eq!(quad.width, 232.0);
    assert!(quad.x + quad.width <= 248.0);
  }
}

#[test]
fn wrapped_row_resolves_percentage_max_width_without_forcing_compact_siblings() {
  let mut tree = Tree::new();
  tree.set_root(
    Row::new()
      .wrap()
      .spacing(4.0)
      .child(Text::new(CONTENT).max_width(Dimension::Pct(50.0)))
      .child(Button::new("Add")),
  );
  let result = tree.pass_layout(Constraints::loose(Size::new(232.0, 720.0))).unwrap();
  let text = &result.children[0].result;
  let button = &result.children[1].result;
  assert!(
    text.size.width > 0.0 && text.size.width <= 116.0,
    "percentage max-width must bound the measured text"
  );
  assert!(text.size.height > button.size.height);
  assert!(button.size.width < 116.0);
  assert_eq!(
    result.children[1].offset.y, 0.0,
    "the compact action should share the line when it fits"
  );
}

/// Where each child of `row` starts and ends along the row, laid out in `room` at the most.
fn spans_in(row: Row, room: f32) -> (f32, Vec<(f32, f32)>) {
  let mut tree = Tree::new();
  tree.set_root(row);
  let result = tree.pass_layout(Constraints::loose(Size::new(room, 720.0))).unwrap();
  let spans = result
    .children
    .iter()
    .map(|child| (child.offset.x, child.offset.x + child.result.size.width))
    .collect();
  (result.size.width, spans)
}

fn three_of_120() -> Row {
  Row::new()
    .wrap()
    .spacing(0.0)
    .child(Rect::new(120.0, 20.0))
    .child(Rect::new(120.0, 20.0))
    .child(Rect::new(120.0, 20.0))
}

#[test]
fn a_wrapping_row_aligns_each_line_to_its_end() {
  // A row 300 wide: two on its first line, and the third at the end of the second.
  let (width, spans) = spans_in(three_of_120().width(300.0).justify(Justify::End), 400.0);
  assert_eq!(width, 300.0);
  assert_eq!(spans, [(60.0, 180.0), (180.0, 300.0), (180.0, 300.0)]);

  let (_, spans) = spans_in(three_of_120().width(300.0).justify(Justify::Center), 400.0);
  assert_eq!(spans, [(30.0, 150.0), (150.0, 270.0), (90.0, 210.0)]);
}

#[test]
fn a_wrapping_row_as_wide_as_its_longest_line_keeps_every_line_inside_it() {
  // The row is given 300 and is as wide as its first line: the second line ends where the row does, not at 300.
  for (justify, last) in [
    (Justify::Start, (0.0, 120.0)),
    (Justify::End, (120.0, 240.0)),
    (Justify::Center, (60.0, 180.0)),
    (Justify::SpaceAround, (60.0, 180.0)),
  ] {
    let (width, spans) = spans_in(three_of_120().justify(justify), 300.0);
    assert_eq!(width, 240.0, "{justify:?}");
    assert_eq!(spans[..2], [(0.0, 120.0), (120.0, 240.0)], "{justify:?}");
    assert_eq!(spans[2], last, "{justify:?}");
  }
}

#[test]
fn a_wrapping_row_with_no_bound_places_its_children_at_finite_offsets() {
  let (width, spans) = spans_in(three_of_120().justify(Justify::End), f32::INFINITY);
  assert_eq!(width, 360.0);
  assert_eq!(spans, [(0.0, 120.0), (120.0, 240.0), (240.0, 360.0)]);
}

/// A child 50 wide by what it holds, set to grow.
fn growing() -> Column {
  Column::new().flex(1.0).child(Rect::new(50.0, 20.0))
}

#[test]
fn a_growing_child_of_a_wrapping_row_fills_its_line() {
  // Beside what it shares its line with.
  let row = Row::new().wrap().spacing(0.0).width(300.0);
  let (_, spans) = spans_in(row.child(Rect::new(120.0, 20.0)).child(growing()), 400.0);
  assert_eq!(spans, [(0.0, 120.0), (120.0, 300.0)]);

  // And alone on the line it wrapped onto: it is its own size when the lines are broken.
  let row = Row::new().wrap().spacing(0.0).width(300.0);
  let (_, spans) = spans_in(row.child(Rect::new(280.0, 20.0)).child(growing()), 400.0);
  assert_eq!(spans, [(0.0, 280.0), (0.0, 300.0)]);

  // Two share what is left by their factors.
  let row = Row::new().wrap().spacing(0.0).width(300.0);
  let (_, spans) = spans_in(
    row
      .child(Rect::new(100.0, 20.0))
      .child(growing())
      .child(Column::new().flex(3.0).child(Rect::new(50.0, 20.0))),
    400.0,
  );
  assert_eq!(spans, [(0.0, 100.0), (100.0, 175.0), (175.0, 300.0)]);
}

#[test]
fn a_growing_child_longer_than_its_line_is_as_long_as_the_line() {
  let row = Row::new().wrap().spacing(0.0).width(200.0);
  let (_, spans) = spans_in(
    row
      .child(Rect::new(120.0, 20.0))
      .child(Row::new().flex(1.0).child(Text::new(CONTENT))),
    400.0,
  );
  assert_eq!(spans, [(0.0, 120.0), (0.0, 200.0)]);
}

#[test]
fn a_growing_child_of_a_wrapping_row_with_no_bound_keeps_its_size() {
  let row = Row::new().wrap().spacing(0.0);
  let (width, spans) = spans_in(row.child(Rect::new(120.0, 20.0)).child(growing()), f32::INFINITY);
  assert_eq!(width, 170.0);
  assert_eq!(spans, [(0.0, 120.0), (120.0, 170.0)]);
}
