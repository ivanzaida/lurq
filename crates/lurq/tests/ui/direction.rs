//! What a component of `lurq::ui` shows of the direction it is built in: a part's line along its start, and what
//! a row of its parts does by being a row.

use lurq::{
  app::{App, ctx::Placement},
  components::{Column, Popup, Rect},
  core::ElementRef,
  layout::Direction,
  ui::{Blockquote, Button},
};

use super::stage::Stage;

const SAID: &str = "A design system is a set of decisions you no longer have to make.";

fn staged(direction: Direction) -> Stage {
  let app = App::new();
  app.set_direction(direction);
  Stage::in_app(app, move |_| {
    Column::new()
      .width(380.0)
      .child(Blockquote::new(SAID).id("quote"))
      .child(Button::new("Save").id("save"))
      .into()
  })
}

/// Which sides of the quote have a line: the left, the right.
fn lines(stage: &mut Stage) -> (bool, bool) {
  let (x, y, width, height) = stage.bounds("quote");
  stage
    .quads()
    .into_iter()
    .find_map(|quad| {
      let border = quad.border?;
      ((quad.x, quad.y, quad.width, quad.height) == (x, y, width, height))
        .then_some((border.left.is_some(), border.right.is_some()))
    })
    .expect("the quote has a line")
}

#[test]
fn a_parts_line_along_its_start_is_at_the_right_right_to_left() {
  assert_eq!(lines(&mut staged(Direction::Ltr)), (true, false));
  assert_eq!(lines(&mut staged(Direction::Rtl)), (false, true));
}

#[test]
fn a_change_of_the_apps_direction_dresses_the_part_again() {
  let mut stage = staged(Direction::Ltr);
  assert_eq!(lines(&mut stage), (true, false));
  stage.app.set_direction(Direction::Rtl);
  stage.pass();
  assert_eq!(
    lines(&mut stage),
    (false, true),
    "what read the direction is rendered again"
  );
  stage.app.set_direction(Direction::Ltr);
  stage.pass();
  assert_eq!(lines(&mut stage), (true, false));
}

#[test]
fn a_component_that_is_as_wide_as_its_content_stands_at_the_start() {
  let (ltr, _, width, _) = staged(Direction::Ltr).bounds("save");
  let (rtl, ..) = staged(Direction::Rtl).bounds("save");
  assert_eq!(ltr, 0.0);
  assert_eq!(rtl, 380.0 - width, "a button in a column is at the column's right");
}

/// A box 60 wide at the start of a column 400 wide that is padded by 100 at each side, and a layer 120 wide placed
/// by it: wherever it is put beside the box, it is inside the window.
fn layered(direction: Direction, placement: Placement, held: Option<Direction>) -> Stage {
  let app = App::new();
  app.set_direction(direction);
  let anchor = ElementRef::new();
  Stage::in_app(app, move |ctx| {
    let anchor = anchor.clone();
    let build = move |_: &mut lurq::app::ctx::Ctx| {
      Column::new()
        .width(400.0)
        .height(200.0)
        .padding_horizontal(100.0)
        .child(Rect::new(60.0, 20.0).id("anchor").ref_element(anchor.clone()))
        .child(
          Popup::new(anchor.clone(), Rect::new(120.0, 40.0).id("layer"))
            .open_when(true)
            .placement(placement),
        )
    };
    match held {
      Some(held) => ctx.in_direction(held, build),
      None => build(ctx).into(),
    }
  })
}

/// The left and the right edge of the element with `id`.
fn edges(stage: &mut Stage, id: &str) -> (f32, f32) {
  let (x, _, width, _) = stage.bounds(id);
  (x, x + width)
}

#[test]
fn a_layer_at_its_anchors_start_has_its_right_edge_on_the_anchors_right_to_left() {
  let mut ltr = layered(Direction::Ltr, Placement::BottomStart, None);
  assert_eq!(edges(&mut ltr, "anchor"), (100.0, 160.0));
  assert_eq!(
    edges(&mut ltr, "layer"),
    (100.0, 220.0),
    "left to right the left edges meet"
  );

  let mut rtl = layered(Direction::Rtl, Placement::BottomStart, None);
  assert_eq!(
    edges(&mut rtl, "anchor"),
    (240.0, 300.0),
    "the anchor is at the column's start, the right"
  );
  assert_eq!(
    edges(&mut rtl, "layer"),
    (180.0, 300.0),
    "and the layer starts where it does"
  );

  // At the anchor's end the other edges meet.
  let mut ltr = layered(Direction::Ltr, Placement::BottomEnd, None);
  assert_eq!(edges(&mut ltr, "layer"), (40.0, 160.0));
  let mut rtl = layered(Direction::Rtl, Placement::BottomEnd, None);
  assert_eq!(edges(&mut rtl, "layer"), (240.0, 360.0));
}

#[test]
fn a_layer_beside_its_anchor_is_on_the_side_it_names() {
  let mut rtl = layered(Direction::Rtl, Placement::LeftStart, None);
  assert_eq!(
    edges(&mut rtl, "layer").1,
    240.0,
    "to the left of the anchor in either direction"
  );
  let mut ltr = layered(Direction::Ltr, Placement::RightStart, None);
  assert_eq!(edges(&mut ltr, "layer").0, 160.0);
  let mut rtl = layered(Direction::Rtl, Placement::RightStart, None);
  assert_eq!(edges(&mut rtl, "layer").0, 300.0);
  // What opens toward the end asks which side that is.
  assert_eq!(Placement::RightStart.toward_end(Direction::Rtl), Placement::LeftStart);
  assert_eq!(Placement::RightStart.toward_end(Direction::Ltr), Placement::RightStart);
  assert_eq!(Placement::Bottom.toward_end(Direction::Rtl), Placement::Bottom);
  assert_eq!(Placement::TopStart.by_side(Direction::Rtl), Placement::TopEnd);
  assert_eq!(Placement::Right.by_side(Direction::Rtl), Placement::Right);
}

#[test]
fn a_layer_declared_in_a_part_held_left_to_right_is_placed_left_to_right() {
  let mut stage = layered(Direction::Rtl, Placement::BottomStart, Some(Direction::Ltr));
  // The held column is laid out from the left, and so its layer is.
  assert_eq!(edges(&mut stage, "anchor"), (100.0, 160.0));
  assert_eq!(edges(&mut stage, "layer"), (100.0, 220.0));
}
