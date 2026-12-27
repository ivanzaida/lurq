//! A selection that runs from one document into the next: a reply of a chat into the one after it.

use lurq::components::{Column, Markdown, MarkdownProps, Row};

use crate::support::window::Window;

fn two_replies() -> Window {
  Window::of(400, 500, |ctx| {
    let reply = |words: &str, code: &str| {
      let source = format!("{words}\n\n```\n{code}\n```\n\nafter {code}\n");
      MarkdownProps::new(source).selectable(true).width(300.0)
    };
    let one = ctx.mount_keyed::<Markdown>("one", reply("First words", "code of one"));
    let two = ctx.mount_keyed::<Markdown>("two", reply("Last words", "code of two"));
    Column::new()
      .child(Row::new().id("one").child(one))
      .child(Row::new().id("two").child(two))
      .into()
  })
}

#[test]
fn the_code_of_a_document_that_is_selected_through_is_copied_once() {
  let mut window = two_replies();
  let (one, two) = (window.bounds("one"), window.bounds("two"));
  window.drag((one.x + 1.0, one.y + 5.0), (two.x + 60.0, two.y + 8.0));
  let copied = window.tree.selected_text().unwrap();
  assert!(
    copied.starts_with("First words\n") && copied.contains("\nafter code of one\nLast"),
    "{copied:?}"
  );
  assert_eq!(
    copied.matches("code of one").count(),
    2,
    "the block and the words after it: {copied:?}"
  );
}
