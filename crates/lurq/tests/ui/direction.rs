//! What a component of `lurq::ui` shows of the direction it is built in: a part's line along its start, and what
//! a row of its parts does by being a row.

use lurq::{
  app::App,
  components::Column,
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
