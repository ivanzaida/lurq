use lurq::{
  app::Tree,
  components::{Column, Rect, Row},
  layout::{Constraints, Size},
};

use super::super::PassLayoutExt;

// Issue #334: a child placed with `absolute_position` is out of the flow of a row, as of a stack.
#[test]
fn absolute_child_takes_no_room_in_a_row() {
  let mut runtime = Tree::new();
  runtime.set_root(
    Row::new()
      .spacing(10.0)
      .child(Rect::new(320.0, 20.0).absolute_position(5.0, 7.0))
      .child(Rect::new(40.0, 20.0))
      .child(Rect::new(30.0, 20.0)),
  );

  let result = runtime
    .pass_layout(Constraints::loose(Size::new(800.0, 600.0)))
    .unwrap();

  assert_eq!(
    result.size.width, 80.0,
    "the row is as long as the two in its flow and one gap"
  );
  let placed = &result.children[0];
  assert_eq!((placed.offset.x, placed.offset.y), (5.0, 7.0));
  assert_eq!(placed.result.size.width, 320.0);
  assert_eq!(
    result.children[1].offset.x, 0.0,
    "what follows stands where it would without it"
  );
  assert_eq!(result.children[2].offset.x, 50.0);
}

#[test]
fn absolute_child_takes_no_room_in_a_column() {
  let mut runtime = Tree::new();
  runtime.set_root(
    Column::new()
      .child(Rect::new(20.0, 20.0))
      .child(Rect::new(20.0, 300.0).absolute_position(0.0, 0.0))
      .child(Rect::new(20.0, 30.0)),
  );

  let result = runtime
    .pass_layout(Constraints::loose(Size::new(800.0, 600.0)))
    .unwrap();

  assert_eq!(result.size.height, 50.0);
  assert_eq!(result.children[2].offset.y, 20.0);
  assert_eq!(result.children[1].result.size.height, 300.0);
}

#[test]
fn absolute_child_is_in_no_line_of_a_wrapping_row() {
  let mut runtime = Tree::new();
  runtime.set_root(
    Row::new()
      .wrap()
      .child(Rect::new(40.0, 20.0))
      .child(Rect::new(500.0, 20.0).absolute_position(3.0, 4.0))
      .child(Rect::new(40.0, 20.0)),
  );

  let result = runtime
    .pass_layout(Constraints::loose(Size::new(100.0, 600.0)))
    .unwrap();

  assert_eq!(result.size, Size::new(80.0, 20.0), "one line of the two in flow");
  assert_eq!(result.children[2].offset.x, 40.0);
  let placed = &result.children[1];
  assert_eq!((placed.offset.x, placed.offset.y), (3.0, 4.0));
}
