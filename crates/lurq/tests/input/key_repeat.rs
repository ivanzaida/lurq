//! A key the system repeats while it is held is told apart from the press it began with (#451).

use std::sync::{Arc, Mutex};

use lurq::{
  app::{App, Tree, events::KeyboardEvent},
  components::{Button, Column, Row},
};

use crate::support::TestSurface;

#[test]
fn a_repeat_of_a_held_key_says_so() {
  let told = Arc::new(Mutex::new(Vec::new()));
  let (down, up) = (told.clone(), told.clone());
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.set_root(
    Row::new()
      .size(100.0, 20.0)
      .on_key_down(move |event: KeyboardEvent| down.lock().unwrap().push(("down", event.repeat)))
      .on_key_up(move |event: KeyboardEvent| up.lock().unwrap().push(("up", event.repeat))),
  );
  tree.pass(&mut app, &TestSurface);

  let key = || ("s".to_owned(), "KeyS".to_owned());
  let (name, code) = key();
  tree.key_down_with_meta(name, code, false, true, false, false);
  for _ in 0..2 {
    let (name, code) = key();
    tree.key_repeat(name, code, false, true, false, false);
  }
  let (name, code) = key();
  tree.key_up_with_meta(name, code, false, true, false, false);

  assert_eq!(
    *told.lock().unwrap(),
    [("down", false), ("down", true), ("down", true), ("up", false)]
  );
}

#[test]
fn a_repeat_does_what_the_key_does() {
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.set_root((0..4).fold(Column::new(), |column, n| {
    column.child(Button::new(&n.to_string()).id(format!("button-{n}")).tab_index(0))
  }));
  tree.pass(&mut app, &TestSurface);

  tree.key_down("Tab".to_owned(), "Tab".to_owned(), false, false, false);
  tree.key_repeat("Tab".to_owned(), "Tab".to_owned(), false, false, false, false);
  tree.key_repeat("Tab".to_owned(), "Tab".to_owned(), false, false, false, false);
  assert_eq!(
    tree
      .focused_element()
      .and_then(|element| element.id().map(str::to_owned)),
    Some("button-2".to_owned())
  );
}
