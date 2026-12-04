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
      .size(600.0, 900.0)
      .spacing(8.0)
      .child(Button::new("Before").id("before"))
      .child(Row::new().id("box").child(control(ctx)))
      .child(Button::new("After").id("after"))
      .into()
  });
  stage.tree.resize(600, 900);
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
      assert!(at.0 < 600.0 && at.1 < 900.0, "the control is in the window");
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

fn day(month: u8, day: u8) -> Date {
  Date::new(2026, month, day).unwrap()
}

/// With what the app put in the box's component, a button `inner`: Tab from `before` stops at it, whatever the
/// component was told of its own focus.
#[track_caller]
fn keeps_the_apps(control: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) {
  let mut stage = page(control);
  stage.click("before");
  for _ in 0..6 {
    stage.key("Tab");
    if focused(&stage).as_deref() == Some("inner") {
      break;
    }
  }
  assert_eq!(
    focused(&stage).as_deref(),
    Some("inner"),
    "what the app put in it takes the focus"
  );
  stage.click("before");
  stage.click("inner");
  assert_eq!(focused(&stage).as_deref(), Some("inner"), "and a press of it");
}

fn inner() -> Button {
  Button::new("Inner").id("inner")
}

#[test]
fn the_pickers() {
  both_ways(|_, focusable| {
    Calendar::new(Signal::new(Some(day(11, 9))))
      .today(day(11, 9))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    Calendar::new(Signal::new(Some(day(11, 9))))
      .today(day(11, 9))
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    DatePicker::new(Signal::new(Some(day(11, 9))))
      .today(day(11, 9))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    DatePicker::new(Signal::new(Some(day(11, 9))))
      .today(day(11, 9))
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    DateRangePicker::new(Signal::new(None))
      .today(day(11, 9))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    DateRangePicker::new(Signal::new(None))
      .today(day(11, 9))
      .focusable(focusable)
      .mount(ctx)
  });
  let hour = Time::new(14, 2, 0).unwrap();
  both_ways(move |_, focusable| TimePicker::new(Signal::new(hour)).focusable(focusable).into());
  both_ways(move |ctx, focusable| TimePicker::new(Signal::new(hour)).focusable(focusable).mount(ctx));
  let month = lurq::core::YearMonth::new(2026, 12).unwrap();
  both_ways(move |_, focusable| MonthPicker::new(Signal::new(month)).focusable(focusable).into());
  both_ways(move |ctx, focusable| MonthPicker::new(Signal::new(month)).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| YearPicker::new(Signal::new(2026)).focusable(focusable).into());
  both_ways(|ctx, focusable| YearPicker::new(Signal::new(2026)).focusable(focusable).mount(ctx));
  let blue = lurq::node::color::Color::from_hex("#2563eb");
  both_ways(move |_, focusable| ColorPicker::new(Signal::new(blue)).focusable(focusable).into());
  both_ways(move |_, focusable| {
    SwatchPicker::new(
      Signal::new(blue),
      [
        Swatch::new(blue),
        Swatch::new(lurq::node::color::Color::from_hex("#16a34a")),
      ],
    )
    .focusable(focusable)
    .into()
  });
  let tree = || [TreeItem::new("src", "src").item(TreeItem::new("main", "main.rs"))];
  both_ways(move |_, focusable| Cascader::new(Signal::new("main"), tree()).focusable(focusable).into());
  both_ways(move |ctx, focusable| {
    Cascader::new(Signal::new("main"), tree())
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(move |_, focusable| TreeSelect::new(Signal::new("main"), tree()).focusable(focusable).into());
  both_ways(move |ctx, focusable| {
    TreeSelect::new(Signal::new("main"), tree())
      .focusable(focusable)
      .mount(ctx)
  });
}

#[test]
fn the_files_the_media_and_the_rest() {
  both_ways(|_, focusable| FileUpload::new(Signal::new(Vec::new())).focusable(focusable).into());
  both_ways(|ctx, focusable| FileUpload::new(Signal::new(Vec::new())).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| DropZone::new().focusable(focusable).into());
  both_ways(|ctx, focusable| DropZone::new().focusable(focusable).mount(ctx));
  both_ways(|_, focusable| {
    SignaturePad::new(Signal::new(Signature::default()))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    SignaturePad::new(Signal::new(Signature::default()))
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| SeekBar::new(Signal::new(100.0), 250.0).focusable(focusable).into());
  both_ways(|ctx, focusable| SeekBar::new(Signal::new(100.0), 250.0).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| MediaVolume::new(Signal::new(0.5)).focusable(focusable).into());
  both_ways(|ctx, focusable| MediaVolume::new(Signal::new(0.5)).focusable(focusable).mount(ctx));
  both_ways(|_, focusable| {
    CodeBlock::new("fn main() {}")
      .language("rust")
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    CodeBlock::new("fn main() {}")
      .language("rust")
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    Collapsible::new("Done", lurq::components::Text::new("Three tasks"))
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    ExpandableTile::new("Team", lurq::components::Text::new("Plans"))
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| {
    StatCard::new("Frames per second", "144")
      .on_click(|_| {})
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    Toggletip::new("What is it?")
      .text("It is.")
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    Splitter::new()
      .pane(SplitterPane::new(lurq::components::Text::new("a")).length(120.0))
      .pane(SplitterPane::new(lurq::components::Text::new("b")))
      .focusable(focusable)
      .into()
  });
  both_ways(|ctx, focusable| {
    Splitter::new()
      .pane(SplitterPane::new(lurq::components::Text::new("a")).length(120.0))
      .pane(SplitterPane::new(lurq::components::Text::new("b")))
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| {
    // A scroll area with a label is a region Tab stops at.
    ScrollArea::new()
      .height(60.0)
      .label("Log")
      .child(lurq::components::Rect::new(100.0, 400.0))
      .focusable(focusable)
      .into()
  });
}

#[test]
fn what_the_app_put_in_a_container_keeps_its_focus() {
  keeps_the_apps(|_| Collapsible::new("Done", inner()).open(true).focusable(false).into());
  keeps_the_apps(|_| ExpandableTile::new("Team", inner()).open(true).focusable(false).into());
  keeps_the_apps(|_| Reveal::new(true, inner()).focusable(false).into());
  keeps_the_apps(|_| {
    Splitter::new()
      .pane(SplitterPane::new(inner()).length(120.0))
      .pane(SplitterPane::new(lurq::components::Text::new("b")))
      .focusable(false)
      .into()
  });
  keeps_the_apps(|_| ScrollArea::new().height(60.0).child(inner()).focusable(false).into());
}

#[test]
fn the_players() {
  both_ways(|_, focusable| {
    MediaTime::new(84.0, Some(250.0))
      .on_click(|_| {})
      .focusable(focusable)
      .into()
  });
  both_ways(|_, focusable| AudioPlayer::new(Signal::new(0.0), 250.0).focusable(focusable).into());
  both_ways(|ctx, focusable| {
    AudioPlayer::new(Signal::new(0.0), 250.0)
      .focusable(focusable)
      .mount(ctx)
  });
  let tracks = || [AudioQueueItem::new("Night Drive"), AudioQueueItem::new("Paper Boats")];
  both_ways(move |_, focusable| {
    AudioQueue::new(Signal::new(Some(0)), tracks())
      .focusable(focusable)
      .into()
  });
  both_ways(move |ctx, focusable| {
    AudioQueue::new(Signal::new(Some(0)), tracks())
      .focusable(focusable)
      .mount(ctx)
  });
  both_ways(|_, focusable| VideoPlayer::new().width(320.0).focusable(focusable).into());
  both_ways(|ctx, focusable| VideoPlayer::new().width(320.0).focusable(focusable).mount(ctx));
}
