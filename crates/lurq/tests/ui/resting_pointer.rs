//! A list whose keys a field reads (a menu that keeps the focus, the command palette, mentions, the offers of an
//! editor's link trigger) under a pointer that holds still: a row that comes to lie under it is neither marked nor
//! lit, and Enter takes the row the keys are on. A pointer that moves marks (#495).

use std::sync::{Arc, Mutex};

use lurq::{
  app::theme::{PaletteColor, ThemePalette},
  components::{Column, RichText, TextInput},
  core::{ElementRef, Signal},
  layout::quad::QuadContent,
  node::Element,
  ui::{
    CommandItem, CommandPalette, LinkOffer, LinkTrigger, Mention, Mentions, MentionsController, Menu, MenuItem,
    MenuKeys, RichTextController, RichTextEditor,
  },
};

use super::stage::Stage;

type Log = Arc<Mutex<Vec<String>>>;

fn said(log: &Log) -> Vec<String> {
  log.lock().unwrap().clone()
}

fn tells(log: &Log, name: &str) -> impl Fn() + Send + Sync + 'static {
  let (log, name) = (log.clone(), name.to_owned());
  move || log.lock().unwrap().push(name.clone())
}

/// The texts among `rows` that stand on the highlight.
fn lit(stage: &Stage, rows: &[&'static str]) -> Vec<&'static str> {
  let highlight = ThemePalette::light().get(PaletteColor::Highlight);
  let fills: Vec<_> = stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == highlight))
    .collect();
  rows
    .iter()
    .copied()
    .filter(|row| {
      stage.text_quad(row).is_some_and(|text| {
        let middle = text.y + text.height / 2.0;
        fills
          .iter()
          .any(|fill| middle >= fill.y && middle < fill.y + fill.height)
      })
    })
    .collect()
}

/// The middle of the row that says `text`.
fn at(stage: &Stage, text: &str) -> (f32, f32) {
  let quad = stage
    .text_quad(text)
    .unwrap_or_else(|| panic!("{text:?} is not painted"));
  (quad.x + quad.width / 2.0, quad.y + quad.height / 2.0)
}

fn move_to(stage: &mut Stage, (x, y): (f32, f32)) {
  stage.tree.mouse_move(x, y);
  stage.pass();
}

fn page(field: ElementRef, text: Signal<String>, menu: Menu) -> Element {
  Column::new()
    .size(400.0, 500.0)
    .padding(20.0)
    .child(TextInput::new(text).id("field").width(200.0).ref_element(field))
    .child(menu)
    .into()
}

const COMMANDS: [&str; 3] = ["new", "renew", "release"];

/// A field, and the commands that have what is typed in it under it, open while something is.
fn commands(text: &Signal<String>, log: &Log) -> Stage {
  let field = ElementRef::new();
  let keys = MenuKeys::new(field.clone());
  let (text, log) = (text.clone(), log.clone());
  let mut stage = Stage::new(move |_| {
    let typed = text.get();
    let mut menu = Menu::controlled(!typed.is_empty(), field.clone(), |_| {}).keeps_focus(&keys);
    for name in COMMANDS.into_iter().filter(|name| name.contains(&*typed)) {
      menu = menu.item(MenuItem::new(name).on_select(tells(&log, name)));
    }
    page(field.clone(), text.clone(), menu)
  });
  stage.click("field");
  stage
}

fn type_in(stage: &mut Stage, text: &str) {
  stage.tree.keyboard_insert(text);
  stage.pass();
}

#[test]
fn a_menu_that_opens_and_is_filtered_under_a_resting_pointer_keeps_its_first_match() {
  let (text, log) = (Signal::new("ne".to_owned()), Log::default());
  let mut stage = commands(&text, &log);
  let place = at(&stage, "renew");
  text.set(String::new());
  stage.pass();
  move_to(&mut stage, place);

  type_in(&mut stage, "ne");
  assert_eq!(lit(&stage, &COMMANDS), ["new"], "one item is lit, the one Enter takes");
  stage.key("Enter");
  assert_eq!(said(&log), ["new"]);

  // The pointer moves on the item it lies on, and marks it.
  move_to(&mut stage, (place.0 + 1.0, place.1));
  assert_eq!(lit(&stage, &COMMANDS), ["renew"]);
  stage.key("Enter");
  assert_eq!(said(&log), ["new", "renew"]);
}

#[test]
fn an_item_the_pointer_marked_goes_out_as_typing_or_the_keys_move_the_mark() {
  let (text, log) = (Signal::new("e".to_owned()), Log::default());
  let mut stage = commands(&text, &log);
  let place = at(&stage, "renew");
  move_to(&mut stage, place);
  assert_eq!(lit(&stage, &COMMANDS), ["renew"]);

  stage.key("ArrowUp");
  assert_eq!(
    lit(&stage, &COMMANDS),
    ["new"],
    "the item under the pointer is not lit too"
  );
  move_to(&mut stage, (place.0, place.1 + 1.0));
  assert_eq!(lit(&stage, &COMMANDS), ["renew"], "the pointer that moves marks again");

  // Another item is in the place of the one the pointer marked.
  type_in(&mut stage, "w");
  assert_eq!(text.get(), "ew");
  assert_eq!(lit(&stage, &COMMANDS), ["new"]);
  stage.key("Enter");
  assert_eq!(said(&log), ["new"]);
}

#[test]
fn the_keys_move_on_through_a_section_that_scrolls_under_a_resting_pointer() {
  const TREES: [&str; 12] = [
    "Alder", "Birch", "Cedar", "Dogwood", "Elm", "Fir", "Ginkgo", "Hazel", "Ivy", "Juniper", "Kapok", "Larch",
  ];
  let field = ElementRef::new();
  let keys = MenuKeys::new(field.clone());
  let (held, open) = (keys.clone(), Signal::new(false));
  let shown = open.clone();
  let mut stage = Stage::new(move |_| {
    let menu = Menu::new(shown.clone(), field.clone())
      .keeps_focus(&held)
      .scrolling(TREES.map(MenuItem::new), 128.0);
    page(field.clone(), Signal::new(String::new()), menu)
  });
  stage.click("field");
  open.set(true);
  stage.pass();
  let place = at(&stage, "Cedar");
  open.set(false);
  stage.pass();
  move_to(&mut stage, place);
  open.set(true);
  stage.pass();
  for row in 1..=8 {
    stage.key("ArrowDown");
    assert_eq!(keys.active(), Some(row));
    assert_eq!(lit(&stage, &TREES), [TREES[row]]);
  }
}

#[test]
fn a_submenu_opens_for_a_pointer_that_moves_onto_its_item_and_not_for_one_that_rests_there() {
  let (field, open, inner) = (ElementRef::new(), Signal::new(false), Signal::new(false));
  let keys = MenuKeys::new(field.clone());
  let (shown, more) = (open.clone(), inner.clone());
  let mut stage = Stage::new(move |_| {
    let submenu = Menu::new(more.clone(), ElementRef::new()).item(MenuItem::new("Png"));
    let menu = Menu::new(shown.clone(), field.clone())
      .keeps_focus(&keys)
      .item(MenuItem::new("Undo"))
      .item(MenuItem::new("Export").submenu(submenu));
    page(field.clone(), Signal::new(String::new()), menu)
  });
  stage.click("field");
  open.set(true);
  stage.pass();
  let place = at(&stage, "Export");
  open.set(false);
  stage.pass();
  move_to(&mut stage, place);
  open.set(true);
  stage.pass();
  assert!(!inner.get(), "nobody moved the pointer onto the item");

  move_to(&mut stage, (place.0 + 1.0, place.1));
  assert!(inner.get());
  // Closed while the pointer is on its item, it stays closed until the pointer comes onto the item again.
  inner.set(false);
  stage.pass();
  move_to(&mut stage, (place.0 + 2.0, place.1));
  assert!(!inner.get());
  let undo = at(&stage, "Undo");
  move_to(&mut stage, undo);
  move_to(&mut stage, place);
  assert!(inner.get());
}

#[test]
fn a_command_palette_under_a_resting_pointer_runs_its_first_command() {
  const ROWS: [&str; 3] = ["Open file", "Open folder", "Reopen"];
  let (open, log) = (Signal::new(true), Log::default());
  let (shown, told) = (open.clone(), log.clone());
  let mut stage = Stage::new(move |_| {
    let rows = ROWS.map(|name| CommandItem::new(name).on_select(tells(&told, name)));
    Column::new()
      .size(400.0, 300.0)
      .child(CommandPalette::new(shown.clone()).group("Files", rows))
      .into()
  });
  let place = at(&stage, "Open folder");
  open.set(false);
  stage.pass();
  move_to(&mut stage, place);
  open.set(true);
  stage.pass();
  assert_eq!(lit(&stage, &ROWS), ["Open file"], "as it opens");
  for letter in ["o", "p", "e", "n"] {
    stage.key(letter);
  }
  assert_eq!(lit(&stage, &ROWS), ["Open file"], "as it is filtered");
  move_to(&mut stage, (place.0 + 1.0, place.1));
  assert_eq!(lit(&stage, &ROWS), ["Open folder"]);
  stage.key("ArrowUp");
  stage.key("Enter");
  assert_eq!(said(&log), ["Open file"]);
}

#[test]
fn mentions_under_a_resting_pointer_put_in_the_first_offer() {
  const PEOPLE: [&str; 3] = ["Ivan", "Ivy", "Ivo"];
  let (value, mentions) = (Signal::new(String::new()), MentionsController::new());
  let bound = value.clone();
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .padding(8.0)
      .child(Mentions::new(bound.clone(), &mentions).trigger('@', Vec::from(PEOPLE.map(Mention::new))))
      .into()
  });
  stage.key("Tab");
  stage.tree.text_input_replace(0..0, "@iv");
  stage.pass();
  let place = at(&stage, "Ivy");
  stage.key("Escape");
  assert!(!stage.paints("Ivy"));
  let end = value.get().len();
  stage.tree.text_input_replace(0..end, "");
  stage.pass();
  move_to(&mut stage, place);

  stage.tree.text_input_replace(0..0, "@iv");
  stage.pass();
  assert_eq!(lit(&stage, &PEOPLE), ["Ivan"]);
  move_to(&mut stage, (place.0 + 1.0, place.1));
  assert_eq!(lit(&stage, &PEOPLE), ["Ivy"], "the pointer that moves marks");
  stage.key("ArrowUp");
  assert_eq!(lit(&stage, &PEOPLE), ["Ivan"], "and what it marked goes out");
  stage.key("Enter");
  assert_eq!(value.get(), "@Ivan ");
}

#[test]
fn the_offers_of_a_link_trigger_under_a_resting_pointer_put_in_the_first() {
  const PAGES: [&str; 3] = ["Roadmap", "Onboarding", "Releases"];
  let (value, editor) = (Signal::new(RichText::plain("")), RichTextController::new());
  let (held, handle) = (value.clone(), editor.clone());
  let mut stage = Stage::first_frame(640.0, 480.0, move |ctx| {
    let offers: Vec<_> = PAGES
      .iter()
      .map(|page| LinkOffer::new(page, &format!("/{page}")))
      .collect();
    let editor = RichTextEditor::new(held.clone())
      .id("editor")
      .controller(&handle)
      .link_trigger(LinkTrigger::new("[[", offers).wiki(true));
    Column::new().size(640.0, 480.0).child(editor.mount(ctx)).into()
  });
  stage.pass();
  stage.tree.get_element_by_id_mut("editor-content").unwrap().focus();
  stage.pass();
  let trigger = |stage: &mut Stage| {
    stage.key("[");
    stage.key("[");
  };
  trigger(&mut stage);
  let place = at(&stage, "Onboarding");
  stage.key("Backspace");
  stage.key("Backspace");
  assert!(!stage.paints("Onboarding"));
  move_to(&mut stage, place);

  trigger(&mut stage);
  assert_eq!(lit(&stage, &PAGES), ["Roadmap"]);
  move_to(&mut stage, (place.0 + 1.0, place.1));
  assert_eq!(lit(&stage, &PAGES), ["Onboarding"], "the pointer that moves marks");
  stage.key("ArrowUp");
  assert_eq!(lit(&stage, &PAGES), ["Roadmap"], "and what it marked goes out");
  stage.key("Enter");
  assert_eq!(value.get().text, "Roadmap");
}
