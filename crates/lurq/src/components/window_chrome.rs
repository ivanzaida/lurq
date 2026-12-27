use std::{
  sync::{Arc, Mutex},
  time::Duration,
};

use super::WindowControls;
use crate::{
  app::{
    ctx::{Ctx, Modal, ModalTarget},
    events::{MouseButton, MouseEvent},
    theme::PaletteColor,
    window::{WindowBorderColor, WindowChange, WindowHandle, WindowInfo, WindowResizeDirection},
  },
  components::{Column, Row, Stack},
  layout::{Alignment, Direction},
  node::{BackgroundColor, CursorIcon, Element, HitTestBehavior, border::Border, color::Color, dimension::Dimension},
  time::Instant,
};

const WINDOWS_CHROME_HEIGHT: f32 = 36.0;
const MACOS_CHROME_HEIGHT: f32 = 28.0;
const RESIZE_HANDLE_SIZE: f32 = 3.0;
const TITLEBAR_DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const TITLEBAR_DOUBLE_CLICK_DISTANCE: f32 = 4.0;

/// The engine's custom frame of a window: its title bar, the edges it is resized by and what the platform does
/// with them. It is drawn in the theme's roles. [`ui::WindowChrome`](crate::ui::WindowChrome) mounts it with the
/// design system's title bar, and is what an app normally wants.
#[derive(Clone)]
pub struct WindowChrome {
  props: WindowChromeProps,
  title_bar: ChromeTitleBar,
  frame_background: Option<BackgroundColor>,
  content: Element,
  overlays: Vec<Element>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowChromeProps {
  pub mode: WindowChromeMode,
  pub resize_handles: ResizeHandlePolicy,
  pub resize_placement: ResizeHandlePlacement,
  pub border: ChromeBorderPolicy,
  pub windows_height: f32,
  pub macos_height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowChromeMode {
  PlatformDefault,
  CustomDesktop,
  AlwaysCustom,
  Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizeHandlePolicy {
  PlatformDefault,
  Enabled { size: f32 },
  Disabled,
}

/// Where resize hit zones sit relative to the application content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResizeHandlePlacement {
  /// Invisible hit zones overlay the outermost pixels of the content; content fills the window.
  #[default]
  Overlay,
  /// Content is inset by the handle size on the left, right and bottom, and the gutter is painted
  /// with the frame background. This was the behavior before `ResizeHandlePlacement` existed.
  Inset,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChromeBorderPolicy {
  PlatformDefault,
  Visible { size: f32, color: BackgroundColor },
  Hidden,
}

/// What draws a title bar of an app's own across the bar's width: given the window and the bar's height.
pub type TitleBarDraw = Arc<dyn Fn(&WindowHandle, f32) -> Element + Send + Sync>;

#[derive(Clone)]
pub struct ChromeTitleBar {
  draw: Option<TitleBarDraw>,
  /// What the bar shows in place of all the rest: it follows the window itself.
  bar: Option<Element>,
  leading: Option<Element>,
  title: Option<Element>,
  center: Option<Element>,
  trailing: Option<Element>,
  controls: Option<WindowControls>,
  height: Option<f32>,
  background: BackgroundColor,
  border_bottom: Option<Border>,
}

#[derive(Clone, Copy)]
struct TitlebarClick {
  time: Instant,
  x: f32,
  y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowChromeMetrics {
  pub enabled: bool,
  pub height: f32,
  pub resize_handle_size: f32,
  pub resize_placement: ResizeHandlePlacement,
  pub border_size: f32,
}

impl Default for WindowChromeProps {
  fn default() -> Self {
    Self {
      mode: WindowChromeMode::PlatformDefault,
      resize_handles: ResizeHandlePolicy::PlatformDefault,
      resize_placement: ResizeHandlePlacement::Overlay,
      border: ChromeBorderPolicy::PlatformDefault,
      windows_height: WINDOWS_CHROME_HEIGHT,
      macos_height: MACOS_CHROME_HEIGHT,
    }
  }
}

impl Default for ChromeTitleBar {
  fn default() -> Self {
    Self::new()
  }
}

impl WindowChrome {
  pub fn new() -> Self {
    Self {
      props: WindowChromeProps::default(),
      title_bar: ChromeTitleBar::new(),
      frame_background: None,
      content: Element::new(),
      overlays: Vec::new(),
    }
  }

  pub fn props(mut self, props: WindowChromeProps) -> Self {
    self.props = props;
    self
  }

  pub fn mode(mut self, mode: WindowChromeMode) -> Self {
    self.props.mode = mode;
    self
  }

  pub fn resize_handles(mut self, resize_handles: ResizeHandlePolicy) -> Self {
    self.props.resize_handles = resize_handles;
    self
  }

  pub fn resize_placement(mut self, placement: ResizeHandlePlacement) -> Self {
    self.props.resize_placement = placement;
    self
  }

  pub fn border(mut self, border: ChromeBorderPolicy) -> Self {
    self.props.border = border;
    self
  }

  /// Overrides the color painted behind the client-area inset used by
  /// [`ResizeHandlePlacement::Inset`] resize handles.
  /// By default, chrome uses the content root background and falls back to the
  /// title-bar background when the content root is transparent.
  pub fn frame_background(mut self, background: impl Into<BackgroundColor>) -> Self {
    self.frame_background = Some(background.into());
    self
  }

  pub fn title_bar(mut self, title_bar: ChromeTitleBar) -> Self {
    self.title_bar = title_bar;
    self
  }

  pub fn content(mut self, content: impl Into<Element>) -> Self {
    self.content = content.into();
    self
  }

  pub fn overlay(mut self, overlay: impl Into<Element>) -> Self {
    self.overlays.push(overlay.into());
    self
  }

  pub fn overlays(mut self, overlays: impl IntoIterator<Item = impl Into<Element>>) -> Self {
    self.overlays.extend(overlays.into_iter().map(Into::into));
    self
  }

  /// The chrome's sizes. A title bar given a height of its own is that high, and the content starts under
  /// it: the platform's height is for a title bar that was given none.
  pub fn metrics(&self) -> WindowChromeMetrics {
    let mut metrics = self.props.metrics();
    if metrics.enabled
      && let Some(height) = self.title_bar.height
    {
      metrics.height = height;
    }
    metrics
  }

  /// The window's frame around the content. What mounts it renders again as the window is maximized, fills the screen
  /// or has other corners, and not as it is moved or resized or comes to the front. With a title bar that
  /// [draws itself](ChromeTitleBar::draw), which may show any of it, it renders at each of these but a move.
  pub fn mount(self, ctx: &mut Ctx) -> Element {
    let mut metrics = self.metrics();
    let window = ctx.window_following(if self.title_bar.draw.is_some() {
      WindowChange::Size
    } else {
      WindowChange::Frame
    });
    // In full screen on Windows the window has no title bar, as a window of the system's own has none: no button
    // over what fills the screen closes the window in place of leaving the full screen, and what took the window
    // there takes it back. On macOS an app keeps its bar there, its tabs with it, as Safari and the Finder do;
    // the system's lights come down with its own bar at the top of the screen. Either way what is laid over the
    // whole window (a video that fills the screen, a sheet) has all of it there.
    let full_screen = window.info().is_full_screen;
    if full_screen && !cfg!(target_os = "macos") {
      metrics.height = 0.0;
    }
    // What is laid over the whole window keeps clear of the title bar by this.
    window.set_title_bar_inset(if metrics.enabled && !full_screen {
      metrics.height
    } else {
      0.0
    });
    if !metrics.enabled {
      return self.content;
    }

    if window.is_decorated {
      window.set_decorations(false);
    }
    // `ChromeBorderPolicy` owns the frame outline. Windows 11 DWM still draws its own 1px border around
    // undecorated windows, which would show even with `ChromeBorderPolicy::Hidden`.
    if window.border_color() != WindowBorderColor::None {
      window.set_border_color(WindowBorderColor::None);
    }

    // Resize hit zones always sit above content and overlays. `Inset` placement additionally keeps
    // app-owned hit targets inside the resize perimeter; `Overlay` lets content fill the window.
    let resize_handle_size = if full_screen || window.is_maximized {
      0.0
    } else {
      metrics.resize_handle_size
    };
    let resize_inset = match metrics.resize_placement {
      ResizeHandlePlacement::Overlay => 0.0,
      ResizeHandlePlacement::Inset => resize_handle_size,
    };
    let frame_background = self
      .frame_background
      .clone()
      .or_else(|| self.content.node.background_color())
      .unwrap_or_else(|| self.title_bar.background.clone());
    let title_bar = if full_screen && !cfg!(target_os = "macos") {
      Element::new()
    } else {
      self.title_bar.render(&window, metrics.height)
    };
    let content = Row::new()
      .width(Dimension::Pct(100.0))
      .flex(1.0)
      .clip()
      .child(self.content);

    let mut frame = Stack::new()
      .width(Dimension::Pct(100.0))
      .height(Dimension::Pct(100.0))
      .background(frame_background)
      .child(
        Column::new()
          .width(Dimension::Pct(100.0))
          .height(Dimension::Pct(100.0))
          .padding_left(resize_inset)
          .padding_right(resize_inset)
          .padding_bottom(resize_inset)
          .child(chrome_titlebar_spacer(metrics.height))
          .child(content),
      );

    let mut client_overlay = Stack::new()
      .width(Dimension::Pct(100.0))
      .height(Dimension::Pct(100.0))
      .padding_left(resize_inset)
      .padding_right(resize_inset)
      .padding_bottom(resize_inset)
      .hit_test(HitTestBehavior::ContentOnly)
      .child(title_bar);

    for overlay in self.overlays {
      client_overlay = client_overlay.child(overlay);
    }

    let mut chrome_overlay = Stack::new()
      .width(Dimension::Pct(100.0))
      .height(Dimension::Pct(100.0))
      .hit_test(HitTestBehavior::ContentOnly)
      .child(client_overlay);

    if !full_screen && !window.is_maximized {
      if let Some(border) = border_layer(window.window().corner_rounding(), &self.props.border) {
        chrome_overlay = chrome_overlay.child(border);
      }
      if resize_handle_size > 0.0 {
        // West is the left of the window in an app of any direction.
        chrome_overlay =
          chrome_overlay.child(ctx.in_direction(Direction::Ltr, |_| resize_handles(&window, resize_handle_size)));
      }
    }

    frame = frame.child(
      Modal::new(chrome_overlay)
        .target(ModalTarget::Parent)
        .dismiss_on_escape(false)
        .window_chrome_layer(),
    );

    frame.into()
  }
}

impl Default for WindowChrome {
  fn default() -> Self {
    Self::new()
  }
}

fn chrome_titlebar_spacer(height: f32) -> Element {
  Row::new()
    .width(Dimension::Pct(100.0))
    .height(height)
    .hit_test(HitTestBehavior::None)
    .into()
}

impl WindowChromeProps {
  pub fn new() -> Self {
    Self::default()
  }

  pub fn mode(mut self, mode: WindowChromeMode) -> Self {
    self.mode = mode;
    self
  }

  pub fn resize_handles(mut self, resize_handles: ResizeHandlePolicy) -> Self {
    self.resize_handles = resize_handles;
    self
  }

  pub fn resize_placement(mut self, placement: ResizeHandlePlacement) -> Self {
    self.resize_placement = placement;
    self
  }

  pub fn border(mut self, border: ChromeBorderPolicy) -> Self {
    self.border = border;
    self
  }

  pub fn windows_height(mut self, height: f32) -> Self {
    self.windows_height = height.max(0.0);
    self
  }

  pub fn macos_height(mut self, height: f32) -> Self {
    self.macos_height = height.max(0.0);
    self
  }

  pub fn metrics(&self) -> WindowChromeMetrics {
    let enabled = match self.mode {
      WindowChromeMode::PlatformDefault | WindowChromeMode::CustomDesktop => platform_custom_chrome_enabled(),
      WindowChromeMode::AlwaysCustom => true,
      WindowChromeMode::Disabled => false,
    };
    if !enabled {
      return WindowChromeMetrics::default();
    }

    let resize_handle_size = match self.resize_handles {
      ResizeHandlePolicy::PlatformDefault => RESIZE_HANDLE_SIZE,
      ResizeHandlePolicy::Enabled { size } => size.max(0.0),
      ResizeHandlePolicy::Disabled => 0.0,
    };

    WindowChromeMetrics {
      enabled,
      height: platform_chrome_height(self.windows_height, self.macos_height),
      resize_handle_size,
      resize_placement: self.resize_placement,
      border_size: self.border.size(),
    }
  }
}

impl ChromeBorderPolicy {
  pub fn size(&self) -> f32 {
    match self {
      Self::PlatformDefault if cfg!(target_os = "windows") => 1.0,
      Self::PlatformDefault => 0.0,
      Self::Visible { size, .. } => size.max(0.0),
      Self::Hidden => 0.0,
    }
  }
}

impl ChromeTitleBar {
  pub fn new() -> Self {
    Self {
      draw: None,
      bar: None,
      leading: None,
      title: None,
      center: None,
      trailing: None,
      controls: Some(WindowControls::new()),
      height: None,
      background: PaletteColor::Muted.into(),
      border_bottom: Some(Border::inside(1.0, PaletteColor::Border)),
    }
  }

  /// What the bar draws across its width, in place of its leading, title, center, trailing and controls: a
  /// title bar of the app's own, given the window (to read whether it is maximized or in front, and to minimize,
  /// maximize and close it) and the bar's height. It is drawn again as the window changes, but not as it moves: what
  /// shows where the window is reads it itself (`ctx.window()`). The bar still drags the window from wherever nothing
  /// else takes the press (a button, an input, an element with an `on_mouse_down`), maximizes it on a double press
  /// and shows the system's menu on a right press.
  pub fn draw(mut self, draw: impl Fn(&WindowHandle, f32) -> Element + Send + Sync + 'static) -> Self {
    self.draw = Some(Arc::new(draw));
    self
  }

  /// `bar` across the bar's width, in place of all else: an element that follows the window itself.
  pub(crate) fn showing(mut self, bar: Element) -> Self {
    self.bar = Some(bar);
    self
  }

  pub fn leading(mut self, element: impl Into<Element>) -> Self {
    self.leading = Some(element.into());
    self
  }

  pub fn title(mut self, element: impl Into<Element>) -> Self {
    self.title = Some(element.into());
    self
  }

  pub fn center(mut self, element: impl Into<Element>) -> Self {
    self.center = Some(element.into());
    self
  }

  pub fn trailing(mut self, element: impl Into<Element>) -> Self {
    self.trailing = Some(element.into());
    self
  }

  pub fn controls(mut self, controls: WindowControls) -> Self {
    self.controls = Some(controls);
    self
  }

  pub fn without_controls(mut self) -> Self {
    self.controls = None;
    self
  }

  pub fn height(mut self, height: f32) -> Self {
    self.height = Some(height.max(0.0));
    self
  }

  pub fn background(mut self, background: impl Into<BackgroundColor>) -> Self {
    self.background = background.into();
    self
  }

  pub fn border_bottom(mut self, border: impl Into<Option<Border>>) -> Self {
    self.border_bottom = border.into();
    self
  }

  fn render(self, window: &WindowHandle, chrome_height: f32) -> Element {
    let height = self.height.unwrap_or(chrome_height);
    let drag_window = window.clone();
    let maximize_window = window.clone();
    let menu_window = window.clone();
    let titlebar_click = Arc::new(Mutex::new(None::<TitlebarClick>));
    let titlebar = Row::new()
      .width(Dimension::Pct(100.0))
      .height(height)
      .align_items(Alignment::Center)
      .background(self.background)
      .on_mouse_down(move |event: MouseEvent| {
        // The system owns a press that moves the window, and ends it with no click.
        if event.control.press_taken() {
          return;
        }
        if event.button == MouseButton::Left {
          // The time the window was given the press at, not the time its handler runs at.
          let now = event.time;
          let mut titlebar_click = titlebar_click
            .lock()
            .expect("titlebar click state should not be poisoned");
          let is_double_click = titlebar_click.is_some_and(|click| {
            now.duration_since(click.time) <= TITLEBAR_DOUBLE_CLICK_INTERVAL
              && (event.x - click.x).abs() <= TITLEBAR_DOUBLE_CLICK_DISTANCE
              && (event.y - click.y).abs() <= TITLEBAR_DOUBLE_CLICK_DISTANCE
          });

          if is_double_click {
            *titlebar_click = None;
            maximize_window.set_maximized(!maximize_window.is_maximized);
          } else {
            *titlebar_click = Some(TitlebarClick {
              time: now,
              x: event.x,
              y: event.y,
            });
            drag_window.start_drag();
          }

          event.prevent_default();
          event.stop_immediate_propagation();
        } else if event.button == MouseButton::Right {
          // The system's menu of the window, as a right press on its own title bar shows it (Windows only).
          menu_window.show_system_menu();
          event.prevent_default();
          event.stop_immediate_propagation();
        }
      });

    if let Some(bar) = self.bar {
      return titlebar.child(bar).into();
    }
    if let Some(draw) = self.draw {
      return titlebar.child(draw(window, height)).into();
    }

    let mut titlebar = if let Some(border) = self.border_bottom {
      titlebar.border_bottom(border)
    } else {
      titlebar
    };

    if let Some(leading) = self.leading {
      titlebar = titlebar.child(leading);
    }
    if let Some(title) = self.title {
      titlebar = titlebar.child(title);
    }
    titlebar = titlebar.child(Row::new().flex(1.0).child(self.center.unwrap_or_default()));
    if let Some(trailing) = self.trailing {
      titlebar = titlebar.child(trailing);
    }
    if let Some(controls) = self.controls {
      titlebar = titlebar.child(controls.render(window, height));
    }

    titlebar.into()
  }
}

impl WindowChromeMetrics {
  /// Logical pixels of resize hit zone along each edge in the current window state.
  pub fn resize_handle_size_for(&self, window: WindowInfo) -> f32 {
    active_resize_handle_size(window, self.resize_handle_size)
  }

  /// Logical pixels the content is inset by resize handles in the current window state. Zero for
  /// [`ResizeHandlePlacement::Overlay`].
  pub fn resize_inset(&self, window: WindowInfo) -> f32 {
    match self.resize_placement {
      ResizeHandlePlacement::Overlay => 0.0,
      ResizeHandlePlacement::Inset => self.resize_handle_size_for(window),
    }
  }

  /// Horizontal origin of application content inside the custom frame.
  pub fn content_x(&self, window: WindowInfo) -> f32 {
    self.resize_inset(window)
  }

  /// Width available to application content between the side resize handles.
  pub fn content_width(&self, window: WindowInfo) -> f32 {
    (window.logical_width() - self.resize_inset(window) * 2.0).max(0.0)
  }

  /// Height below the title bar and above the bottom resize handle.
  pub fn content_height(&self, window: WindowInfo) -> f32 {
    (window.logical_height() - self.height - self.resize_inset(window)).max(0.0)
  }

  pub fn content_y(&self) -> f32 {
    self.height
  }

  pub fn modal_y(&self, y: f32) -> f32 {
    (y - self.height).max(0.0)
  }
}

/// The frame's outline: one box over the whole window, its corners as round as the system draws the window's
/// (`corners`). It is drawn, and takes no pointer: what is under the line is pressed in the very corner of the window.
fn border_layer(corners: f32, policy: &ChromeBorderPolicy) -> Option<Element> {
  let (size, color) = match policy {
    ChromeBorderPolicy::PlatformDefault => (policy.size(), BackgroundColor::from(PaletteColor::Border)),
    ChromeBorderPolicy::Visible { size, color } => (*size, color.clone()),
    ChromeBorderPolicy::Hidden => return None,
  };
  if size <= 0.0 {
    return None;
  }
  let mut line = Row::new()
    .absolute(0.0, 0.0, Dimension::Pct(100.0), Dimension::Pct(100.0))
    .border_inside(size, color)
    .hit_test(HitTestBehavior::None);
  if corners > 0.0 {
    line = line.rounded(corners);
  }
  Some(line.into())
}

fn active_resize_handle_size(window: WindowInfo, size: f32) -> f32 {
  if size <= 0.0 || window.is_maximized || window.is_full_screen {
    return 0.0;
  }

  let max_size = window.logical_width().min(window.logical_height()) * 0.5;
  size.min(max_size.max(0.0))
}

/// The zones along the window's edges and in its corners that resize it, `size` wide. They are laid out from the
/// window's sides, so that they stay there as it is resized with nothing built again.
fn resize_handles(window: &WindowHandle, size: f32) -> Element {
  use WindowResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};

  let zone = |direction, cursor| resize_handle(window.clone(), direction, cursor);
  let across = |start: Row, middle: Row, end: Row| {
    Row::new()
      .hit_test(HitTestBehavior::ContentOnly)
      .align_items(Alignment::Stretch)
      .child(start.width(size))
      .child(middle.flex(1.0))
      .child(end.width(size))
  };
  let edge = |start: Row, middle: Row, end: Row| across(start, middle, end).height(size);
  Column::new()
    .absolute(0.0, 0.0, Dimension::Pct(100.0), Dimension::Pct(100.0))
    .align_items(Alignment::Stretch)
    .hit_test(HitTestBehavior::ContentOnly)
    .child(edge(
      zone(NorthWest, CursorIcon::NwResize),
      zone(North, CursorIcon::NResize),
      zone(NorthEast, CursorIcon::NeResize),
    ))
    .child(
      across(
        zone(West, CursorIcon::WResize),
        Row::new().hit_test(HitTestBehavior::None),
        zone(East, CursorIcon::EResize),
      )
      .flex(1.0),
    )
    .child(edge(
      zone(SouthWest, CursorIcon::SwResize),
      zone(South, CursorIcon::SResize),
      zone(SouthEast, CursorIcon::SeResize),
    ))
    .into()
}

fn resize_handle(window: WindowHandle, direction: WindowResizeDirection, cursor: CursorIcon) -> Row {
  Row::new()
    .background(Color::new(0, 0, 0, 0))
    .cursor(cursor)
    .on_mouse_down(move |event: MouseEvent| {
      if event.button == MouseButton::Left {
        window.start_resize(direction);
        event.prevent_default();
        event.stop_immediate_propagation();
      }
    })
}

fn platform_custom_chrome_enabled() -> bool {
  cfg!(target_os = "windows") || cfg!(target_os = "macos")
}

fn platform_chrome_height(windows_height: f32, macos_height: f32) -> f32 {
  // Every platform but macOS takes the Windows height.
  if cfg!(target_os = "macos") {
    macos_height.max(0.0)
  } else {
    windows_height.max(0.0)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::app::{component::Component, window::WindowCommand};

  fn window_info() -> WindowInfo {
    WindowInfo {
      x: 0,
      y: 0,
      resolved_width: 800.0,
      resolved_height: 600.0,
      scale_factor: 2.0,
      is_minimized: false,
      is_maximized: false,
      is_full_screen: false,
      is_decorated: false,
      is_focused: true,
      native_controls: false,
      safe_area: Default::default(),
      system: Default::default(),
    }
  }

  /// How many nodes in `node` have a cursor of their own: the zones that resize the window.
  fn with_a_cursor(node: &crate::node::Node) -> usize {
    usize::from(node.cursor.is_some()) + node.children.iter().map(with_a_cursor).sum::<usize>()
  }

  fn mounted_chrome(maximized: bool, placement: ResizeHandlePlacement) -> Element {
    let window = crate::app::window::Window::new();
    window.set_resolved_size(800.0, 600.0);
    window.set_scale_factor(2.0);
    window.set_maximized(maximized);
    window.set_decorated(false);
    let mut ctx = Ctx::new().with_window(window);

    WindowChrome::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .resize_placement(placement)
      .content(Row::new())
      .mount(&mut ctx)
  }

  #[test]
  fn disabled_metrics_are_zeroed() {
    let metrics = WindowChromeProps::new().mode(WindowChromeMode::Disabled).metrics();

    assert!(!metrics.enabled);
    assert_eq!(metrics.height, 0.0);
    assert_eq!(metrics.resize_handle_size, 0.0);
    assert_eq!(metrics.border_size, 0.0);
  }

  #[test]
  fn always_custom_metrics_use_platform_height_and_resize_policy() {
    let metrics = WindowChromeProps::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .windows_height(40.0)
      .macos_height(30.0)
      .resize_handles(ResizeHandlePolicy::Enabled { size: 5.0 })
      .metrics();

    assert!(metrics.enabled);
    assert_eq!(metrics.height, platform_chrome_height(40.0, 30.0));
    assert_eq!(metrics.resize_handle_size, 5.0);
  }

  #[test]
  fn visible_border_policy_contributes_to_metrics() {
    let metrics = WindowChromeProps::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .border(ChromeBorderPolicy::Visible {
        size: 2.0,
        color: BackgroundColor::Color(Color::from_hex("#ffffff")),
      })
      .metrics();

    assert_eq!(metrics.border_size, 2.0);
  }

  #[test]
  fn chrome_metrics_adjust_content_coordinates() {
    let metrics = WindowChromeMetrics {
      enabled: true,
      height: 36.0,
      resize_handle_size: 3.0,
      resize_placement: ResizeHandlePlacement::Inset,
      border_size: 1.0,
    };
    let window = window_info();

    assert_eq!(metrics.resize_inset(window), 3.0);
    assert_eq!(metrics.content_x(window), 3.0);
    assert_eq!(metrics.content_width(window), 394.0);
    assert_eq!(metrics.content_y(), 36.0);
    assert_eq!(metrics.content_height(window), 261.0);
    assert_eq!(metrics.modal_y(50.0), 14.0);
  }

  #[test]
  fn maximized_and_fullscreen_windows_remove_resize_inset() {
    let metrics = WindowChromeProps::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .resize_handles(ResizeHandlePolicy::Enabled { size: 5.0 })
      .metrics();
    let mut maximized = window_info();
    maximized.is_maximized = true;
    let mut fullscreen = window_info();
    fullscreen.is_full_screen = true;

    for window in [maximized, fullscreen] {
      assert_eq!(metrics.resize_inset(window), 0.0);
      assert_eq!(metrics.content_x(window), 0.0);
      assert_eq!(metrics.content_width(window), 400.0);
      assert_eq!(
        metrics.content_height(window),
        if cfg!(target_os = "macos") { 272.0 } else { 264.0 }
      );
    }
  }

  #[test]
  fn disabled_resize_handles_do_not_inset_content() {
    let metrics = WindowChromeProps::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .resize_handles(ResizeHandlePolicy::Disabled)
      .metrics();
    let window = window_info();

    assert_eq!(metrics.resize_inset(window), 0.0);
    assert_eq!(metrics.content_width(window), 400.0);
    assert_eq!(
      metrics.content_height(window),
      if cfg!(target_os = "macos") { 272.0 } else { 264.0 }
    );
  }

  #[test]
  fn inset_chrome_separates_client_layers_from_resize_edges() {
    let root = mounted_chrome(false, ResizeHandlePlacement::Inset).node;
    assert_eq!(
      root.background_color(),
      Some(BackgroundColor::from(PaletteColor::Muted))
    );
    let expected_inset = crate::node::SpacingValue::from(RESIZE_HANDLE_SIZE);
    let no_top_inset = crate::node::SpacingValue::default();
    let content_layer = &root.children[0];
    assert_eq!(content_layer.padding.left, expected_inset);
    assert_eq!(content_layer.padding.top, no_top_inset);
    assert_eq!(content_layer.padding.right, expected_inset);
    assert_eq!(content_layer.padding.bottom, expected_inset);

    let chrome_overlay = &root.children[1].modal_declaration.as_ref().unwrap().node;
    let client_overlay = &chrome_overlay.children[0];
    assert_eq!(client_overlay.padding.left, expected_inset);
    assert_eq!(client_overlay.padding.top, no_top_inset);
    assert_eq!(client_overlay.padding.right, expected_inset);
    assert_eq!(client_overlay.padding.bottom, expected_inset);
    assert_eq!(chrome_overlay.children[1..].iter().map(with_a_cursor).sum::<usize>(), 8);
  }

  #[test]
  fn mounted_maximized_chrome_has_no_resize_gutter_or_handles() {
    let root = mounted_chrome(true, ResizeHandlePlacement::Inset).node;
    let no_inset = crate::node::SpacingValue::from(0.0);
    let content_layer = &root.children[0];
    assert_eq!(content_layer.padding.left, no_inset);
    assert_eq!(content_layer.padding.right, no_inset);
    assert_eq!(content_layer.padding.bottom, no_inset);

    let chrome_overlay = &root.children[1].modal_declaration.as_ref().unwrap().node;
    let client_overlay = &chrome_overlay.children[0];
    assert_eq!(client_overlay.padding.left, no_inset);
    assert_eq!(client_overlay.padding.right, no_inset);
    assert_eq!(client_overlay.padding.bottom, no_inset);
    assert_eq!(chrome_overlay.children[1..].iter().map(with_a_cursor).sum::<usize>(), 0);
  }

  #[test]
  fn overlay_chrome_keeps_full_content_and_all_resize_handles() {
    let root = mounted_chrome(false, ResizeHandlePlacement::Overlay).node;
    let no_inset = crate::node::SpacingValue::from(0.0);
    let content_layer = &root.children[0];
    assert_eq!(content_layer.padding.left, no_inset);
    assert_eq!(content_layer.padding.right, no_inset);
    assert_eq!(content_layer.padding.bottom, no_inset);

    let chrome_overlay = &root.children[1].modal_declaration.as_ref().unwrap().node;
    assert_eq!(chrome_overlay.children[0].padding.left, no_inset);
    assert_eq!(chrome_overlay.children[1..].iter().map(with_a_cursor).sum::<usize>(), 8);
  }

  #[test]
  fn mounted_chrome_paints_resize_gutter_with_content_background() {
    let window = crate::app::window::Window::new();
    window.set_resolved_size(800.0, 600.0);
    window.set_scale_factor(2.0);
    window.set_decorated(false);
    let mut ctx = Ctx::new().with_window(window);
    let background = Color::from_hex("#0b0e13");

    let root = WindowChrome::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .content(Row::new().background(background))
      .mount(&mut ctx)
      .node;

    assert_eq!(root.color(), Some(background));
  }

  #[test]
  fn explicit_frame_background_overrides_content_background() {
    let window = crate::app::window::Window::new();
    window.set_resolved_size(800.0, 600.0);
    window.set_scale_factor(2.0);
    window.set_decorated(false);
    let mut ctx = Ctx::new().with_window(window);
    let frame_background = Color::from_hex("#20242b");

    let root = WindowChrome::new()
      .mode(WindowChromeMode::AlwaysCustom)
      .frame_background(frame_background)
      .content(Row::new().background("#0b0e13"))
      .mount(&mut ctx)
      .node;

    assert_eq!(root.color(), Some(frame_background));
  }

  #[test]
  fn the_outline_of_the_frame_takes_no_pointer_and_a_window_that_fills_the_screen_has_none() {
    let lines = |window: crate::app::window::Window| {
      window.set_resolved_size(800.0, 600.0);
      window.set_decorated(false);
      let mut ctx = Ctx::new().with_window(window);
      let root = WindowChrome::new()
        .mode(WindowChromeMode::AlwaysCustom)
        .resize_handles(ResizeHandlePolicy::Disabled)
        .border(ChromeBorderPolicy::Visible {
          size: 1.0,
          color: BackgroundColor::Color(Color::from_hex("#252a32")),
        })
        .content(Row::new())
        .mount(&mut ctx)
        .node;
      let chrome_overlay = &root.children[1].modal_declaration.as_ref().unwrap().node;
      chrome_overlay.children[1..]
        .iter()
        .map(|line| line.hit_test_behavior())
        .collect::<Vec<_>>()
    };
    assert_eq!(lines(crate::app::window::Window::new()), [HitTestBehavior::None]);
    let maximized = crate::app::window::Window::new();
    maximized.set_maximized(true);
    assert!(lines(maximized).is_empty());
    let full_screen = crate::app::window::Window::new();
    full_screen.set_full_screen(true);
    assert!(lines(full_screen).is_empty());
  }

  /// A chrome whose bar holds `leading`, or draws it itself, and which counts its renders.
  #[derive(Clone)]
  struct Barred {
    leading: Arc<dyn Fn(&mut Ctx) -> Element + Send + Sync>,
    drawn: bool,
    renders: Arc<std::sync::atomic::AtomicUsize>,
  }

  impl PartialEq for Barred {
    fn eq(&self, other: &Self) -> bool {
      Arc::ptr_eq(&self.leading, &other.leading)
    }
  }

  impl crate::app::component::DevtoolsInspectable for Barred {}

  struct Host;

  impl Component for Host {
    type Props = Barred;

    fn create(_ctx: &mut Ctx) -> Self {
      Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
      let props = ctx.props::<Barred>().clone();
      props.renders.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
      let leading = (props.leading)(ctx);
      let bar = if props.drawn {
        let leading = Mutex::new(leading);
        ChromeTitleBar::new().draw(move |window, _| {
          Row::new()
            .child(leading.lock().unwrap().clone())
            .child(super::super::Text::new(&format!("{} wide", window.logical_width())))
            .into()
        })
      } else {
        ChromeTitleBar::new().leading(leading)
      };
      WindowChrome::new()
        .mode(WindowChromeMode::AlwaysCustom)
        .title_bar(bar)
        .content(Row::new())
        .mount(ctx)
    }
  }

  struct Shown {
    app: crate::app::App,
    tree: crate::app::Tree,
    renders: Arc<std::sync::atomic::AtomicUsize>,
  }

  impl Shown {
    fn of(drawn: bool, leading: impl Fn(&mut Ctx) -> Element + Send + Sync + 'static) -> Self {
      let (mut app, mut tree) = (crate::app::App::new(), crate::app::Tree::new());
      tree.resize(800, 600);
      let renders = Arc::default();
      tree.mount_root::<Host>(
        &mut app,
        Barred {
          leading: Arc::new(leading),
          drawn,
          renders: Arc::clone(&renders),
        },
      );
      let mut shown = Self { app, tree, renders };
      shown.pass();
      shown
    }

    fn pass(&mut self) {
      for _ in 0..3 {
        self.tree.pass_headless(&mut self.app);
      }
    }

    fn renders(&self) -> usize {
      self.renders.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn middle(&mut self, id: &str) -> (f32, f32) {
      let bounds = self.tree.get_element_by_id_mut(id).unwrap().bounds().unwrap();
      (bounds.x + bounds.width / 2.0, bounds.y + bounds.height / 2.0)
    }

    /// Whether a press at the point asked the window for `command`.
    fn press_asks(&mut self, (x, y): (f32, f32), button: MouseButton, command: WindowCommand) -> bool {
      self.tree.window().take_commands();
      self.tree.mouse_down(x, y, button);
      let asked = self.tree.window().take_commands().contains(&command);
      self.tree.mouse_up(x, y, button);
      asked
    }
  }

  #[test]
  fn a_press_that_an_element_of_the_bar_takes_does_not_move_the_window() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::super::{Button, Text, TextInput};

    let clicks = Arc::new(AtomicUsize::new(0));
    let clicked = clicks.clone();
    for drawn in [false, true] {
      let clicked = clicked.clone();
      let mut shown = Shown::of(drawn, move |ctx| {
        let clicked = clicked.clone();
        let name = Text::new("Notes").id("name");
        let name = crate::ui::Tooltip::new("All of them").mount(ctx, name);
        Row::new()
          .spacing(10.0)
          .child(Button::new("Menu").id("menu").on_click(move |_: MouseEvent| {
            clicked.fetch_add(1, Ordering::Relaxed);
          }))
          .child(
            TextInput::new(crate::core::Signal::new(String::new()))
              .id("find")
              .width(100.0),
          )
          .child(name)
          .child(
            Row::new()
              .size(20.0, 20.0)
              .id("heard")
              .on_mouse_down(|_: MouseEvent| {}),
          )
          .into()
      });
      for (id, moves) in [("menu", false), ("find", false), ("heard", false), ("name", true)] {
        let at = shown.middle(id);
        assert_eq!(
          shown.press_asks(at, MouseButton::Left, WindowCommand::StartDrag),
          moves,
          "{id}"
        );
      }
      assert!(shown.press_asks((600.0, 10.0), MouseButton::Left, WindowCommand::StartDrag));
      let menu = shown.middle("menu");
      assert!(
        shown.press_asks(menu, MouseButton::Right, WindowCommand::ShowSystemMenu),
        "a right press is not the button's"
      );
    }
    assert_eq!(clicks.load(Ordering::Relaxed), 2, "the button's press is a click");
  }

  #[test]
  fn what_mounts_the_chrome_renders_for_no_move_and_only_a_bar_that_draws_itself_for_its_size() {
    for (drawn, more) in [(false, 0), (true, 2)] {
      let mut shown = Shown::of(drawn, |_| Row::new().into());
      let before = shown.renders();
      for x in 1..=10 {
        shown.tree.set_window_position(x, 0);
        shown.pass();
      }
      assert_eq!(shown.renders(), before, "drawn: {drawn}");
      shown.tree.resize(700, 600);
      shown.pass();
      shown.tree.window().set_focused(false);
      shown.pass();
      assert_eq!(shown.renders(), before + more, "drawn: {drawn}");
      let says = |element: &mut crate::app::Tree, text: &'static str| {
        element
          .find_element(move |element| element.text_content() == Some(text))
          .is_some()
      };
      assert_eq!(says(&mut shown.tree, "700 wide"), drawn);

      let before = shown.renders();
      shown.tree.window().set_maximized(true);
      shown.pass();
      assert!(
        shown.renders() > before,
        "the frame is another one for a maximized window"
      );
    }
  }

  #[test]
  fn a_double_press_of_the_bar_maximizes_though_the_first_brought_the_window_to_the_front() {
    let mut shown = Shown::of(false, |_| Row::new().into());
    shown.tree.window().set_focused(false);
    shown.pass();
    let at = (400.0, 10.0);
    assert!(shown.press_asks(at, MouseButton::Left, WindowCommand::StartDrag));
    shown.tree.window().set_focused(true);
    shown.pass();
    assert!(shown.press_asks(at, MouseButton::Left, WindowCommand::SetMaximized(true)));
  }

  #[test]
  fn mounted_chrome_hides_the_compositor_border_once() {
    let window = crate::app::window::Window::new();
    window.set_resolved_size(800.0, 600.0);
    window.set_decorated(false);
    let mut ctx = Ctx::new().with_window(window.clone());
    let chrome = || WindowChrome::new().mode(WindowChromeMode::AlwaysCustom);

    chrome().mount(&mut ctx);
    assert_eq!(
      window.take_commands(),
      vec![WindowCommand::SetBorderColor(WindowBorderColor::None)]
    );

    // The shell records the applied border; later mounts leave it alone.
    window.set_border_color(WindowBorderColor::None);
    chrome().mount(&mut ctx);
    assert_eq!(window.take_commands(), vec![]);
  }

  #[test]
  fn chrome_builder_collects_overlays() {
    let chrome = WindowChrome::new()
      .overlay(Element::new())
      .overlays([Element::new(), Element::new()]);

    assert_eq!(chrome.overlays.len(), 3);
  }
}
