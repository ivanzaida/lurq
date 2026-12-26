//! Issues #498 to #502: what has the focus after a menu opens over a hover card, after Enter with a modifier, after a
//! press of another button and after a press that turns a tooltip off; and a press that a title bar's content watches.

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::events::{MouseButton, MouseEvent},
  components::{Button, ChromeTitleBar, Column, Popup, Row, TextInput, WindowChrome},
  core::{ElementRef, Signal},
  node::Element,
  ui::{HoverCard, Tooltip},
};

use super::stage::Stage;

fn focus(stage: &Stage) -> Option<String> {
  stage.tree.focused_element()?.id().map(str::to_owned)
}

fn turn(stage: &mut Stage) {
  for _ in 0..3 {
    stage.tree.pass_headless(&mut stage.app);
  }
}

fn key(stage: &mut Stage, key: &str) {
  stage.tree.key_down(key.into(), key.into(), false, false, false);
  stage.tree.key_up(key.into(), key.into(), false, false, false);
  turn(stage);
}

/// A row with a hover card, a field before it, and a popup on the row that takes the focus.
fn row_with_card(open: &Signal<bool>) -> Stage {
  let (open, row) = (open.clone(), ElementRef::new());
  Stage::new(move |ctx| {
    let own = Button::new("Row").id("row").tab_index(0).ref_element(row.clone());
    let own = HoverCard::new().description("All of a long name").mount(ctx, own);
    let go = Button::new("Go").id("go").tab_index(0);
    let menu = Popup::new(row.clone(), go).takes_focus(true).open_when(open.get());
    Column::new().child(own).child(menu).into()
  })
}

#[test]
fn a_popup_takes_the_focus_while_a_hover_card_is_open_on_its_anchor() {
  let open = Signal::new(false);
  let mut stage = row_with_card(&open);
  key(&mut stage, "Tab");
  assert_eq!(focus(&stage).as_deref(), Some("row"));

  for _ in 0..2 {
    open.set(true);
    turn(&mut stage);
    assert_eq!(focus(&stage).as_deref(), Some("go"), "the focus goes into it");

    open.set(false);
    turn(&mut stage);
    assert_eq!(focus(&stage).as_deref(), Some("row"), "and back as it closes");
  }
}

fn field(single_line: bool) -> (Signal<String>, Stage) {
  let text = Signal::new("harbour".to_owned());
  let shown = text.clone();
  let stage = Stage::new(move |_| {
    let field = TextInput::new(shown.clone()).id("field").width(200.0).height(30.0);
    let field = if single_line { field.single_line() } else { field };
    Column::new()
      .child(field)
      .child(Button::new("Other").id("other").size(100.0, 30.0))
      .into()
  });
  (text, stage)
}

#[test]
fn enter_with_a_modifier_leaves_the_focus_in_a_field_of_one_line() {
  // Shift, Ctrl, Alt, as `key_down` takes them.
  for (shift, ctrl, alt) in [(true, false, false), (false, true, false), (false, false, true)] {
    let (text, mut stage) = field(true);
    stage.tree.mouse_down(40.0, 15.0, MouseButton::Left);
    stage.tree.mouse_up(40.0, 15.0, MouseButton::Left);
    stage.tree.key_down("Enter".into(), "Enter".into(), shift, ctrl, alt);
    turn(&mut stage);
    assert_eq!(focus(&stage).as_deref(), Some("field"));
    assert_eq!(text.get_untracked(), "harbour", "and writes nothing");
  }
}

#[test]
fn enter_alone_still_leaves_a_field_of_one_line() {
  let (_, mut stage) = field(true);
  stage.tree.mouse_down(40.0, 15.0, MouseButton::Left);
  stage.tree.mouse_up(40.0, 15.0, MouseButton::Left);
  key(&mut stage, "Enter");
  assert_eq!(focus(&stage), None);
}

#[test]
fn a_press_of_any_button_focuses_a_field() {
  for button in [MouseButton::Right, MouseButton::Middle] {
    for single_line in [true, false] {
      let (_, mut stage) = field(single_line);
      stage.tree.mouse_down(40.0, 15.0, button);
      stage.tree.mouse_up(40.0, 15.0, button);
      turn(&mut stage);
      assert_eq!(focus(&stage).as_deref(), Some("field"), "{button:?}");
    }
  }
}

#[test]
fn a_press_of_the_right_button_keeps_what_is_selected() {
  let (text, mut stage) = field(true);
  stage.tree.mouse_down(40.0, 15.0, MouseButton::Left);
  stage.tree.mouse_up(40.0, 15.0, MouseButton::Left);
  stage.tree.key_down("a".into(), "KeyA".into(), false, true, false);
  turn(&mut stage);
  stage.tree.mouse_down(10.0, 15.0, MouseButton::Right);
  stage.tree.mouse_up(10.0, 15.0, MouseButton::Right);
  stage.tree.keyboard_insert("x");
  assert_eq!(text.get_untracked(), "x");
}

/// A field that turns off what hangs from it as it gets the focus, pressed before its first letter.
fn typed_after_a_press(
  hang: impl Fn(&mut lurq::app::ctx::Ctx, bool, TextInput) -> Element + Send + Sync + 'static,
) -> String {
  let (text, is_in) = (Signal::new("harbour".to_owned()), Signal::new(false));
  let shown = text.clone();
  let mut stage = Stage::new(move |ctx| {
    let comes = is_in.clone();
    let field = TextInput::new(shown.clone()).id("field").width(200.0).height(30.0);
    let field = field.on_focus(move || comes.set(true));
    let off = is_in.get();
    hang(ctx, off, field)
  });
  stage.tree.mouse_move(1.0, 15.0);
  stage.tree.mouse_down(1.0, 15.0, MouseButton::Left);
  turn(&mut stage);
  stage.tree.keyboard_insert("!");
  text.get_untracked()
}

#[test]
fn a_press_that_turns_off_the_tooltip_of_a_field_puts_the_caret() {
  let typed = typed_after_a_press(|ctx, off, field| Tooltip::new("Where to").disabled(off).mount(ctx, field));
  assert_eq!(typed, "!harbour");
}

#[test]
fn a_press_that_turns_off_the_hover_card_of_a_field_puts_the_caret() {
  let typed =
    typed_after_a_press(|ctx, off, field| HoverCard::new().description("Where to").disabled(off).mount(ctx, field));
  assert_eq!(typed, "!harbour");
}

/// How often the window was asked to move by a press on `held` in its title bar.
fn asked_by_a_press(held: impl Fn(Row) -> Row + Send + Sync + 'static) -> usize {
  let mut stage = Stage::new(move |ctx| {
    let held = held(Row::new().width(300.0).height(20.0));
    WindowChrome::new()
      .title_bar(ChromeTitleBar::new().leading(held))
      .content(Column::new())
      .mount(ctx)
  });
  let asked = Arc::new(AtomicUsize::new(0));
  let count = asked.clone();
  stage.tree.set_canvas_waker(move || {
    count.fetch_add(1, Ordering::Relaxed);
  });
  stage.tree.mouse_down(200.0, 10.0, MouseButton::Left);
  asked.load(Ordering::Relaxed)
}

#[test]
fn a_press_that_is_only_watched_drags_the_window() {
  let heard = Arc::new(AtomicUsize::new(0));
  let count = heard.clone();
  let asked = asked_by_a_press(move |held| {
    let count = count.clone();
    held.on_mouse_down_passive(move |_: MouseEvent| {
      count.fetch_add(1, Ordering::Relaxed);
    })
  });
  assert_eq!((heard.load(Ordering::Relaxed), asked), (1, 1));
}

#[test]
fn a_press_that_something_beside_a_watcher_hears_is_its_own() {
  let asked = asked_by_a_press(|held| {
    held
      .on_mouse_down_passive(|_: MouseEvent| {})
      .on_mouse_down(|_: MouseEvent| {})
  });
  assert_eq!(asked, 0);
}
