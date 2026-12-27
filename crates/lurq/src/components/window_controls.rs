use std::sync::Arc;

use crate::{
  app::{
    events::MouseEvent,
    theme::{PaletteColor, TypographyStyle},
    window::WindowHandle,
  },
  components::{Row, Text},
  layout::{Alignment, layout_kind::Justify},
  node::{BackgroundColor, CursorIcon, Element, Style, TextColor, WindowControl, color::Color, dimension::Dimension},
};

const WINDOWS_CONTROL_WIDTH: f32 = 46.0;

/// Standard window controls rendered at the trailing edge of a [`ChromeTitleBar`](super::ChromeTitleBar).
///
/// Windows-style controls are styleable per control (content and colors) and share a button size.
/// macOS-style controls draw traffic lights colored by [`TrafficLightColors`].
#[derive(Clone)]
pub struct WindowControls {
  style: WindowControlStyle,
  on_close: Option<Arc<dyn Fn() + Send + Sync>>,
  button_width: f32,
  button_height: Option<f32>,
  minimize: WindowControlButton,
  maximize: WindowControlButton,
  restore: WindowControlButton,
  close: WindowControlButton,
  traffic_lights: TrafficLightColors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControlStyle {
  Platform,
  Windows,
  Macos,
  Hidden,
}

/// The action a Windows-style control performs. `Maximize` is shown while the window is restored and
/// `Restore` while it is maximized; both occupy the middle slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowControlKind {
  Minimize,
  Maximize,
  Restore,
  Close,
}

/// What a Windows-style control draws in its center.
#[derive(Clone)]
pub enum WindowControlContent {
  /// A text glyph in a theme typography role, e.g. an icon-font code point with a
  /// `TypographyStyle::extra("icon")` role that selects the icon font and size.
  Glyph {
    glyph: Arc<str>,
    typography: TypographyStyle,
  },
  /// App-built content such as an SVG or icon component. The supplier receives the control's
  /// configured foreground color.
  Element(Arc<dyn Fn(TextColor) -> Element + Send + Sync>),
}

/// Colors of one Windows-style control. Hover and active are background colors applied through the
/// node's hovered/active state styles; the foreground is the same in every state unless
/// [`WindowControls::hover_foreground`] gives the control another under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowControlColors {
  pub foreground: TextColor,
  pub background: BackgroundColor,
  pub hover_background: BackgroundColor,
  pub active_background: BackgroundColor,
}

/// Traffic-light fills for macOS-style controls. Hover keeps the fill; active uses the `*_active` color.
///
/// Defaults are the macOS 11+ (Big Sur and later) values sampled from the system controls:
/// close `#FF5F57`, minimize `#FEBC2E`, zoom `#28C840`. Apple does not publish these values. They are the
/// platform's own colors, the same in every theme and appearance, and so are literals and not roles of the theme.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficLightColors {
  pub close: BackgroundColor,
  pub close_active: BackgroundColor,
  pub minimize: BackgroundColor,
  pub minimize_active: BackgroundColor,
  pub zoom: BackgroundColor,
  pub zoom_active: BackgroundColor,
}

#[derive(Clone)]
struct WindowControlButton {
  content: WindowControlContent,
  colors: WindowControlColors,
  /// The foreground under the pointer and while pressed, when it is not the one at rest.
  hover_foreground: Option<TextColor>,
}

impl Default for WindowControls {
  fn default() -> Self {
    Self::new()
  }
}

impl WindowControls {
  pub fn new() -> Self {
    let default_colors = WindowControlColors::default();
    let button = |glyph: &str, colors: &WindowControlColors| WindowControlButton {
      content: WindowControlContent::glyph(glyph, TypographyStyle::Caption),
      colors: colors.clone(),
      hover_foreground: None,
    };
    Self {
      style: WindowControlStyle::Platform,
      on_close: None,
      button_width: WINDOWS_CONTROL_WIDTH,
      button_height: None,
      minimize: button("-", &default_colors),
      maximize: button("□", &default_colors),
      restore: button("▢", &default_colors),
      close: WindowControlButton {
        // Its cross is white on its red.
        hover_foreground: Some(PaletteColor::DestructiveForeground.into()),
        ..button("x", &WindowControlColors::close())
      },
      traffic_lights: TrafficLightColors::default(),
    }
  }

  pub fn style(mut self, style: WindowControlStyle) -> Self {
    self.style = style;
    self
  }

  /// Called as the close button is pressed. The window is asked to close after it, as by its system's own button:
  /// a handler of [`WindowHandle::on_close_requested`] may keep it open.
  pub fn on_close(mut self, f: impl Fn() + Send + Sync + 'static) -> Self {
    self.on_close = Some(Arc::new(f));
    self
  }

  /// Width of each Windows-style control. Defaults to 46.
  pub fn button_width(mut self, width: f32) -> Self {
    self.button_width = width.max(0.0);
    self
  }

  /// Height of each Windows-style control. Defaults to the title-bar height.
  pub fn button_height(mut self, height: f32) -> Self {
    self.button_height = Some(height.max(0.0));
    self
  }

  pub fn button_size(self, width: f32, height: f32) -> Self {
    self.button_width(width).button_height(height)
  }

  /// Replaces what one Windows-style control draws.
  pub fn content(mut self, kind: WindowControlKind, content: WindowControlContent) -> Self {
    self.button_mut(kind).content = content;
    self
  }

  /// Sets the colors of every Windows-style control, including close.
  pub fn colors(mut self, colors: WindowControlColors) -> Self {
    for kind in WindowControlKind::ALL {
      self.button_mut(kind).colors = colors.clone();
    }
    self
  }

  /// Sets the colors of one Windows-style control.
  pub fn control_colors(mut self, kind: WindowControlKind, colors: WindowControlColors) -> Self {
    self.button_mut(kind).colors = colors;
    self
  }

  /// Sets the foreground of every Windows-style control.
  pub fn foreground(mut self, color: impl Into<TextColor>) -> Self {
    let color = color.into();
    self.update_colors(|colors| colors.foreground = color.clone());
    self
  }

  /// Sets the foreground one Windows-style control has under the pointer and
  /// while pressed: a close control that turns white on its red. A glyph
  /// follows it, and so does content of [`WindowControlContent::element`]
  /// that names no color of its own; content drawn in the color its supplier
  /// was given keeps that color.
  pub fn hover_foreground(mut self, kind: WindowControlKind, color: impl Into<TextColor>) -> Self {
    self.button_mut(kind).hover_foreground = Some(color.into());
    self
  }

  /// Sets the resting background of every Windows-style control.
  pub fn background(mut self, color: impl Into<BackgroundColor>) -> Self {
    let color = color.into();
    self.update_colors(|colors| colors.background = color.clone());
    self
  }

  /// Sets the hover background of every Windows-style control, replacing the red close hover.
  pub fn hover_background(mut self, color: impl Into<BackgroundColor>) -> Self {
    let color = color.into();
    self.update_colors(|colors| colors.hover_background = color.clone());
    self
  }

  /// Sets the pressed background of every Windows-style control, replacing the red close press.
  pub fn active_background(mut self, color: impl Into<BackgroundColor>) -> Self {
    let color = color.into();
    self.update_colors(|colors| colors.active_background = color.clone());
    self
  }

  pub fn traffic_lights(mut self, colors: TrafficLightColors) -> Self {
    self.traffic_lights = colors;
    self
  }

  fn button_mut(&mut self, kind: WindowControlKind) -> &mut WindowControlButton {
    match kind {
      WindowControlKind::Minimize => &mut self.minimize,
      WindowControlKind::Maximize => &mut self.maximize,
      WindowControlKind::Restore => &mut self.restore,
      WindowControlKind::Close => &mut self.close,
    }
  }

  fn update_colors(&mut self, mut update: impl FnMut(&mut WindowControlColors)) {
    for kind in WindowControlKind::ALL {
      update(&mut self.button_mut(kind).colors);
    }
  }

  pub(crate) fn render(self, window: &WindowHandle, height: f32) -> Element {
    match self.resolved_style() {
      WindowControlStyle::Platform | WindowControlStyle::Windows => self.render_windows(window, height),
      WindowControlStyle::Macos => self.render_macos(window, height),
      WindowControlStyle::Hidden => Row::new().height(height).into(),
    }
  }

  fn resolved_style(&self) -> WindowControlStyle {
    match self.style {
      WindowControlStyle::Platform if cfg!(target_os = "macos") => WindowControlStyle::Macos,
      WindowControlStyle::Platform => WindowControlStyle::Windows,
      style => style,
    }
  }

  fn render_windows(self, window: &WindowHandle, height: f32) -> Element {
    let minimize_window = window.clone();
    let maximize_window = window.clone();
    let close_window = window.clone();
    let on_close = self.on_close.clone();
    let maximized = window.is_maximized;
    let width = self.button_width;
    let button_height = self.button_height.unwrap_or(height);
    let middle = if maximized { self.restore } else { self.maximize };
    // Each control says which of the window's it is: the shell tells the system (Windows 11 opens its snap layouts
    // over the maximize one).
    Row::new()
      .height(height)
      .align_items(Alignment::Center)
      .child(
        control_button(self.minimize, width, button_height)
          .window_control(WindowControl::Minimize)
          .on_click(move |event: MouseEvent| {
            minimize_window.set_minimized(true);
            event.prevent_default();
            event.stop_immediate_propagation();
          }),
      )
      .child(
        control_button(middle, width, button_height)
          .window_control(WindowControl::Maximize)
          .on_click(move |event: MouseEvent| {
            maximize_window.set_maximized(!maximized);
            event.prevent_default();
            event.stop_immediate_propagation();
          }),
      )
      .child(
        control_button(self.close, width, button_height)
          .window_control(WindowControl::Close)
          .on_click(move |event: MouseEvent| {
            if let Some(on_close) = &on_close {
              on_close();
            }
            close_window.request_close();
            event.prevent_default();
            event.stop_immediate_propagation();
          }),
      )
      .into()
  }

  fn render_macos(self, window: &WindowHandle, height: f32) -> Element {
    let close_window = window.clone();
    let minimize_window = window.clone();
    let maximize_window = window.clone();
    let on_close = self.on_close.clone();
    let maximized = window.is_maximized;
    let lights = self.traffic_lights;

    Row::new()
      .height(height)
      .align_items(Alignment::Center)
      .spacing(0.0)
      .padding_left(8.0)
      .child(
        macos_control_button(lights.close, lights.close_active, WindowControl::Close).on_click(
          move |event: MouseEvent| {
            if let Some(on_close) = &on_close {
              on_close();
            }
            close_window.request_close();
            event.prevent_default();
            event.stop_immediate_propagation();
          },
        ),
      )
      .child(
        macos_control_button(lights.minimize, lights.minimize_active, WindowControl::Minimize).on_click(
          move |event: MouseEvent| {
            minimize_window.set_minimized(true);
            event.prevent_default();
            event.stop_immediate_propagation();
          },
        ),
      )
      .child(
        macos_control_button(lights.zoom, lights.zoom_active, WindowControl::Maximize).on_click(
          move |event: MouseEvent| {
            maximize_window.set_maximized(!maximized);
            event.prevent_default();
            event.stop_immediate_propagation();
          },
        ),
      )
      .into()
  }
}

impl WindowControlKind {
  pub const ALL: [Self; 4] = [Self::Minimize, Self::Maximize, Self::Restore, Self::Close];
}

/// Which of the window's controls a Windows-style control is to the window: `Maximize` and `Restore` are the one
/// in the middle, which the system knows as the maximize button.
impl From<WindowControlKind> for WindowControl {
  fn from(kind: WindowControlKind) -> Self {
    match kind {
      WindowControlKind::Minimize => Self::Minimize,
      WindowControlKind::Maximize | WindowControlKind::Restore => Self::Maximize,
      WindowControlKind::Close => Self::Close,
    }
  }
}

impl WindowControlContent {
  pub fn glyph(glyph: impl Into<Arc<str>>, typography: impl Into<TypographyStyle>) -> Self {
    Self::Glyph {
      glyph: glyph.into(),
      typography: typography.into(),
    }
  }

  pub fn element(supplier: impl Fn(TextColor) -> Element + Send + Sync + 'static) -> Self {
    Self::Element(Arc::new(supplier))
  }

  fn render(&self, foreground: TextColor) -> Element {
    match self {
      // A glyph names no color: it is drawn in the foreground of its control, which a state changes.
      Self::Glyph { glyph, typography } => Text::new(glyph).variant(*typography).into(),
      Self::Element(supplier) => supplier(foreground),
    }
  }
}

impl Default for WindowControlColors {
  /// The minimize and maximize/restore defaults: the theme's `Foreground` on nothing, on `SecondaryHover` under
  /// the pointer and held down, as the design system's window controls are.
  fn default() -> Self {
    Self {
      foreground: PaletteColor::Foreground.into(),
      background: BackgroundColor::Color(Color::new(0, 0, 0, 0)),
      hover_background: PaletteColor::SecondaryHover.into(),
      active_background: PaletteColor::SecondaryHover.into(),
    }
  }
}

impl WindowControlColors {
  pub fn new(
    foreground: impl Into<TextColor>,
    hover_background: impl Into<BackgroundColor>,
    active_background: impl Into<BackgroundColor>,
  ) -> Self {
    Self {
      foreground: foreground.into(),
      hover_background: hover_background.into(),
      active_background: active_background.into(),
      ..Self::default()
    }
  }

  /// The close-control default: the theme's `Destructive` under the pointer and `DestructiveHover` held down.
  pub fn close() -> Self {
    Self {
      hover_background: PaletteColor::Destructive.into(),
      active_background: PaletteColor::DestructiveHover.into(),
      ..Self::default()
    }
  }

  pub fn background(mut self, color: impl Into<BackgroundColor>) -> Self {
    self.background = color.into();
    self
  }
}

impl Default for TrafficLightColors {
  fn default() -> Self {
    Self {
      close: Color::from_hex("#ff5f57").into(),
      close_active: Color::from_hex("#e2463f").into(),
      minimize: Color::from_hex("#febc2e").into(),
      minimize_active: Color::from_hex("#e0a11b").into(),
      zoom: Color::from_hex("#28c840").into(),
      zoom_active: Color::from_hex("#1ead34").into(),
    }
  }
}

fn control_button(button: WindowControlButton, width: f32, height: f32) -> Row {
  let colors = button.colors;
  let state = |background: BackgroundColor| {
    let style = Style::new().background(background);
    match &button.hover_foreground {
      Some(foreground) => style.foreground(foreground.clone()),
      None => style,
    }
  };
  Row::new()
    .width(width)
    .height(height)
    .align_items(Alignment::Center)
    .justify(Justify::Center)
    .background(colors.background)
    .foreground(colors.foreground.clone())
    .cursor(CursorIcon::Pointer)
    .hovered_style(state(colors.hover_background))
    .active_style(state(colors.active_background))
    .on_mouse_down(|event: MouseEvent| {
      event.prevent_default();
      event.stop_immediate_propagation();
    })
    .child(button.content.render(colors.foreground))
}

fn macos_control_button(color: BackgroundColor, active_color: BackgroundColor, control: WindowControl) -> Row {
  Row::new()
    .window_control(control)
    .width(20.0)
    .height(Dimension::Pct(100.0))
    .align_items(Alignment::Center)
    .justify(Justify::Center)
    .cursor(CursorIcon::Pointer)
    .on_mouse_down(|event: MouseEvent| {
      event.prevent_default();
      event.stop_immediate_propagation();
    })
    .child(
      Row::new()
        .width(12.0)
        .height(12.0)
        .rounded(6.0)
        .background(color.clone())
        .hovered_style(Style::new().background(color))
        .active_style(Style::new().background(active_color)),
    )
}

#[cfg(test)]
mod tests {
  use std::sync::atomic::{AtomicUsize, Ordering};

  use super::*;
  use crate::app::{App, Tree, window::WindowCommand};

  fn closed_by_its_button(style: WindowControlStyle, x: f32) -> (Vec<WindowCommand>, usize) {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let mut tree = Tree::new();
    let window = tree.window().handle();
    window.on_close_requested(|request| request.cancel());
    tree.set_root(
      WindowControls::new()
        .style(style)
        .on_close(move || {
          count.fetch_add(1, Ordering::SeqCst);
        })
        .render(&window, 32.0),
    );
    tree.pass_headless(&mut App::new());
    let _ = tree.window().take_commands();
    tree.mouse_move(x, 16.0);
    tree.mouse_down(x, 16.0, crate::app::events::MouseButton::Left);
    tree.mouse_up(x, 16.0, crate::app::events::MouseButton::Left);
    (tree.window().take_shell_commands(), calls.load(Ordering::SeqCst))
  }

  #[test]
  fn the_close_button_asks_the_handler_of_the_window() {
    for (style, x) in [
      (WindowControlStyle::Windows, WINDOWS_CONTROL_WIDTH * 2.5),
      (WindowControlStyle::Macos, 18.0),
    ] {
      assert_eq!(
        closed_by_its_button(style, x),
        (vec![], 1),
        "{style:?}: a refused close leaves the window open"
      );
    }
  }
}
