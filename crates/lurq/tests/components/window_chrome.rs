// Headless WindowChrome coverage: styled Windows controls in the render list,
// hover/active state colors, full-size content under overlay resize handles,
// edge/corner resize hit zones resolved through real pointer hit testing, and
// the absence of lurq-painted outlines when the chrome has no border.

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{App, Tree, component::Component, ctx::Ctx, events::MouseButton, theme::PaletteColor},
  components::{
    ChromeBorderPolicy, ChromeTitleBar, Column, Rect, ResizeHandlePlacement, WindowChrome, WindowChromeMode,
    WindowControlContent, WindowControlKind, WindowControlStyle, WindowControls,
  },
  layout::quad::QuadContent,
  node::{CursorIcon, Element, TextColor, color::Color, dimension::Dimension},
};

use crate::support::{RenderSnapshot, render_pass_with_app};

const WIDTH: f32 = 1440.0;
const HEIGHT: f32 = 900.0;
const TITLE_HEIGHT: f32 = 36.0;
const BUTTON_WIDTH: f32 = 46.0;
const BUTTON_HEIGHT: f32 = 32.0;
const ICON_SIZE: f32 = 14.0;

fn foreground() -> Color {
  Color::from_hex("#aab4c3")
}

fn resting() -> Color {
  Color::from_hex("#141821")
}

fn hover() -> Color {
  Color::from_hex("#2a3140")
}

fn active() -> Color {
  Color::from_hex("#394255")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Controls {
  Default,
  Styled,
  Tinted,
}

#[derive(Clone)]
struct ChromeProps {
  controls: Controls,
  placement: ResizeHandlePlacement,
  // `ChromeBorderPolicy::Hidden` and no title-bar bottom border.
  borderless: bool,
  content_presses: Arc<AtomicUsize>,
}

impl PartialEq for ChromeProps {
  fn eq(&self, other: &Self) -> bool {
    self.controls == other.controls
      && self.placement == other.placement
      && self.borderless == other.borderless
      && Arc::ptr_eq(&self.content_presses, &other.content_presses)
  }
}

impl lurq::app::component::DevtoolsInspectable for ChromeProps {
  fn write_info(&self, _buffer: &mut Vec<lurq::app::component::ComponentInfo>) {}
}

struct ChromeHost;

impl Component for ChromeHost {
  type Props = ChromeProps;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let props = ctx.props::<ChromeProps>().clone();
    let presses = props.content_presses.clone();
    let controls = match props.controls {
      Controls::Default => WindowControls::new().style(WindowControlStyle::Windows),
      Controls::Styled => styled_controls(),
      Controls::Tinted => tinted_controls(),
    };
    let content = Column::new()
      .id("content")
      .width(Dimension::Pct(100.0))
      .height(Dimension::Pct(100.0))
      .on_mouse_down(move |_| {
        presses.fetch_add(1, Ordering::SeqCst);
      });

    let title_bar = ChromeTitleBar::new().height(TITLE_HEIGHT).controls(controls);
    let (border, title_bar) = if props.borderless {
      (ChromeBorderPolicy::Hidden, title_bar.border_bottom(None))
    } else {
      (ChromeBorderPolicy::PlatformDefault, title_bar)
    };

    WindowChrome::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .resize_placement(props.placement)
      .border(border)
      .title_bar(title_bar)
      .content(content)
      .mount(ctx)
  }
}

// An icon-font-like control: a 14px element tinted with the supplied foreground,
// with one shared hover/active background (no red close hover).
fn styled_controls() -> WindowControls {
  let icon = || {
    WindowControlContent::element(|foreground: TextColor| {
      let color = foreground.as_color().expect("concrete foreground");
      Rect::new(ICON_SIZE, ICON_SIZE).background(color).into()
    })
  };
  let mut controls = WindowControls::new()
    .style(WindowControlStyle::Windows)
    .button_size(BUTTON_WIDTH, BUTTON_HEIGHT)
    .foreground(foreground())
    .background(resting())
    .hover_background(PaletteColor::extra("chrome_control_hover"))
    .active_background(active());
  for kind in WindowControlKind::ALL {
    controls = controls.content(kind, icon());
  }
  controls
}

// Glyph controls in one foreground, with a close control that turns white under the pointer.
fn tinted_controls() -> WindowControls {
  WindowControls::new()
    .style(WindowControlStyle::Windows)
    .foreground(foreground())
    .hover_foreground(WindowControlKind::Close, Color::from_hex("#ffffff"))
}

fn glyph_color(tree: &Tree, glyph: &str) -> Color {
  tree
    .resolve_quads(tree.last_layout().expect("a layout"))
    .iter()
    .find_map(|quad| match &quad.content {
      QuadContent::Text { text, style, .. } if text == glyph => Some(style.color),
      _ => None,
    })
    .unwrap_or_else(|| panic!("no glyph {glyph:?} was painted"))
}

fn mount(controls: Controls, placement: ResizeHandlePlacement) -> (App, Tree, Arc<AtomicUsize>) {
  mount_with(controls, placement, false)
}

fn mount_with(controls: Controls, placement: ResizeHandlePlacement, borderless: bool) -> (App, Tree, Arc<AtomicUsize>) {
  let mut app = App::new();
  app
    .theme()
    .set_palette_color(PaletteColor::extra("chrome_control_hover"), hover());
  let presses = Arc::new(AtomicUsize::new(0));
  let mut tree = Tree::new();
  tree.resize(WIDTH as u32, HEIGHT as u32);
  tree.mount_root::<ChromeHost>(
    &mut app,
    ChromeProps {
      controls,
      placement,
      borderless,
      content_presses: presses.clone(),
    },
  );
  render_pass_with_app(&mut tree, &mut app);
  (app, tree, presses)
}

// Buttons sit flush against the right window edge: minimize, maximize, close.
fn button_x(slot: usize) -> f32 {
  WIDTH - BUTTON_WIDTH * (3 - slot) as f32
}

fn button_center(slot: usize) -> (f32, f32) {
  (button_x(slot) + BUTTON_WIDTH / 2.0, TITLE_HEIGHT / 2.0)
}

fn button_color(snapshot: &RenderSnapshot, slot: usize) -> Option<Color> {
  snapshot
    .rects
    .iter()
    .filter(|rect| {
      (rect.x - button_x(slot)).abs() < 0.5
        && (rect.width - BUTTON_WIDTH).abs() < 0.5
        && (rect.height - BUTTON_HEIGHT).abs() < 0.5
    })
    .map(|rect| rect.color)
    .next_back()
}

#[test]
fn styled_controls_render_configured_size_content_and_colors() {
  let (mut app, mut tree, _) = mount(Controls::Styled, ResizeHandlePlacement::Overlay);
  let snapshot = render_pass_with_app(&mut tree, &mut app);

  for slot in 0..3 {
    let button = snapshot
      .rects
      .iter()
      .find(|rect| (rect.x - button_x(slot)).abs() < 0.5 && (rect.width - BUTTON_WIDTH).abs() < 0.5)
      .expect("control button background rendered");
    assert_eq!(button.height, BUTTON_HEIGHT);
    assert_eq!(button.y, (TITLE_HEIGHT - BUTTON_HEIGHT) / 2.0);
    assert_eq!(button.color, resting());

    let icon = snapshot
      .rects
      .iter()
      .find(|rect| rect.width == ICON_SIZE && rect.x > button.x && rect.x < button.x + BUTTON_WIDTH)
      .expect("icon element rendered inside the button");
    assert_eq!(icon.color, foreground());
    assert_eq!(icon.x, button.x + (BUTTON_WIDTH - ICON_SIZE) / 2.0);
    assert_eq!(icon.y, (TITLE_HEIGHT - ICON_SIZE) / 2.0);
  }
  assert_eq!(snapshot.glyph_count, 0, "element content replaces the default glyphs");
}

#[test]
fn styled_controls_share_hover_and_active_backgrounds() {
  let (mut app, mut tree, _) = mount(Controls::Styled, ResizeHandlePlacement::Overlay);

  for slot in 0..3 {
    let (x, y) = button_center(slot);
    tree.mouse_move(x, y);
    let hovered = render_pass_with_app(&mut tree, &mut app);
    assert_eq!(
      button_color(&hovered, slot),
      Some(hover()),
      "palette hover on slot {slot}"
    );
    for other in (0..3).filter(|other| *other != slot) {
      assert_eq!(button_color(&hovered, other), Some(resting()));
    }
  }

  // Hold the minimize button: pressing close would close the test window.
  let (x, y) = button_center(0);
  tree.mouse_move(x, y);
  tree.mouse_down(x, y, MouseButton::Left);
  let pressed = render_pass_with_app(&mut tree, &mut app);
  assert_eq!(button_color(&pressed, 0), Some(active()));
}

#[test]
fn default_controls_keep_the_red_close_hover() {
  let (mut app, mut tree, _) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  let palette = lurq::app::theme::ThemePalette::light();
  let default_hover = palette.get(PaletteColor::SecondaryHover);
  let close_hover = palette.get(PaletteColor::Destructive);
  let default_height = TITLE_HEIGHT;
  let color_at = |snapshot: &RenderSnapshot, slot: usize| {
    snapshot
      .rects
      .iter()
      .filter(|rect| (rect.x - button_x(slot)).abs() < 0.5 && rect.height == default_height)
      .map(|rect| rect.color)
      .next_back()
  };

  let (x, y) = button_center(0);
  tree.mouse_move(x, y);
  assert_eq!(
    color_at(&render_pass_with_app(&mut tree, &mut app), 0),
    Some(default_hover)
  );

  let (x, y) = button_center(2);
  tree.mouse_move(x, y);
  let snapshot = render_pass_with_app(&mut tree, &mut app);
  assert_eq!(color_at(&snapshot, 2), Some(close_hover));
  assert!(snapshot.glyph_count > 0, "default controls draw text glyphs");
}

#[test]
fn overlay_resize_handles_keep_full_content_size() {
  let (_app, mut tree, _) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  let bounds = tree.get_element_by_id_mut("content").unwrap().bounds().unwrap();

  assert_eq!((bounds.x, bounds.y), (0.0, TITLE_HEIGHT));
  assert_eq!((bounds.width, bounds.height), (WIDTH, HEIGHT - TITLE_HEIGHT));
}

#[test]
fn inset_resize_handles_reserve_a_gutter() {
  let (_app, mut tree, _) = mount(Controls::Default, ResizeHandlePlacement::Inset);
  let bounds = tree.get_element_by_id_mut("content").unwrap().bounds().unwrap();

  assert_eq!((bounds.x, bounds.y), (3.0, TITLE_HEIGHT));
  assert_eq!(
    (bounds.width, bounds.height),
    (WIDTH - 6.0, HEIGHT - TITLE_HEIGHT - 3.0)
  );
}

#[test]
fn overlay_resize_zones_resolve_at_edges_and_corners() {
  let (mut app, mut tree, presses) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  let right = WIDTH - 1.0;
  let bottom = HEIGHT - 1.0;
  let cases = [
    ((1.0, 450.0), CursorIcon::WResize),
    ((right, 450.0), CursorIcon::EResize),
    ((720.0, 1.0), CursorIcon::NResize),
    ((720.0, bottom), CursorIcon::SResize),
    ((1.0, 1.0), CursorIcon::NwResize),
    ((right, 1.0), CursorIcon::NeResize),
    ((1.0, bottom), CursorIcon::SwResize),
    ((right, bottom), CursorIcon::SeResize),
  ];

  for ((x, y), cursor) in cases {
    tree.mouse_move(x, y);
    render_pass_with_app(&mut tree, &mut app);
    assert_eq!(tree.cursor(), cursor, "cursor at ({x}, {y})");
    tree.mouse_down(x, y, MouseButton::Left);
    tree.mouse_up(x, y, MouseButton::Left);
  }
  assert_eq!(presses.load(Ordering::SeqCst), 0, "resize zones capture edge presses");

  // Just inside the handle strip the content receives the press.
  tree.mouse_move(10.0, 450.0);
  tree.mouse_down(10.0, 450.0, MouseButton::Left);
  tree.mouse_up(10.0, 450.0, MouseButton::Left);
  assert_eq!(presses.load(Ordering::SeqCst), 1);
}

// Filled rects no thicker than a border line; lurq paints borders this way.
fn thin_lines(snapshot: &RenderSnapshot) -> Vec<(f32, f32, f32, f32, Color)> {
  snapshot
    .rects
    .iter()
    .filter(|rect| rect.color.a() > 0 && (rect.width <= 1.5 || rect.height <= 1.5))
    .map(|rect| (rect.x, rect.y, rect.width, rect.height, rect.color))
    .collect()
}

#[test]
fn borderless_chrome_paints_no_outline() {
  for placement in [ResizeHandlePlacement::Overlay, ResizeHandlePlacement::Inset] {
    let (mut app, mut tree, _) = mount_with(Controls::Default, placement, true);
    let snapshot = render_pass_with_app(&mut tree, &mut app);

    assert_eq!(thin_lines(&snapshot), vec![], "{placement:?}");
    assert!(
      snapshot.rects.iter().all(|rect| rect.stroke == [0.0; 4]),
      "{placement:?}"
    );
  }
}

#[test]
fn default_title_bar_paints_its_bottom_border() {
  let (mut app, mut tree, _) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  let snapshot = render_pass_with_app(&mut tree, &mut app);
  let border = lurq::app::theme::ThemePalette::light().get(PaletteColor::Border);
  let title_border = (0.0, TITLE_HEIGHT - 1.0, WIDTH, 1.0, border);

  assert!(thin_lines(&snapshot).contains(&title_border));
}

// Physical 1440x992 logical window at scale 1.5 with palette-coloured chrome,
// like an app that takes every color from its theme.
struct ThemedChrome;

impl Component for ThemedChrome {
  type Props = ();

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    WindowChrome::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .border(ChromeBorderPolicy::Hidden)
      .title_bar(
        ChromeTitleBar::new()
          .height(TITLE_HEIGHT)
          .background(PaletteColor::extra("chrome_bar"))
          .border_bottom(None),
      )
      .content(
        Column::new()
          .width(Dimension::Pct(100.0))
          .height(Dimension::Pct(100.0))
          .background(PaletteColor::extra("chrome_content")),
      )
      .mount(ctx)
  }
}

#[test]
fn themed_chrome_edges_are_covered_by_background_colors_only() {
  let (bar, content) = (Color::from_hex("#101010"), Color::from_hex("#1a1a1a"));
  let (width, height) = (2160.0, 1488.0);
  let mut app = App::new();
  app.theme().set_palette_color(PaletteColor::extra("chrome_bar"), bar);
  app
    .theme()
    .set_palette_color(PaletteColor::extra("chrome_content"), content);
  let mut tree = Tree::new();
  tree.set_scale_factor(1.5);
  tree.resize(width as u32, height as u32);
  tree.mount_root::<ThemedChrome>(&mut app, ());
  let snapshot = render_pass_with_app(&mut tree, &mut app);

  // Rect edges are anti-aliased against the clear colour, so it must be the
  // resolved frame background, not the white fallback for unresolved roots.
  assert_eq!(snapshot.clear_color, content);
  assert!(
    snapshot
      .rects
      .iter()
      .any(|rect| (rect.x, rect.y, rect.width, rect.height, rect.color) == (0.0, 0.0, width, height, content)),
    "frame background covers the whole physical viewport"
  );
  assert!(
    snapshot
      .rects
      .iter()
      .any(|rect| (rect.x, rect.y, rect.width, rect.height, rect.color) == (0.0, 0.0, width, TITLE_HEIGHT * 1.5, bar)),
    "title bar spans the full width from the top edge"
  );

  let edge_rects = snapshot.rects.iter().filter(|rect| {
    rect.color.a() > 0
      && (rect.x <= 0.0 || rect.y <= 0.0 || rect.x + rect.width >= width || rect.y + rect.height >= height)
  });
  for rect in edge_rects {
    assert!(rect.color == bar || rect.color == content, "edge rect {rect:?}");
    assert_eq!(rect.stroke, [0.0; 4], "edge rect {rect:?}");
    for edge in [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height] {
      assert_eq!(edge, edge.round(), "edge rects sit on whole physical pixels: {rect:?}");
    }
  }
}

#[test]
fn a_control_under_the_pointer_takes_its_hover_foreground() {
  let (mut app, mut tree, _) = mount(Controls::Tinted, ResizeHandlePlacement::Overlay);
  assert_eq!(
    glyph_color(&tree, "x"),
    foreground(),
    "at rest: the foreground of the controls"
  );
  assert_eq!(glyph_color(&tree, "-"), foreground());

  let (x, y) = button_center(2);
  tree.mouse_move(x, y);
  render_pass_with_app(&mut tree, &mut app);
  assert_eq!(
    glyph_color(&tree, "x"),
    Color::from_hex("#ffffff"),
    "the close control under the pointer"
  );
  assert_eq!(
    glyph_color(&tree, "-"),
    foreground(),
    "a control that names no hover foreground keeps its own"
  );

  let (x, y) = button_center(0);
  tree.mouse_move(x, y);
  render_pass_with_app(&mut tree, &mut app);
  assert_eq!(
    glyph_color(&tree, "x"),
    foreground(),
    "and has it back when the pointer leaves"
  );
}

// The three controls say which of the window's they are, so a shell can tell the system (Windows answers its hit
// test with the minimize, maximize and close buttons there). The zones that resize the window take the pointer
// along its edges, over the controls.
#[test]
fn the_controls_are_the_windows_to_a_shell_that_asks() {
  use lurq::node::WindowControl;

  let (_app, tree, _) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  for (slot, control) in [
    (0, WindowControl::Minimize),
    (1, WindowControl::Maximize),
    (2, WindowControl::Close),
  ] {
    let (x, y) = button_center(slot);
    assert_eq!(tree.window_control_at(x, y), Some(control), "slot {slot}");
  }
  let middle = TITLE_HEIGHT / 2.0;
  assert_eq!(tree.window_control_at(100.0, middle), None, "the bar's own room");
  assert_eq!(
    tree.window_control_at(button_center(1).0, 1.0),
    None,
    "the top edge resizes"
  );
  assert_eq!(
    tree.window_control_at(WIDTH - 1.0, middle),
    None,
    "the right edge resizes"
  );
  assert_eq!(
    tree.window_control_at(button_center(1).0, TITLE_HEIGHT + 4.0),
    None,
    "the content"
  );
}

/// A window with a line of `OUTLINE` around it and nothing else, whose corners `rounded` says.
struct Outlined;

const OUTLINE: &str = "#ff0000";

impl Component for Outlined {
  type Props = bool;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let rounded = *ctx.props::<bool>();
    ctx.window().set_rounded_corners(rounded);
    WindowChrome::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .border(ChromeBorderPolicy::Visible {
        size: 1.0,
        color: Color::from_hex(OUTLINE).into(),
      })
      .title_bar(ChromeTitleBar::new().border_bottom(None))
      .content(Column::new())
      .mount(ctx)
  }
}

#[test]
fn the_outline_goes_round_the_corners_the_system_rounds_and_follows_the_window() {
  // How round each system draws the corners of a window that asks for round ones.
  let round = if cfg!(windows) {
    8.0
  } else if cfg!(target_os = "macos") {
    10.0
  } else {
    0.0
  };
  for (rounded, radius) in [(true, round), (false, 0.0)] {
    let (mut app, mut tree) = (App::new(), Tree::new());
    tree.resize(600, 300);
    tree.mount_root::<Outlined>(&mut app, rounded);
    render_pass_with_app(&mut tree, &mut app);
    for (width, height) in [(600, 300), (500, 250)] {
      tree.resize(width, height);
      render_pass_with_app(&mut tree, &mut app);
      let quads = tree.resolve_quads(tree.last_layout().unwrap());
      let lines: Vec<_> = quads
        .iter()
        .filter(|quad| {
          quad
            .border
            .is_some_and(|border| border.top.is_some_and(|top| top.color == Color::from_hex(OUTLINE)))
        })
        .map(|quad| {
          let radius = quad.border_radius.map_or(0.0, |radius| radius.top_left);
          (quad.x, quad.y, quad.width, quad.height, radius)
        })
        .collect();
      assert_eq!(
        lines,
        [(0.0, 0.0, width as f32, height as f32, radius)],
        "rounded: {rounded}"
      );
    }
  }
}

#[test]
fn the_zones_that_resize_the_window_stay_on_its_edges_as_it_is_resized() {
  let (mut app, mut tree, _) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  let (width, height) = (700.0, 500.0);
  tree.resize(width as u32, height as u32);
  render_pass_with_app(&mut tree, &mut app);
  for ((x, y), cursor) in [
    ((1.0, 250.0), CursorIcon::WResize),
    ((width - 1.0, 250.0), CursorIcon::EResize),
    ((350.0, height - 1.0), CursorIcon::SResize),
    ((width - 1.0, height - 1.0), CursorIcon::SeResize),
    ((width - 1.0, 1.0), CursorIcon::NeResize),
  ] {
    tree.mouse_move(x, y);
    render_pass_with_app(&mut tree, &mut app);
    assert_eq!(tree.cursor(), cursor, "at ({x}, {y})");
  }
}

#[test]
fn west_is_the_left_of_the_window_in_an_app_that_runs_right_to_left() {
  let (mut app, mut tree, _) = mount(Controls::Default, ResizeHandlePlacement::Overlay);
  app.set_direction(lurq::layout::Direction::Rtl);
  render_pass_with_app(&mut tree, &mut app);
  for (x, cursor) in [(1.0, CursorIcon::WResize), (WIDTH - 1.0, CursorIcon::EResize)] {
    tree.mouse_move(x, 450.0);
    render_pass_with_app(&mut tree, &mut app);
    assert_eq!(tree.cursor(), cursor);
  }
}
