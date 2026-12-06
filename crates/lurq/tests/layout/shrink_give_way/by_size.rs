//! What one order shares of a line's overflow is shared by factor times size, as flex items shrink on the web
//! (issue #329); a growing child that gives way by the rules keeps its size until the rules say it gives way; and
//! a child gives way down to a size or keeps its own where that is less (`ShrinkLimit::ContentOr`, issue #331).

use lurq::{
  components::{Rect, Row, Text},
  layout::layout_kind::ShrinkLimit,
  node::dimension::Dimension,
};

use super::{assert_close, child_widths, drawn_texts, label, layout_once};

const HEIGHT: f32 = 20.0;

#[test]
fn give_way_one_order_shares_by_size() {
  // Of an overflow of 110 a child of 1000 gives 100 and a child of 100 gives 10: each loses the same part of
  // its size.
  let row = Row::new()
    .spacing(0.0)
    .child(Rect::new(100.0, 10.0).flex_shrink(1.0))
    .child(Rect::new(1000.0, 10.0).flex_shrink(1.0));
  let (_, layout) = layout_once(row, 990.0, 10.0);
  assert_eq!(child_widths(&layout), [90.0, 900.0]);
}

#[test]
fn give_way_a_short_child_beside_a_very_long_one_is_not_squeezed_to_nothing() {
  let branch = "a-branch-of-two-hundred-characters-".repeat(6);
  let row = || {
    Row::new()
      .spacing(0.0)
      .child(label("You").flex_shrink(1.0).min_width(Dimension::Px(0.0)))
      .child(
        Text::new(&branch)
          .nowrap()
          .flex_shrink(1.0)
          .min_width(Dimension::Px(0.0)),
      )
  };
  let (_, natural) = layout_once(Row::new().child(row()), 4000.0, HEIGHT);
  let natural = child_widths(&natural.children[0].result);
  assert!(natural[1] > 1000.0, "a very long branch: {natural:?}");

  let (tree, layout) = layout_once(row(), 300.0, HEIGHT);
  let widths = child_widths(&layout);
  assert_close(widths[0] + widths[1], 300.0, "the line is filled");
  // Each keeps the same part of its size: the short one most of what it is, not half of the overflow less.
  let kept = 300.0 / (natural[0] + natural[1]);
  assert!(
    (widths[0] - natural[0] * kept).abs() <= 1.0,
    "the short one keeps its part: {} of {}",
    widths[0],
    natural[0]
  );
  assert!(widths[0] > 0.0, "it is not squeezed to nothing");
  assert!(!drawn_texts(&tree, &layout).is_empty());
}

#[test]
fn give_way_the_factor_still_weighs_children_of_one_size() {
  let row = Row::new()
    .spacing(0.0)
    .child(Rect::new(100.0, 10.0).flex_shrink(1.0))
    .child(Rect::new(100.0, 10.0).flex_shrink(3.0));
  let (_, layout) = layout_once(row, 160.0, 10.0);
  assert_eq!(child_widths(&layout), [90.0, 70.0]);
}

#[test]
fn give_way_a_growing_child_of_a_later_order_keeps_its_width_while_an_earlier_one_gives_way() {
  let line = || {
    Row::new()
      .spacing(0.0)
      .child(
        label("A long name that should give way first")
          .flex_shrink(1.0)
          .min_width(Dimension::Px(0.0))
          .shrink_order(0),
      )
      .child(label("finished").flex(1.0).shrink_order(1))
  };
  let (_, natural) = layout_once(Row::new().child(line()), 4000.0, HEIGHT);
  let natural = child_widths(&natural.children[0].result);
  let finished = {
    let (_, alone) = layout_once(Row::new().child(label("finished")), 4000.0, HEIGHT);
    alone.children[0].result.size.width
  };
  assert!(natural[0] > 150.0, "{natural:?}");

  // Narrower than the two: the name gives way, and the later order is whole.
  let width = natural[0] + finished - 60.0;
  let (tree, layout) = layout_once(line(), width, HEIGHT);
  let widths = child_widths(&layout);
  assert_close(widths[1], finished, "the growing child keeps its own width");
  assert_close(widths[0], natural[0] - 60.0, "the earlier order gives way");
  let drawn = drawn_texts(&tree, &layout);
  assert!(drawn[0].ends_with('…'), "the name is cut: {drawn:?}");
  assert_eq!(drawn[1], "finished", "the later order is whole");

  // With room to spare it grows into it, as before.
  let (_, layout) = layout_once(line(), natural[0] + finished + 40.0, HEIGHT);
  let widths = child_widths(&layout);
  assert_close(widths[0], natural[0], "the name is whole");
  assert_close(widths[1], finished + 40.0, "the growing child takes the room");

  // Narrower than the growing child alone: the earlier order has given all but what the cut of an ellipsis
  // leaves it, and the growing child gives way too. The line is filled and no wider.
  let (_, layout) = layout_once(line(), finished - 10.0, HEIGHT);
  let widths = child_widths(&layout);
  assert!(widths[0] < 5.0, "the earlier order is at its floor: {widths:?}");
  assert!(widths[1] < finished, "then the growing child gives way: {widths:?}");
  assert_close(widths[0] + widths[1], finished - 10.0, "the line is filled");
}

#[test]
fn give_way_a_growing_child_shares_the_overflow_with_a_shrinking_one_of_its_order() {
  let line = || {
    Row::new()
      .spacing(0.0)
      .child(Rect::new(400.0, 10.0).flex_shrink(1.0).min_width(Dimension::Px(0.0)))
      .child(
        Row::new()
          .spacing(0.0)
          .flex_full(1.0, 1.0, None)
          .min_width(Dimension::Px(0.0))
          .child(Rect::new(100.0, 10.0))
          .child(Rect::new(700.0, 10.0).flex_shrink(1.0).min_width(Dimension::Px(0.0))),
      )
  };
  // The two are 1200 in a line of 600: each keeps half of its size, and what was not asked to give way is whole.
  let (_, layout) = layout_once(line(), 600.0, 10.0);
  assert_eq!(child_widths(&layout), [200.0, 400.0]);
  assert_eq!(child_widths(&layout.children[1].result), [100.0, 300.0]);

  // In a line with room the growing child takes what the other leaves.
  let (_, layout) = layout_once(line(), 1500.0, 10.0);
  assert_eq!(child_widths(&layout), [400.0, 1100.0]);
}

#[test]
fn give_way_a_child_that_only_grows_takes_what_the_others_leave_as_before() {
  let row = Row::new()
    .spacing(0.0)
    .child(Rect::new(400.0, 10.0).flex_shrink(1.0).min_width(Dimension::Px(0.0)))
    .child(Row::new().flex(1.0).child(Rect::new(300.0, 10.0)));
  let (_, layout) = layout_once(row, 600.0, 10.0);
  assert_eq!(child_widths(&layout), [400.0, 200.0]);
}

#[test]
fn give_way_content_or_keeps_a_narrow_child_and_stops_a_wide_one_at_the_size() {
  let name = |width: f32| {
    Rect::new(width, 10.0)
      .flex_shrink(1.0)
      .shrink_limit(ShrinkLimit::ContentOr(200.0))
  };
  let row = |width: f32| {
    Row::new()
      .spacing(0.0)
      .child(name(width))
      .child(Rect::new(300.0, 10.0).flex_shrink(1.0).shrink_order(1))
  };
  // A name of 120 keeps 120: the next order gives way for it.
  let (_, layout) = layout_once(row(120.0), 320.0, 10.0);
  assert_eq!(child_widths(&layout), [120.0, 200.0]);
  // A name of 400 gives way down to 200, and no further.
  let (_, layout) = layout_once(row(400.0), 600.0, 10.0);
  assert_eq!(child_widths(&layout), [300.0, 300.0]);
  let (_, layout) = layout_once(row(400.0), 450.0, 10.0);
  assert_eq!(child_widths(&layout), [200.0, 250.0]);
}

#[test]
fn give_way_content_or_is_never_under_a_least_size_of_the_childs_own() {
  let row = Row::new()
    .spacing(0.0)
    .child(
      Rect::new(400.0, 10.0)
        .flex_shrink(1.0)
        .min_width(Dimension::Px(250.0))
        .shrink_limit(ShrinkLimit::ContentOr(200.0)),
    )
    .child(Rect::new(300.0, 10.0).flex_shrink(1.0).shrink_order(1));
  let (_, layout) = layout_once(row, 450.0, 10.0);
  assert_eq!(child_widths(&layout), [250.0, 200.0]);
}
