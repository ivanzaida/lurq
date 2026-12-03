//! `focusable(false)` on the controls of the design system: the control takes no focus, by a press, by Tab or by a
//! request, a press of it still does what it did and leaves the focus where it was, and what the app put in a
//! component is as the app made it.

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{ctx::Ctx, events::MouseButton},
  components::{Column, Row},
  core::Signal,
  layout::layout_kind::ScrollState,
  node::Element,
  ui::{
    AngleSlider, BackToTop, Button, Checkbox, CheckboxCard, CheckboxCardGroup, CheckboxGroup, Chip, ChipGroup,
    ColorSwatch, Fab, InfoLabel, Link, PlayButton, Radio, RadioCard, RadioCardGroup, RadioGroup, RangeSlider, Rating,
    SegmentedControl, Slider, Switch, Tag, Toggle, ToggleGroup, icons,
  },
};

use super::stage::Stage;

fn focused(stage: &Stage) -> Option<String> {
  stage
    .tree
    .focused_element()
    .and_then(|element| element.id().map(str::to_owned))
}

/// A page of a button that takes the focus (`before`), what `control` builds in a box of its own (`box`), and
/// another button (`after`).
fn page(control: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) -> Stage {
  let mut stage = Stage::new(move |ctx: &mut Ctx| {
    Column::new()
      .size(400.0, 300.0)
      .spacing(8.0)
      .child(Button::new("Before").id("before"))
      .child(Row::new().id("box").child(control(ctx)))
      .child(Button::new("After").id("after"))
      .into()
  });
  stage.tree.resize(400, 300);
  stage.pass();
  stage
}

fn press(stage: &mut Stage, x: f32, y: f32) {
  stage.tree.mouse_move(x, y);
  stage.tree.mouse_down(x, y, MouseButton::Left);
  stage.tree.mouse_up(x, y, MouseButton::Left);
  stage.pass();
}

/// Presses all over what the page's box holds, and Tab from `before`: the focus stays on `before` under every
/// press, and Tab goes to `after`, past everything between them.
#[track_caller]
fn takes_no_focus(stage: &mut Stage) {
  stage.click("before");
  assert_eq!(focused(stage).as_deref(), Some("before"));
  let (x, y, width, height) = stage.bounds("box");
  assert!(width > 0.0 && height > 0.0, "the control is laid out");
  for row in 0..3 {
    for column in 0..7 {
      let at = (
        x + width * (column as f32 + 0.5) / 7.0,
        y + height * (row as f32 + 0.5) / 3.0,
      );
      press(stage, at.0, at.1);
      assert_eq!(
        focused(stage).as_deref(),
        Some("before"),
        "a press at {at:?} moved the focus"
      );
    }
  }
  stage.key("Escape");
  stage.pass();
  if focused(stage).as_deref() != Some("before") {
    stage.click("before");
  }
  stage.key("Tab");
  assert_eq!(focused(stage).as_deref(), Some("after"), "Tab stopped between");
}

/// What `control` builds takes the focus by a press or by Tab when it is not told otherwise: the page tells one
/// that does from one that does not.
#[track_caller]
fn takes_the_focus(stage: &mut Stage) {
  stage.click("before");
  stage.key("Tab");
  assert_ne!(focused(stage).as_deref(), Some("after"), "Tab stops at it");
  assert_ne!(focused(stage).as_deref(), Some("before"));
}

/// Checks a control both ways: as it is built with `true`, a stop of Tab, and with `false`, taking no focus.
#[track_caller]
fn both_ways(control: impl Fn(&mut Ctx, bool) -> Element + Send + Sync + Clone + 'static) {
  let told = control.clone();
  takes_the_focus(&mut page(move |ctx| told(ctx, true)));
  takes_no_focus(&mut page(move |ctx| control(ctx, false)));
}

#[test]
fn a_button_told_so_takes_no_focus_and_is_still_pressed() {
  let pressed = Arc::new(AtomicUsize::new(0));
  let count = pressed.clone();
  let mut stage = page(move |_| {
    let count = count.clone();
    Button::new("Bold")
      .id("bold")
      .focusable(false)
      .on_click(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
      })
      .into()
  });
  takes_no_focus(&mut stage);
  assert_eq!(pressed.load(Ordering::SeqCst), 21, "every press was the button's");
  // A request for it is ignored.
  stage.tree.get_element_by_id_mut("bold").expect("the button").focus();
  assert_eq!(focused(&stage).as_deref(), Some("after"));

  // One not told so takes it, as before.
  let mut stage = page(|_| Button::new("Bold").id("bold").into());
  stage.click("bold");
  assert_eq!(focused(&stage).as_deref(), Some("bold"));
}

#[test]
fn the_buttons_and_the_marks() {
  both_ways(|_, focusable| Button::new("Save").focusable(focusable).into());
  both_ways(|_, focusable| Link::new("Docs").on_click(|_| {}).focusable(focusable).into());
  both_ways(|_, focusable| Fab::new("New", icons::PLUS).focusable(focusable).into());
  both_ways(|_, focusable| PlayButton::new().focusable(focusable).into());
  both_ways(|_, focusable| Toggle::new("Bold").focusable(focusable).into());
  both_ways(|_, focusable| Chip::new("Draft").focusable(focusable).into());
  both_ways(|_, focusable| Tag::new("Draft").on_remove(|| {}).focusable(focusable).into());
  both_ways(|_, focusable| ColorSwatch::new("#2563eb").on_click(|_| {}).focusable(focusable).into());
  both_ways(|_, focusable| InfoLabel::new("Name").info("What it is").focusable(focusable).into());
  both_ways(|ctx, focusable| {
    InfoLabel::new("Name")
      .info("What it is")
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    BackToTop::new(&ScrollState::new())
      .force_shown(Some(true))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    BackToTop::new(&ScrollState::new())
      .force_shown(Some(true))
      .focusable(focusable)
      .mount(ctx)
  });
}

#[test]
fn the_checks_and_the_choices() {
  both_ways(|_, focusable| Checkbox::new("Agree").focusable(focusable).into());
  both_ways(|_, focusable| Radio::new("Daily").focusable(focusable).into());
  both_ways(|_, focusable| Switch::new("Sync").focusable(focusable).into());
  both_ways(|_, focusable| CheckboxCard::new("Backups").focusable(focusable).into());
  both_ways(|_, focusable| RadioCard::new("Daily").focusable(focusable).into());
  both_ways(|_, focusable| {
    CheckboxGroup::new(Signal::new(vec!["a"]), [("a", "A"), ("b", "B")])
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    RadioGroup::new(Signal::new("a"), [("a", "A"), ("b", "B")])
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    ChipGroup::new(Signal::new("a"), [("a", "A"), ("b", "B")])
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    ToggleGroup::new(Signal::new("a"), [("a", "A"), ("b", "B")])
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    SegmentedControl::new(Signal::new("a"), [("a", "A"), ("b", "B")])
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    SegmentedControl::new(Signal::new("a"), [("a", "A"), ("b", "B")])
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    RadioCardGroup::new(
      Signal::new("a"),
      [("a", RadioCard::new("A")), ("b", RadioCard::new("B"))],
    )
    .focusable(focusable)
    .into()
  });
  both_ways(|_, focusable| {
    CheckboxCardGroup::new(
      Signal::new(vec!["a"]),
      [("a", CheckboxCard::new("A")), ("b", CheckboxCard::new("B"))],
    )
    .focusable(focusable)
    .into()
  });
}

#[test]
fn the_sliders_and_the_rating() {
  both_ways(|_, focusable| Slider::new(Signal::new(40.0)).focusable(focusable).into());
  both_ways(|_, focusable| RangeSlider::new(Signal::new((20.0, 60.0))).focusable(focusable).into());
  both_ways(|_, focusable| AngleSlider::new(Signal::new(90.0)).focusable(focusable).into());
  both_ways(|_, focusable| Rating::new(Signal::new(3.0)).focusable(focusable).into());
  both_ways(|ctx, focusable| Rating::new(Signal::new(3.0)).focusable(focusable).mount(ctx));
}
