//! A layer that takes the focus as it opens shows it (issue #315): the control a dialog, a popconfirm or a menu
//! opened by a press of the mouse puts the focus on has its ring, the close button too, and one opened by a
//! finger has none until a key is pressed.

use lurq::{
  app::{
    ctx::Ctx,
    events::MouseButton,
    theme::{PaletteColor, ThemePalette},
  },
  components::{Column, Rect, Row},
  core::{ElementRef, Signal},
  node::{Element, color::Color},
  ui::{Button, Dialog, Menu, MenuItem, Popconfirm},
};

use super::stage::Stage;

fn ring() -> Color {
  ThemePalette::light().get(PaletteColor::Ring)
}

fn stage(scene: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) -> Stage {
  let mut stage = Stage::new(scene);
  stage.tree.resize(400, 300);
  stage.pass();
  stage
}

fn focused(stage: &Stage) -> Option<String> {
  stage
    .tree
    .focused_element()
    .and_then(|element| element.id().map(str::to_owned))
}

/// A button that opens a confirmation of Cancel and Delete, with a close button where `close`.
fn confirmation(open: &Signal<bool>, close: bool) -> Stage {
  let held = open.clone();
  stage(move |_| {
    let (show, cancel) = (held.clone(), held.clone());
    Column::new()
      .size(400.0, 300.0)
      .child(Button::new("Delete run…").id("open").on_click(move |_| show.set(true)))
      .child(
        Dialog::new(held.clone())
          .title("Delete run?")
          .close_button(close)
          .footer(Button::new("Cancel").id("cancel").on_click(move |_| cancel.set(false)))
          .footer(Button::new("Delete").id("delete"))
          .id("d"),
      )
      .into()
  })
}

#[test]
fn a_dialog_opened_by_a_press_of_the_mouse_shows_the_control_it_focuses() {
  let open = Signal::new(false);
  let mut stage = confirmation(&open, false);
  stage.click("open");
  assert!(open.get());
  stage.pass();
  assert_eq!(focused(&stage).as_deref(), Some("cancel"));
  assert!(stage.tree.focus_visible(), "the focus the dialog set is shown");
  assert!(stage.has_ring(ring()), "its ring is painted");

  // Tab goes on with the ring, as from the keyboard.
  stage.key("Tab");
  assert_eq!(focused(&stage).as_deref(), Some("delete"));
  assert!(stage.tree.focus_visible());
}

#[test]
fn a_press_of_the_mouse_in_the_dialog_takes_the_ring_away() {
  let open = Signal::new(false);
  let mut stage = confirmation(&open, false);
  stage.click("open");
  stage.pass();
  assert!(stage.tree.focus_visible());
  // On the panel, beside its buttons: the focus stays where it was.
  let (x, y, ..) = stage.bounds("d");
  stage.tree.mouse_move(x + 4.0, y + 4.0);
  stage.tree.mouse_down(x + 4.0, y + 4.0, MouseButton::Left);
  stage.tree.mouse_up(x + 4.0, y + 4.0, MouseButton::Left);
  stage.pass();
  assert!(open.get(), "a press on the panel closes nothing");
  assert!(!stage.tree.focus_visible(), "a pointer that presses shows no ring");
  assert!(!stage.has_ring(ring()));
}

#[test]
fn the_close_button_is_shown_where_the_focus_goes_to_it() {
  let open = Signal::new(false);
  let mut stage = confirmation(&open, true);
  stage.click("open");
  stage.pass();
  let first = focused(&stage);
  assert_ne!(
    first.as_deref(),
    Some("cancel"),
    "the close button is the first control"
  );
  assert!(stage.tree.focus_visible(), "and its focus is shown");
  assert!(stage.has_ring(ring()));
  // It is the one Enter presses.
  stage.key("Enter");
  assert!(!open.get());
}

#[test]
fn a_dialog_opened_by_a_finger_shows_no_ring_until_a_key_is_pressed() {
  let open = Signal::new(false);
  let mut stage = confirmation(&open, false);
  stage.tap("open");
  assert!(open.get());
  stage.pass();
  assert_eq!(focused(&stage).as_deref(), Some("cancel"));
  assert!(!stage.tree.focus_visible(), "a finger opened it: no ring");
  assert!(!stage.has_ring(ring()));
  stage.key("ArrowRight");
  assert!(stage.tree.focus_visible(), "a key shows it");
}

#[test]
fn the_focus_a_dialog_gives_back_follows_the_last_input() {
  let open = Signal::new(false);
  let mut stage = confirmation(&open, false);
  stage.click("open");
  stage.pass();
  stage.click("cancel");
  assert!(!open.get());
  stage.pass();
  assert_eq!(focused(&stage).as_deref(), Some("open"), "back to what opened it");
  assert!(!stage.tree.focus_visible(), "closed by the mouse: no ring on it");

  stage.click("open");
  stage.pass();
  assert!(stage.tree.focus_visible(), "shown again as it opens again");
  stage.key("Escape");
  assert!(!open.get());
  stage.pass();
  assert_eq!(focused(&stage).as_deref(), Some("open"));
  assert!(
    stage.tree.focus_visible(),
    "closed by a key: the ring is on what opened it"
  );
}

#[test]
fn a_popconfirm_opened_by_a_press_shows_the_button_it_focuses() {
  let open = Signal::new(false);
  let (anchor, held) = (ElementRef::new(), open.clone());
  let mut stage = stage(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .padding_left(20.0)
      .padding_top(20.0)
      .child(
        Row::new().child(
          Popconfirm::new(held.clone(), anchor.clone())
            .id("panel")
            .trigger(Button::new("Delete file").id("trigger"))
            .title("Delete this file?")
            .confirm("Yes", || {})
            .cancel("No", || {}),
        ),
      )
      .child(Rect::new(1.0, 180.0))
      .into()
  });
  stage.click("trigger");
  assert!(open.get());
  stage.pass();
  assert!(stage.tree.focused_element().is_some());
  assert!(stage.tree.focus_visible(), "the button Space presses is shown");
  assert!(stage.has_ring(ring()));
}

#[test]
fn a_menu_opened_by_a_press_has_its_first_item_lit() {
  let open = Signal::new(false);
  let (anchor, held) = (ElementRef::new(), open.clone());
  let mut stage = stage(move |_| {
    let show = held.clone();
    Column::new()
      .size(400.0, 300.0)
      .padding(20.0)
      .child(
        Button::new("Edit")
          .id("open")
          .ref_element(anchor.clone())
          .on_click(move |_| show.set(true)),
      )
      .child(
        Menu::new(held.clone(), anchor.clone())
          .item(MenuItem::new("Rename").id("rename"))
          .item(MenuItem::new("Duplicate").id("duplicate")),
      )
      .into()
  });
  stage.click("open");
  assert!(open.get());
  stage.pass();
  assert_eq!(focused(&stage).as_deref(), Some("rename"));
  assert!(
    stage.tree.focus_visible(),
    "the item Enter chooses is the one that is lit"
  );
  assert_eq!(
    stage.fill_color("rename"),
    Some(ThemePalette::light().get(PaletteColor::Highlight))
  );

  // The pointer that moves to another item takes the focus, and the light, to it.
  stage.hover("duplicate");
  assert_eq!(focused(&stage).as_deref(), Some("duplicate"));
  assert_ne!(
    stage.fill_color("rename"),
    Some(ThemePalette::light().get(PaletteColor::Highlight))
  );
}
