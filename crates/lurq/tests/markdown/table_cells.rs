//! A Markdown table cell's box: its padding sits around the cell's words,
//! whatever the column's alignment.

use lurq::{
  app::theme::{MarkdownFocusRing, ThemeMarkdown},
  components::MarkdownProps,
  layout::{quad::QuadContent, text_style::TextAlign},
  node::color::Color,
  ui::RichTextEditorPart,
};

use super::links::{mount, pass, quads, rects_of};

const CELL: &str = "#123456";

/// A box's left, top, right and bottom edges.
type Edges = [f32; 4];

/// A cell of the table a document draws: its box, and the box round the rows of its words.
#[derive(Clone, Copy, Debug)]
struct Cell {
  edges: Edges,
  words: Edges,
}

/// The cells of a table's header row, or of its body.
#[derive(Clone, Copy)]
enum Part {
  Header,
  Body,
}

/// The body cells of a table whose body cells have the background `CELL` and the padding `[4, 8]`.
fn body_cells(source: &str) -> Vec<Cell> {
  cells_of(MarkdownProps::new(source), Part::Body)
}

fn body_cells_of(props: MarkdownProps) -> Vec<Cell> {
  cells_of(props, Part::Body)
}

/// `part`'s cells: they, and only they, have the background `CELL` and the padding `[4, 8]`. A table is laid out
/// by the engine that lays the document out, which knows the box of each cell and where its words are drawn; the
/// fill of `CELL` is behind every one of them.
fn cells_of(props: MarkdownProps, part: Part) -> Vec<Cell> {
  let marked = match part {
    Part::Header => RichTextEditorPart::TableHeader,
    Part::Body => RichTextEditorPart::TableCell,
  };
  let props = props
    .part_style(marked, |s| {
      s.background(Color::from_hex(CELL)).padding_x(8.0).padding_y(4.0)
    })
    // No stripe over the fill of a cell.
    .part_style(RichTextEditorPart::TableStripe, |s| s.background(Color::from_hex(CELL)));
  let (_app, tree) = mount(props.width(600.0));
  let raw = tree.resolve_quads(tree.last_layout().expect("a layout"));
  let (origin, layout) = raw
    .iter()
    .find_map(|quad| match &quad.content {
      QuadContent::DecoratedInput { layout, .. } => Some(((quad.x, quad.y), layout.clone())),
      _ => None,
    })
    .expect("the document is drawn");
  let head = layout.cells().first().expect("a table").y;
  let cells: Vec<Cell> = layout
    .cells()
    .iter()
    .filter(|cell| (cell.y == head) == matches!(part, Part::Header))
    .map(|cell| {
      let [x, y, width, height] = layout
        .range_box(cell.range.clone())
        .expect("the cell's words are drawn");
      Cell {
        edges: [
          origin.0 + cell.x,
          origin.1 + cell.y,
          origin.0 + cell.x + cell.width,
          origin.1 + cell.y + cell.height,
        ],
        words: [origin.0 + x, origin.1 + y, origin.0 + x + width, origin.1 + y + height],
      }
    })
    .collect();
  let quads = quads(&tree);
  let fills: Vec<Edges> = rects_of(&quads, Color::from_hex(CELL))
    .into_iter()
    .map(|quad| [quad.x, quad.y, quad.x + quad.width, quad.y + quad.height])
    .collect();
  for cell in &cells {
    assert!(
      fills.iter().any(|fill| inside(cell.edges, *fill)),
      "the cell {cell:?} is on the fill of its part: {fills:?}"
    );
  }
  cells
}

fn inside(inner: Edges, outer: Edges) -> bool {
  let near = 0.01;
  inner[0] >= outer[0] - near
    && inner[1] >= outer[1] - near
    && inner[2] <= outer[2] + near
    && inner[3] <= outer[3] + near
}

/// Asserts a cell's words sit inside its padding of `[4, 8]` as its column is aligned: 8 from the edge they are
/// aligned to, with the rest of the room on the other side, and as far from both where they are centered; 4 under
/// the top of the cell and over its bottom.
fn assert_placed(cell: Cell, align: TextAlign) {
  let (left, right) = (cell.words[0] - cell.edges[0], cell.edges[2] - cell.words[2]);
  match align {
    TextAlign::Right => assert!((right - 8.0).abs() < 0.01 && left >= 8.0, "right: {left} and {right}"),
    TextAlign::Center => assert!(
      (left - right).abs() < 0.5 && left >= 8.0,
      "centered: {left} and {right}"
    ),
    _ => assert!((left - 8.0).abs() < 0.01 && right >= 8.0, "left: {left} and {right}"),
  }
  let (above, below) = (cell.words[1] - cell.edges[1], cell.edges[3] - cell.words[3]);
  assert!(
    (above - 4.0).abs() < 0.01 && (below - 4.0).abs() < 0.01,
    "4 above and below: {above} and {below}"
  );
}

/// Asserts each cell's words sit inside its padding, in its column's alignment.
fn assert_cells(cells: Vec<Cell>, aligns: &[TextAlign]) {
  assert_eq!(cells.len(), aligns.len(), "every cell of the part");
  for (cell, align) in cells.into_iter().zip(aligns) {
    assert_placed(cell, *align);
  }
}

#[test]
fn markdown_table_cell_words_sit_inside_the_cell_padding_in_every_column_alignment() {
  assert_cells(
    body_cells("| a | b | c |\n|:--|:-:|--:|\n| left | middle | right |"),
    &[TextAlign::Left, TextAlign::Center, TextAlign::Right],
  );
}

#[test]
fn markdown_table_cell_with_a_link_keeps_its_words_inside_the_cell_padding() {
  assert_cells(
    body_cells("| a | b |\n|:--|--:|\n| see [docs](/docs) | [right](/r) |"),
    &[TextAlign::Left, TextAlign::Right],
  );
}

/// Fitting its content, a cell's words are as wide as their text, and the
/// column's alignment places them in the cell, inside its padding.
#[test]
fn markdown_fitting_table_cell_places_its_words_inside_the_padding_by_column_alignment() {
  let cells = body_cells_of(
    MarkdownProps::new("| a | b |\n|:--|--:|\n| left | right |\n| a much wider left cell | a much wider right cell |")
      .fit_content(true),
  );
  assert_eq!(cells.len(), 4, "every body cell");
  let (left, right) = (cells[0], cells[1]);
  assert!(
    right.words[2] - right.words[0] < right.edges[2] - right.edges[0] - 16.0,
    "the words are narrower than the cell"
  );
  assert!(
    (left.words[0] - left.edges[0] - 8.0).abs() < 0.01,
    "left column: 8 px at the left"
  );
  assert!(
    left.edges[2] - left.words[2] > 8.0,
    "left column: the room is at the right"
  );
  assert!(
    (right.edges[2] - right.words[2] - 8.0).abs() < 0.01,
    "right column: 8 px at the right"
  );
  assert!(
    right.words[0] - right.edges[0] > 8.0,
    "right column: the room is at the left"
  );
}

#[test]
fn markdown_table_header_cell_words_sit_inside_the_header_padding() {
  assert_cells(
    cells_of(
      MarkdownProps::new("| left | middle | right |\n|:--|:-:|--:|\n| a | b | c |"),
      Part::Header,
    ),
    &[TextAlign::Left, TextAlign::Center, TextAlign::Right],
  );
}

#[test]
fn markdown_short_table_cell_centers_its_words_in_a_taller_row() {
  const WRAPPING: &str = "two two two two two two two two two two two two two two two two two two two two";
  let cells = body_cells(&format!("| a | b |\n|---|---|\n| one | {WRAPPING} |"));
  let short = cells[0];
  let (above, below) = (short.words[1] - short.edges[1], short.edges[3] - short.words[3]);
  assert!(above > 4.0 + 5.0, "the words sit lower than the 4 px padding: {above}");
  assert!((above - below).abs() < 0.01, "centered: {above} above, {below} below");
}

const RING: &str = "#ff00ff";

/// A link at the very start of a cell with no padding, focused from the
/// keyboard: its ring, 3 px outside the words, reaches past the cell.
#[test]
fn markdown_table_cell_does_not_clip_a_link_focus_ring() {
  let theme = ThemeMarkdown {
    link_focus_ring: Some(MarkdownFocusRing::new(2.0, Color::from_hex(RING)).offset(1.0)),
    ..ThemeMarkdown::default()
  };
  let (mut app, mut tree) = mount(
    MarkdownProps::new("| a | b |\n|---|---|\n| x | [Docs](/docs) |")
      .theme(theme)
      .part_style(RichTextEditorPart::TableCell, |s| s.padding_x(0.0).padding_y(0.0))
      .width(400.0),
  );
  tree.key_down("Tab".into(), "Tab".into(), false, false, false);
  tree.key_up("Tab".into(), "Tab".into(), false, false, false);
  pass(&mut app, &mut tree);
  let quads = quads(&tree);
  let ring = quads
    .iter()
    .find(|quad| {
      quad
        .border
        .and_then(|border| border.top)
        .is_some_and(|top| top.color == Color::from_hex(RING))
    })
    .expect("the focused link's ring");
  let clip = ring.clip;
  assert!(
    !clip.active || (clip.x <= ring.x && clip.x + clip.width >= ring.x + ring.width),
    "the ring [{}, {}] is not clipped at its sides: clip [{}, {}]",
    ring.x,
    ring.x + ring.width,
    clip.x,
    clip.x + clip.width
  );
}
