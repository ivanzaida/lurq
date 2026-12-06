//! A child that gives way in two steps (`shrink_then`): down to one floor in its own order, and on down to a lower
//! floor in a later one, after the orders between are at their floors (issue #344).

use lurq::{
  components::{Rect, Row},
  layout::layout_kind::ShrinkLimit,
};

use super::{LINE_HEIGHT, child_widths, layout_once};

/// A leading button of 300 that gives way to 140 first, then to 48 in order 2; a strip of 400 in order 1, down to
/// 100; and an end of 50 in order 3, down to 20.
fn line() -> Row {
  Row::new()
    .child(
      Rect::new(300.0, LINE_HEIGHT)
        .flex_shrink(1.0)
        .shrink_limit(ShrinkLimit::ContentOr(140.0))
        .shrink_then(2, ShrinkLimit::MinSize)
        .min_width(48.0),
    )
    .child(Rect::new(400.0, LINE_HEIGHT).flex_shrink(1.0).shrink_order(1).min_width(100.0))
    .child(Rect::new(50.0, LINE_HEIGHT).flex_shrink(1.0).shrink_order(3).min_width(20.0))
}

fn widths_at(short_by: f32) -> Vec<f32> {
  let (_, layout) = layout_once(line(), 750.0 - short_by, LINE_HEIGHT);
  child_widths(&layout)
}

#[test]
fn a_child_gives_way_to_its_first_floor_before_the_later_orders() {
  assert_eq!(widths_at(0.0), [300.0, 400.0, 50.0]);
  assert_eq!(widths_at(100.0), [200.0, 400.0, 50.0], "its first step");
  assert_eq!(widths_at(160.0), [140.0, 400.0, 50.0], "at its first floor");
}

#[test]
fn the_orders_between_give_way_before_its_second_step() {
  assert_eq!(widths_at(260.0), [140.0, 300.0, 50.0], "the strip gives way");
  assert_eq!(widths_at(460.0), [140.0, 100.0, 50.0], "the strip at its floor");
}

#[test]
fn its_second_step_comes_before_the_later_orders() {
  assert_eq!(widths_at(500.0), [100.0, 100.0, 50.0], "on down in order 2");
  assert_eq!(widths_at(552.0), [48.0, 100.0, 50.0], "at its second floor");
  assert_eq!(widths_at(572.0), [48.0, 100.0, 30.0], "then order 3");
}

#[test]
fn a_second_order_not_after_the_first_is_one_step_to_the_lower_floor() {
  let row = Row::new()
    .child(
      Rect::new(300.0, LINE_HEIGHT)
        .flex_shrink(1.0)
        .shrink_order(1)
        .shrink_limit(ShrinkLimit::ContentOr(140.0))
        .shrink_then(0, ShrinkLimit::MinSize)
        .min_width(48.0),
    )
    .child(Rect::new(400.0, LINE_HEIGHT).flex_shrink(1.0).shrink_order(2).min_width(100.0));
  let (_, layout) = layout_once(row, 700.0 - 200.0, LINE_HEIGHT);
  assert_eq!(child_widths(&layout), [100.0, 400.0]);
}
