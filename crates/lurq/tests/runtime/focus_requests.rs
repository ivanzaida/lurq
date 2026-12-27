//! A focus asked for together with what it goes to: in the page, in a popup and in a dialog, whose content is in the
//! tree only once the pass has built the layer again.

use lurq::{
  app::{
    ctx::Modal,
    events::{EditCommand, KeyboardEvent, MouseButton, MouseEvent},
  },
  components::{Button, Column, Popup, Row, TextInput},
  core::{ElementRef, Signal},
  node::{Element, FocusGroup},
};

use crate::support::window::Window;

/// What holds the content of a test: the page itself, a popup or a dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Holder {
  Page,
  Popup,
  Dialog,
}

const HOLDERS: [Holder; 3] = [Holder::Page, Holder::Popup, Holder::Dialog];

fn held(holder: Holder, anchor: &ElementRef, content: Element) -> Element {
  let begins = Row::new().ref_element(anchor.clone()).width(50.0).height(20.0);
  let page = Column::new().child(begins);
  match holder {
    Holder::Page => page.child(content),
    Holder::Popup => page.child(Popup::new(anchor.clone(), content)),
    Holder::Dialog => page.child(Modal::new(content)),
  }
  .into()
}

#[test]
fn ctx_focus_goes_to_the_page_that_takes_the_place_of_another() {
  for holder in HOLDERS {
    let page = Signal::new(0);
    let now = page.clone();
    let (anchor, content) = (ElementRef::new(), ElementRef::new());
    let mut window = Window::of(400, 400, move |ctx| {
      let page = now.get();
      if page == 1 {
        ctx.focus(&content);
      }
      let go = Button::new("Go").id(format!("go-{page}")).tab_index(0);
      let go = Row::new()
        .key(format!("page-{page}"))
        .ref_element(content.clone())
        .child(go);
      held(holder, &anchor, go.into())
    });
    window.click("go-0");
    assert_eq!(window.focus().as_deref(), Some("go-0"), "{holder:?}");
    page.set(1);
    window.turn();
    assert_eq!(window.focus().as_deref(), Some("go-1"), "{holder:?}");
  }
}

#[test]
fn a_key_moves_the_focus_to_an_element_it_brings() {
  for holder in HOLDERS {
    let month = Signal::new(0);
    let now = month.clone();
    let anchor = ElementRef::new();
    let mut window = Window::of(400, 400, move |_| {
      let month = now.get();
      let days = (1..4).map(|day| {
        let day = format!("day-{month}-{day}");
        Button::new(&day).id(day.as_str()).key(day.as_str()).tab_index(0)
      });
      let next = now.clone();
      let days = Column::new()
        .focus_group(FocusGroup::vertical())
        .on_key_down(move |event: KeyboardEvent| {
          if event.key == "PageDown" {
            next.set(1);
            event.focus_key("day-1-2");
          }
        })
        .with_children(days.collect::<Vec<_>>());
      held(holder, &anchor, days.into())
    });
    window.click("day-0-1");
    window.key("PageDown");
    assert_eq!(window.focus().as_deref(), Some("day-1-2"), "{holder:?}");
  }
}

#[test]
fn ctx_focus_goes_to_a_field_that_becomes_enabled_with_it() {
  for holder in HOLDERS {
    let enabled = Signal::new(false);
    let now = enabled.clone();
    let (anchor, field) = (ElementRef::new(), ElementRef::new());
    let value = Signal::new(String::new());
    let mut window = Window::of(400, 400, move |ctx| {
      let enabled = now.get();
      if enabled {
        ctx.focus(&field);
      }
      let input = TextInput::new(value.clone())
        .id("field")
        .ref_element(field.clone())
        .disabled(!enabled)
        .width(100.0)
        .height(30.0);
      held(holder, &anchor, input.into())
    });
    assert_eq!(window.focus(), None, "{holder:?}");
    enabled.set(true);
    window.turn();
    assert_eq!(window.focus().as_deref(), Some("field"), "{holder:?}");
  }
}

/// A menu's item gives the focus back to the field and asks for a command of editing on it, as `ui::Menu` does.
#[test]
fn a_command_asked_for_with_the_focus_runs_where_the_focus_goes() {
  for holder in HOLDERS {
    let (presses, value) = (Signal::new(0), Signal::new("hello".to_owned()));
    let (now, text) = (presses.clone(), value.clone());
    let (anchor, field) = (ElementRef::new(), ElementRef::new());
    let mut window = Window::of(400, 400, move |ctx| {
      // Read, so that a press builds the layer anew.
      now.get();
      let (focus, edits, press, to) = (ctx.focus_handle(), ctx.window(), now.clone(), field.clone());
      let input = TextInput::new(text.clone())
        .id("field")
        .ref_element(field.clone())
        .width(100.0)
        .height(30.0);
      let all = Button::new("Select all").id("all").on_click(move |_: MouseEvent| {
        press.update(|presses| *presses += 1);
        focus.focus(&to);
        edits.edit(EditCommand::SelectAll);
      });
      held(holder, &anchor, Column::new().child(input).child(all).into())
    });
    let (x, y) = window.middle("all");
    window.tree.mouse_down(x, y, MouseButton::Left);
    window.tree.mouse_up(x, y, MouseButton::Left);
    assert_eq!(window.focus().as_deref(), Some("field"), "{holder:?}");
    window.tree.keyboard_insert("X");
    assert_eq!(value.get_untracked(), "X", "{holder:?}: all of the field was selected");
  }
}

#[test]
fn ctx_focus_on_a_container_goes_to_the_first_control_that_can_take_it() {
  let off = |inert: bool| {
    let off = Button::new("Off").id("off").tab_index(0);
    if inert { off.inert(true) } else { off.disabled(true) }
  };
  for inert in [false, true] {
    let mut window = Window::of(400, 100, move |ctx| {
      let row = ElementRef::new();
      ctx.focus(&row);
      let within = Row::new().child(off(inert)).child(
        Row::new()
          .disabled(true)
          .child(Button::new("In a disabled row").id("off-too").tab_index(0)),
      );
      Row::new()
        .ref_element(row)
        .child(within)
        .child(Button::new("On").id("on").tab_index(0))
        .into()
    });
    window.turn();
    assert_eq!(window.focus().as_deref(), Some("on"), "inert: {inert}");
  }
}

#[test]
fn ctx_focus_on_a_container_with_no_control_that_can_take_it_leaves_the_focus() {
  let asks = Signal::new(false);
  let now = asks.clone();
  let mut window = Window::of(400, 100, move |ctx| {
    let row = ctx.element_ref();
    if now.get() {
      ctx.focus(&row);
    }
    let off = Button::new("Off").id("off").tab_index(0).disabled(true);
    Column::new()
      .child(Button::new("Has it").id("has-it").tab_index(0))
      .child(Row::new().ref_element(row).child(off))
      .into()
  });
  window.click("has-it");
  asks.set(true);
  window.turn();
  assert_eq!(window.focus().as_deref(), Some("has-it"));
}
