//! `focusable(false)` on the controls of the design system: the control takes no focus, by a press, by Tab or by a
//! request, a press of it still does what it did and leaves the focus where it was, and what the app put in a
//! component is as the app made it.

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{Accelerator, ctx::Ctx, events::MouseButton},
  components::{Column, Row},
  core::{Date, Signal, Time},
  layout::layout_kind::ScrollState,
  node::Element,
  ui::*,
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

fn text(value: &str) -> Signal<String> {
  Signal::new(value.to_owned())
}

fn themes() -> Vec<(String, &'static str)> {
  vec![("system".to_owned(), "System"), ("light".to_owned(), "Light")]
}

#[test]
fn the_text_fields() {
  both_ways(|_, focusable| Input::new(text("a")).focusable(focusable).into());
  both_ways(|_, focusable| Textarea::new(text("a")).focusable(focusable).into());
  both_ways(|_, focusable| NumberInput::new(Signal::new(4.0)).focusable(focusable).into());
  both_ways(|_, focusable| PasswordInput::new(text("a")).focusable(focusable).into());
  both_ways(|ctx, focusable| PasswordInput::new(text("a")).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| SearchField::new(text("a")).focusable(focusable).into());
  both_ways(|_, focusable| PathField::new(text("a")).focusable(focusable).into());
  both_ways(|ctx, focusable| PathField::new(text("a")).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| {
    ColorField::new(Signal::new(lurq::node::color::Color::from_hex("#2563eb")))
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| InputOtp::new(text("12")).focusable(focusable).into());
  both_ways(|_, focusable| TokenInput::new(text("a")).focusable(focusable).into());
  both_ways(|_, focusable| {
    Mentions::new(text("a"), &MentionsController::new())
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| Editable::new(text("a")).focusable(focusable).into());
  both_ways(|ctx, focusable| Editable::new(text("a")).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| {
    RichTextEditor::new(Signal::new(lurq::components::RichText::plain("a")))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    RichTextEditor::new(Signal::new(lurq::components::RichText::plain("a")))
      .focusable(focusable)
      .mount(ctx)
  });
}

#[test]
fn the_fields_of_parts_and_the_selects() {
  let day = Date::new(2026, 12, 3).unwrap();
  both_ways(move |_, focusable| DateField::new(Signal::new(day)).focusable(focusable).into());
  both_ways(move |ctx, focusable| DateField::new(Signal::new(day)).focusable(focusable).mount(ctx));
  let hour = Time::new(14, 2, 0).unwrap();
  both_ways(move |_, focusable| TimeField::new(Signal::new(hour)).focusable(focusable).into());
  both_ways(move |ctx, focusable| TimeField::new(Signal::new(hour)).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| {
    ShortcutRecorder::new(Signal::new(Accelerator::parse("Ctrl+K").unwrap()))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    ShortcutRecorder::new(Signal::new(Accelerator::parse("Ctrl+K").unwrap()))
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    Select::new(Signal::new("system".to_owned()), themes())
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    Combobox::new(Signal::new("system".to_owned()), themes())
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    MultiSelect::new(Signal::new(vec!["system".to_owned()]), themes())
      .focusable(focusable)
      .into()
  });
}
