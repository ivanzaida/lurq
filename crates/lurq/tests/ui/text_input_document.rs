//! A text input that is a document: read, with no focus and no caret, and where it is selectable one of the
//! selectable texts of the page.

use lurq::{
  app::events::MouseButton,
  components::{Column, ParagraphKind, ParagraphStyles, Text, TextInput},
  core::Signal,
  layout::text_style::TextStyle,
};

use super::stage::Stage;

fn type_of() -> TextStyle {
  TextStyle {
    font_size: 16.0,
    line_height: 1.5,
    ..TextStyle::default()
  }
}

/// A document of `text`, its paragraphs body text, named `id`.
fn document(id: &str, text: &str, selectable: bool) -> TextInput {
  let kinds = vec![ParagraphKind::Body; text.split('\n').count()];
  TextInput::styled(Signal::new(text.to_owned()), type_of())
    .spans(Signal::new(Vec::new()))
    .paragraphs(Signal::new(kinds), ParagraphStyles::new().gap(8.0))
    .multiline()
    .document(selectable)
    .id(id)
    .width(300.0)
}

fn stage(selectable: bool) -> Stage {
  let mut stage = Stage::first_frame_in(lurq::app::App::new(), 400.0, 300.0, move |_| {
    Column::new()
      .size(400.0, 300.0)
      .spacing(12.0)
      .child(document("first", "One two three\nfour five six", selectable))
      .child(Text::styled("between", type_of()).selectable(selectable).id("between"))
      .child(document("second", "Seven eight nine", selectable))
      .into()
  });
  stage.pass();
  stage
}

fn drag(stage: &mut Stage, from: (f32, f32), to: (f32, f32)) {
  stage.tree.mouse_move(from.0, from.1);
  stage.tree.mouse_down(from.0, from.1, MouseButton::Left);
  stage.pass();
  stage.tree.mouse_move(to.0, to.1);
  stage.pass();
  stage.tree.mouse_up(to.0, to.1, MouseButton::Left);
  stage.pass();
}

#[test]
fn a_press_on_a_document_takes_no_focus_and_places_no_caret() {
  let mut stage = stage(false);
  let (x, y, ..) = stage.bounds("first");
  stage.tree.mouse_move(x + 20.0, y + 10.0);
  stage.tree.mouse_down(x + 20.0, y + 10.0, MouseButton::Left);
  stage.tree.mouse_up(x + 20.0, y + 10.0, MouseButton::Left);
  stage.pass();
  assert!(stage.tree.focused_element().is_none(), "a document is not focused");
  // Not selectable, a drag over it selects nothing.
  drag(&mut stage, (x + 2.0, y + 10.0), (x + 120.0, y + 10.0));
  assert_eq!(stage.tree.selected_text(), None);
}

#[test]
fn a_drag_selects_through_documents_and_the_text_between_them() {
  let mut stage = stage(true);
  let (x, y, ..) = stage.bounds("first");
  let (to_x, to_y, _, height) = stage.bounds("second");
  // From the start of the first document's second paragraph to the middle of the second document.
  drag(
    &mut stage,
    (x + 1.0, y + 24.0 + 8.0 + 12.0),
    (to_x + 200.0, to_y + height / 2.0),
  );
  let selected = stage.tree.selected_text().expect("a selection");
  assert!(selected.starts_with("four five six\nbetween\nSeven"), "{selected:?}");
  assert!(
    stage.tree.focused_element().is_none(),
    "selecting a document does not focus it"
  );
  // A drag inside one document selects in it alone, and takes the selection of the others away.
  drag(&mut stage, (x + 1.0, y + 10.0), (x + 299.0, y + 10.0));
  assert_eq!(stage.tree.selected_text().as_deref(), Some("One two three"));
  // A press on nothing takes it away.
  stage.tree.mouse_move(380.0, 280.0);
  stage.tree.mouse_down(380.0, 280.0, MouseButton::Left);
  stage.tree.mouse_up(380.0, 280.0, MouseButton::Left);
  stage.pass();
  assert_eq!(stage.tree.selected_text(), None);
}
