//! What the components let a person drag is dragged beside a selectable text as well, which a press near it would
//! otherwise select (#547). A splitter's divider is in `splitter.rs`.

use std::sync::{Arc, Mutex};

use lurq::{
  app::{ctx::Ctx, events::MouseButton},
  components::{Column, Row, Spacer, Stack, Text, ZoomScroll, ZoomScrollProps},
  core::Signal,
  layout::layout_kind::ScrollState,
  node::{Element, color::Color},
  ui::{
    AngleSlider, Carousel, CellRange, ColorPicker, ColumnLayout, DataGrid, DockLayout, DockNode, DockPanel, DockState,
    DocumentTab, DocumentTabs, DropPosition, FloatingPanel, PanelSize, Property, PropertyCategory, PropertyGrid,
    SelectionMarquee, SortableItem, SortableList, Table, TableColumn, TreeItem, TreeView, WindowTab, WindowTabs,
  },
};

use super::stage::Stage;

/// What the app was told, in order.
type Told = Arc<Mutex<Vec<String>>>;

fn said(told: &Told) -> Vec<String> {
  told.lock().unwrap().clone()
}

/// A window of 900 by 400 with `what` in 700 of it, and after it a selectable text as high as the window.
fn beside_a_text(what: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) -> Stage {
  let mut stage = Stage::first_frame(900.0, 400.0, move |ctx| {
    Row::new()
      .size(900.0, 400.0)
      .child(Column::new().size(700.0, 400.0).child(what(ctx)))
      .child(Text::new(&["Ferry"; 30].join("\n")).selectable(true))
      .into()
  });
  stage.pass();
  stage
}

/// A press at `from`, a move of `by` in small steps and the release, which select nothing.
fn drag(stage: &mut Stage, from: (f32, f32), by: (f32, f32)) {
  let (x, y) = from;
  stage.tree.mouse_move(x, y);
  stage.tree.mouse_down(x, y, MouseButton::Left);
  for step in 1..=8 {
    let share = step as f32 / 8.0;
    stage.tree.mouse_move(x + by.0 * share, y + by.1 * share);
    stage.pass();
  }
  stage.tree.mouse_up(x + by.0, y + by.1, MouseButton::Left);
  stage.pass();
  assert_eq!(stage.tree.selected_text(), None, "the text beside it is left alone");
}

fn drag_from_middle(stage: &mut Stage, id: &str, by: (f32, f32)) {
  let from = stage.center(id);
  drag(stage, from, by);
}

#[derive(Clone, Debug, PartialEq, lurq::DevtoolsInspectable)]
struct File {
  name: String,
  size: String,
}

fn files() -> Vec<File> {
  [("blur.rs", "12 KB"), ("canvas.rs", "48 KB"), ("theme.rs", "9 KB")]
    .into_iter()
    .map(|(name, size)| File {
      name: name.to_owned(),
      size: size.to_owned(),
    })
    .collect()
}

fn columns() -> Vec<TableColumn<File>> {
  vec![
    TableColumn::new("name", "Name").text(|file: &File| file.name.clone()),
    TableColumn::new("size", "Size")
      .width(120.0)
      .text(|file: &File| file.size.clone()),
    TableColumn::new("again", "Again")
      .width(120.0)
      .text(|file: &File| file.size.clone()),
  ]
}

#[test]
fn a_tables_column_is_made_wider() {
  let told = Told::default();
  let heard = told.clone();
  let mut stage = beside_a_text(move |ctx| {
    let heard = heard.clone();
    Table::new(columns(), files())
      .row_key(|file: &File| file.name.clone())
      .id("table")
      .resizable(true)
      .on_column_resize_end(move |id, width| heard.lock().unwrap().push(format!("{id} {}", width.round())))
      .mount(ctx)
  });
  // The edge of a column is in the room after it, 8 before where the next one starts.
  let next = stage.text_quad("Again").expect("the last header").x;
  let (_, y, ..) = stage.bounds("table");
  drag(&mut stage, (next - 8.0, y + 20.0), (40.0, 0.0));
  assert_eq!(said(&told), ["size 160"]);
}

#[test]
fn a_grids_cells_are_selected() {
  let range: Signal<Option<CellRange<String>>> = Signal::new(None);
  let selected = range.clone();
  let mut stage = beside_a_text(move |ctx| {
    DataGrid::new(columns(), files())
      .row_key(|file: &File| file.name.clone())
      .id("grid")
      .cell_selection(selected.clone())
      .mount(ctx)
  });
  let (from, to) = (stage.center("grid-cell-0-0"), stage.center("grid-cell-1-1"));
  drag(&mut stage, from, (to.0 - from.0, to.1 - from.1));
  let range = range.get().expect("the cells dragged over");
  assert_eq!((range.rows.len(), range.columns.len()), (2, 2));
}

#[test]
fn a_grids_header_goes_to_another_place() {
  let layout = Signal::new(ColumnLayout::default());
  let arranged = layout.clone();
  let mut stage = beside_a_text(move |ctx| {
    DataGrid::new(columns(), files())
      .row_key(|file: &File| file.name.clone())
      .id("grid")
      .column_layout(arranged.clone())
      .mount(ctx)
  });
  let from = stage.center("grid-header-name");
  let (x, _, width, _) = stage.bounds("grid-cell-0-1");
  drag(&mut stage, from, (x + width * 0.75 - from.0, 0.0));
  let order: Vec<String> = layout.get().columns.iter().map(|place| place.id.to_string()).collect();
  assert_eq!(order, ["size", "name", "again"]);
}

#[test]
fn a_row_of_a_sortable_list_goes_to_another_place() {
  let told = Told::default();
  let heard = told.clone();
  let mut stage = beside_a_text(move |_| {
    let heard = heard.clone();
    SortableList::new(["Buttons", "Inputs", "Tabs"].map(|name| SortableItem::new(name, name).id(name)))
      .on_reorder(move |from, to| heard.lock().unwrap().push(format!("{from} {to}")))
      .into()
  });
  drag_from_middle(&mut stage, "Tabs", (0.0, -45.0));
  assert_eq!(said(&told), ["2 1"]);
}

#[test]
fn a_row_of_a_tree_goes_to_another_place() {
  let told = Told::default();
  let heard = told.clone();
  let mut stage = beside_a_text(move |_| {
    let heard = heard.clone();
    TreeView::new(
      Signal::new(None),
      ["blur.rs", "canvas.rs", "theme.rs"].map(|name| TreeItem::file(name, name).id(name)),
    )
    .on_move(move |file, target, position| {
      let before = position == DropPosition::Before;
      heard.lock().unwrap().push(format!("{file} {target} before: {before}"));
    })
    .into()
  });
  let from = stage.center("theme.rs");
  let (_, top, ..) = stage.bounds("blur.rs");
  drag(&mut stage, from, (0.0, top + 2.0 - from.1));
  assert_eq!(said(&told), ["theme.rs blur.rs before: true"]);
}

/// Drags the tab "a" past the middle of the tab "c".
fn drag_past_the_last(stage: &mut Stage) {
  let from = stage.center("a");
  let (x, _, width, _) = stage.bounds("c");
  drag(stage, from, (x + width * 0.75 - from.0, 0.0));
}

#[test]
fn a_document_tab_goes_to_another_place() {
  let told = Told::default();
  let heard = told.clone();
  let mut stage = beside_a_text(move |ctx| {
    let heard = heard.clone();
    DocumentTabs::new(
      Signal::new("a"),
      ["a", "b", "c"].map(|name| DocumentTab::new(name, name).id(name)),
    )
    .on_reorder(move |from, to| heard.lock().unwrap().push(format!("{from} {to}")))
    .mount(ctx)
  });
  drag_past_the_last(&mut stage);
  assert_eq!(said(&told), ["0 2"]);
}

#[test]
fn a_window_tab_goes_to_another_place() {
  let told = Told::default();
  let heard = told.clone();
  let mut stage = beside_a_text(move |ctx| {
    let heard = heard.clone();
    WindowTabs::new(
      Signal::new("a"),
      ["a", "b", "c"].map(|name| WindowTab::new(name, name).id(name)),
    )
    .on_reorder(move |from, to| heard.lock().unwrap().push(format!("{from} {to}")))
    .mount(ctx)
  });
  drag_past_the_last(&mut stage);
  assert_eq!(said(&told), ["0 2"]);
}

#[test]
fn a_floating_panel_is_moved_by_its_title_and_resized_by_its_corner() {
  let place = Signal::new((40.0, 30.0));
  let size: Signal<Option<PanelSize>> = Signal::new(Some((240.0, 120.0)));
  let (at, sized) = (place.clone(), size.clone());
  let mut stage = beside_a_text(move |ctx| {
    Stack::new()
      .size(700.0, 400.0)
      .child(
        FloatingPanel::new("Layers")
          .id("panel")
          .position(at.clone())
          .size(sized.clone())
          .mount(ctx),
      )
      .into()
  });
  let title = stage.text_quad("Layers").expect("the title");
  drag(&mut stage, (title.x + 4.0, title.y + 4.0), (100.0, 50.0));
  assert_eq!(place.get(), (140.0, 80.0));
  drag_from_middle(&mut stage, "panel-resize", (60.0, 40.0));
  assert_eq!(size.get(), Some((300.0, 160.0)));
}

#[test]
fn a_panel_of_a_dock_layout_goes_into_another_group() {
  let state = Signal::new(DockState::new(DockNode::row([
    DockNode::group(["one", "two"]),
    DockNode::group(["three"]),
  ])));
  let shown = state.clone();
  let mut stage = beside_a_text(move |ctx| {
    let panels = ["one", "two", "three"].map(|name| DockPanel::new(name, name).child(Text::new("")));
    DockLayout::new(shown.clone(), panels).id("dock").mount(ctx)
  });
  stage.pass();
  let from = stage.center("dock-tab-two");
  let (x, y, width, height) = stage.bounds("dock-group-three");
  let middle = (x + width / 2.0, y + 30.0 + (height - 30.0) / 2.0);
  drag(&mut stage, from, (middle.0 - from.0, middle.1 - from.1));
  let state = state.get();
  let group = state.group_of("two").expect("its group");
  assert!(group.panels.iter().any(|panel| *panel == *"three"), "{group:?}");
}

#[test]
fn the_divider_of_a_property_grid_moves_its_editors() {
  let mut stage = beside_a_text(move |ctx| {
    PropertyGrid::new()
      .id("grid")
      .category(PropertyCategory::new("Layout").property(Property::number("Gap", Signal::new(1.0))))
      .mount(ctx)
  });
  let (before, ..) = stage.bounds("grid-Gap-editor");
  drag_from_middle(&mut stage, "grid-divider", (24.0, 0.0));
  assert_eq!(stage.bounds("grid-Gap-editor").0, before + 24.0);
}

#[test]
fn a_marquee_is_drawn_over_its_surface() {
  let told = Told::default();
  let heard = told.clone();
  let mut stage = beside_a_text(move |ctx| {
    let heard = heard.clone();
    SelectionMarquee::new(Stack::new().size(230.0, 120.0))
      .on_change_end(move |marquee| {
        heard
          .lock()
          .unwrap()
          .push(format!("{}x{}", marquee.width, marquee.height))
      })
      .mount(ctx)
  });
  drag(&mut stage, (20.0, 20.0), (80.0, 40.0));
  assert_eq!(said(&told), ["80x40"]);
}

#[test]
fn a_dial_is_turned() {
  let angle = Signal::new(45.0);
  let turned = angle.clone();
  let mut stage = beside_a_text(move |_| AngleSlider::new(turned.clone()).id("dial").into());
  // From the top of the dial to its right.
  let (x, y) = stage.center("dial");
  drag(&mut stage, (x, y - 24.0), (24.0, 24.0));
  assert_eq!(angle.get(), 90.0);
}

#[test]
fn a_color_is_picked_in_the_area() {
  let color = Signal::new(Color::from_hex("#2563EB"));
  let picked = color.clone();
  let mut stage = beside_a_text(move |_| ColorPicker::new(picked.clone()).id("picker").into());
  // To the area's top right corner: all of the saturation and of the brightness.
  let (x, y, width, height) = stage.bounds("picker-area");
  drag(
    &mut stage,
    (x + width / 2.0, y + height / 2.0),
    (width / 2.0 + 4.0, -height / 2.0 - 4.0),
  );
  let hsv = color.get().to_hsv();
  assert!(hsv.s > 0.99 && hsv.v > 0.99, "{hsv:?}");
}

#[test]
fn a_carousel_turns_to_the_next_slide() {
  let index = Signal::new(0);
  let shown = index.clone();
  let mut stage = beside_a_text(move |_| {
    let slides = (0..3).map(|_| Column::new().height(140.0));
    Carousel::new(slides)
      .index(shown.clone())
      .width(336.0)
      .id("carousel")
      .into()
  });
  drag_from_middle(&mut stage, "carousel-viewport", (-90.0, 0.0));
  assert_eq!(index.get(), 1);
}

#[test]
fn zoomed_content_is_carried() {
  let scroll = ScrollState::new();
  let scrolled = scroll.clone();
  let mut stage = beside_a_text(move |ctx| {
    let zoomed = ZoomScroll::mount(
      ctx,
      ZoomScrollProps::new(400.0, 400.0)
        .drag_pan(true)
        .scroll(scrolled.clone()),
      Spacer::new().width(400.0).height(400.0),
    );
    Stack::new().id("zoomed").size(200.0, 100.0).child(zoomed).into()
  });
  drag_from_middle(&mut stage, "zoomed", (-40.0, -30.0));
  assert_eq!((scroll.scroll_x(), scroll.scroll_y()), (40.0, 30.0));
}

#[cfg(feature = "canvas")]
#[test]
fn a_stroke_is_drawn_on_a_signature_pad() {
  let signature = Signal::new(lurq::ui::Signature::default());
  let signed = signature.clone();
  let mut stage = beside_a_text(move |_| lurq::ui::SignaturePad::new(signed.clone()).id("pad").into());
  drag_from_middle(&mut stage, "pad", (60.0, 10.0));
  let strokes = signature.get().strokes;
  assert_eq!(strokes.len(), 1);
  assert!(strokes[0].points.len() > 2, "{strokes:?}");
}
