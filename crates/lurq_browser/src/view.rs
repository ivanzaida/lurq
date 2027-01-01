use std::{
  path::PathBuf,
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use lurq::{
  app::{
    component::{Component, DevtoolsInspectable, IntoComponent},
    ctx::{Ctx, FocusHandle},
    events::{
      DragEvent, FileDragEvent, FileDropEvent, ImeCursorArea, ImeEvent, KeyboardEvent, MouseButton, MouseButtonMask,
      MouseEvent, PointerKind, ScrollEvent, TextComposer, TouchEvent,
    },
  },
  components::{self, Row, Stack},
  core::{ElementRect, ElementRef, VisibilityObserver, VisibilityOptions},
  node::{CursorIcon, Element, dimension::Dimension},
};
use lurq_browser_engine::{Button, Dragged, Finger, FrameSink, InWindow, Input, Key, Modifiers, Mouse};

use crate::{
  Touch, WebPage,
  over::{self, Place},
  sink::{Picture, ShownIn, ViewId, Watched, Window},
};

const DOUBLE: (Duration, i32) = (Duration::from_millis(500), 4);
/// A wheel's notch in lurq and in Windows.
const NOTCH: (f32, f32) = (40.0, 120.0);
/// Chromium scrolls 100 pixels per 120.
const TRAVEL: f32 = 1.2;

#[derive(Clone, PartialEq)]
pub struct WebView {
  page: WebPage,
  captures_keys: bool,
  shows_agent: bool,
  shows_stuck: bool,
}

impl WebView {
  pub fn new(page: &WebPage) -> Self {
    Self {
      page: page.clone(),
      captures_keys: true,
      shows_agent: true,
      shows_stuck: true,
    }
  }

  /// Whether it is said over the page that it does not answer, with the button that stops it. An app that says it
  /// elsewhere goes by `WebPage::life` and `WebPage::stop`.
  pub fn shows_stuck(mut self, shows: bool) -> Self {
    self.shows_stuck = shows;
    self
  }

  /// Whether it is shown over the page that an agent works there, with the button by which a person takes it over. An
  /// app that shows it elsewhere goes by `WebPage::at_work`.
  pub fn shows_agent(mut self, shows: bool) -> Self {
    self.shows_agent = shows;
    self
  }

  /// Whether the focused page takes every key of the window, the app's shortcuts too. It does unless told.
  pub fn captures_keys(mut self, captures: bool) -> Self {
    self.captures_keys = captures;
    self
  }
}

impl DevtoolsInspectable for WebView {}

impl IntoComponent for WebView {
  type Component = WebViewHost;

  fn into_props(self) -> Self {
    self
  }
}

pub struct WebViewHost {
  area: ElementRef,
  /// The page the composer is for, as last rendered.
  shown: Arc<Mutex<WebPage>>,
  view: ViewId,
  _in_view: VisibilityObserver,
  composer: TextComposer,
  hand: Arc<Mutex<Hand>>,
  /// What the page asks, drawn over it.
  asks: ElementRef,
  focus: FocusHandle,
}

/// Tab goes on from the page's last stop to what follows the page in the window.
struct GoesOn;

impl PartialEq for To {
  fn eq(&self, other: &Self) -> bool {
    self.page == other.page
  }
}

impl DevtoolsInspectable for To {}

impl Component for GoesOn {
  type Props = To;

  fn create(ctx: &mut Ctx) -> Self {
    let to = ctx.props::<To>().clone();
    let leaves = to.page.0.said.leaves.clone();
    ctx.watch(&leaves, move |(_, back)| {
      let mut hand = to.hand.lock().unwrap();
      if hand.has_focus {
        hand.tab = Some(*back);
        to.focus.tab(*back);
      }
    });
    Self
  }

  fn render(&self, _ctx: &mut Ctx) -> impl Into<Element> {
    Row::new().absolute(0.0, 0.0, Dimension::Px(0.0), Dimension::Px(0.0))
  }
}

/// Where the page is found by what reads the screen: in the window of the view that shows it.
pub(crate) struct Stands {
  by: ViewId,
  window: Window,
  _in: InWindow,
  _watched: Watched,
}

/// The page is no longer in this view, and may be in another already.
fn leave(page: &WebPage, view: ViewId) {
  let stood = page.0.stands.lock().unwrap().take_if(|stands| stands.by == view);
  drop(stood);
  let left = page.0.sink.shown_in.lock().unwrap().take_if(|shown| shown.by == view);
  if left.is_some() {
    page.has_focus(None);
    page.0.over.is_unseen();
  }
  page.0.page.look();
}

impl Drop for WebViewHost {
  fn drop(&mut self) {
    leave(&self.shown.lock().unwrap(), self.view);
  }
}

fn stand(page: &WebPage, by: ViewId, window: Window) {
  let mut stands = page.0.stands.lock().unwrap();
  if stands
    .as_ref()
    .is_none_or(|stands| stands.by != by || stands.window != window)
  {
    let place = InWindow::new(&page.0.page, window.number());
    *stands = place.map(|place| Stands {
      by,
      _in: place,
      _watched: window.watch(&page.0.page),
      window,
    });
  }
}

#[derive(Default)]
struct Hand {
  scale: f64,
  held: Option<Button>,
  at: Option<(i32, i32)>,
  pressed: Option<(Instant, (i32, i32), Button)>,
  /// Tab, with Shift or not, is on its way through the window, and may come to the page.
  tab: Option<bool>,
  has_focus: bool,
}

impl Component for WebViewHost {
  type Props = WebView;

  fn create(ctx: &mut Ctx) -> Self {
    let (area, shown) = (
      ctx.element_ref(),
      Arc::new(Mutex::new(ctx.props::<WebView>().page.clone())),
    );
    let into = Arc::clone(&shown);
    let composer = TextComposer::new(&area, move |event| {
      let page = into.lock().unwrap().clone();
      page.0.hands.person_is_in(Touch::Text);
      let input = match event {
        ImeEvent::Preedit { text, .. } => Input::Composition(text),
        ImeEvent::Commit(text) => Input::Text(text),
        _ => return,
      };
      page.0.page.input(input);
    });
    let (of, view) = (Arc::clone(&shown), ViewId::new());
    let in_view = area.observe_visibility(VisibilityOptions::new(), move |seen| {
      let page = of.lock().unwrap().clone();
      if let Some(shown) = page.0.sink.shown_in.lock().unwrap().as_mut()
        && shown.by == view
      {
        shown.in_view = seen.visible;
      }
      page.0.page.look();
    });
    let (hand, focus) = (Arc::<Mutex<Hand>>::default(), ctx.focus_handle());
    Self {
      area,
      shown,
      view,
      _in_view: in_view,
      composer,
      hand,
      asks: ctx.element_ref(),
      focus,
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let WebView {
      page,
      captures_keys,
      shows_agent,
      shows_stuck,
    } = ctx.props::<WebView>().clone();
    let to = To {
      page: page.clone(),
      area: self.area.clone(),
      hand: Arc::clone(&self.hand),
      composer: self.composer.clone(),
      asks: self.asks.clone(),
      focus: self.focus.clone(),
    };
    let (watched, window, view, hand) = (page.clone(), ctx.window(), self.view, Arc::clone(&self.hand));
    let show = move |rect: ElementRect| {
      if let Some(window) = window.raw_window_handle().and_then(Window::of) {
        let mut shown = watched.0.sink.shown_in.lock().unwrap();
        if shown.as_ref().is_none_or(|shown| shown.by != view) {
          // The element itself cannot be asked while it tells where it is.
          watched.has_focus(Some(hand.lock().unwrap().has_focus));
        }
        *shown = Some(ShownIn {
          by: view,
          window: window.clone(),
          x: rect.x,
          y: rect.y,
          width: rect.width,
          height: rect.height,
          in_view: shown.as_ref().is_none_or(|shown| shown.by != view || shown.in_view),
        });
        drop(shown);
        stand(&watched, view, window);
        watched.0.page.look();
      }
    };
    let before = std::mem::replace(&mut *self.shown.lock().unwrap(), page.clone());
    if before != page {
      leave(&before, view);
      // The box is as it was, so nothing else tells of it.
      show(self.area.bounds());
    }
    self.area.observe_rect(show);
    let on = || to.clone();
    let (down, up, moved, leave, wheel, drag, end, key_down, key_up) =
      (on(), on(), on(), on(), on(), on(), on(), on(), on());
    let (begun, touched, lifted, taken) = (on(), on(), on(), on());
    let (entered, over, left, dropped, focused, blurred) = (on(), on(), on(), on(), on(), on());
    let area = Row::new()
      .child(ctx.mount::<Pixels>(WebView::new(&page)))
      .ref_element(self.area.clone())
      .width(Dimension::Pct(100.0))
      .height(Dimension::Pct(100.0))
      .cursor(cursor(page.0.said.cursor.get()))
      .describe("a11y_role", "document")
      .describe("a11y_name", page.title().get())
      .focusable(true)
      // Of WebKit Tab would not come out again.
      .tab_index(if cfg!(windows) { 0 } else { -1 })
      .captures_keys(captures_keys && self.area.focus_signal().get())
      .start_drag_buttons(MouseButtonMask::ANY)
      .on_mouse_down(move |event: MouseEvent| down.press(&event))
      .on_mouse_up(move |event: MouseEvent| up.release((event.x, event.y), modifiers_of(&event)))
      .on_mouse_move(move |event: MouseEvent| moved.moved((event.x, event.y), modifiers_of(&event)))
      .on_mouse_leave(move || leave.leave())
      .on_wheel(move |event: ScrollEvent| wheel.wheel(&event))
      // A drag keeps the pointer past the element's edges.
      .on_drag_move(move |event: DragEvent| drag.moved((event.x, event.y), Modifiers::default()))
      .on_drag_end(move |event: DragEvent| end.release((event.x, event.y), Modifiers::default()))
      .on_key_down(move |event: KeyboardEvent| key_down.key(&event, true))
      .on_key_up(move |event: KeyboardEvent| key_up.key(&event, false))
      .composes_into(&self.composer)
      .on_focus(move || focused.comes())
      .on_blur(move || blurred.goes())
      .on_touch_start(move |event: TouchEvent| begun.touch(&event, Finger::Down))
      .on_touch_move(move |event: TouchEvent| touched.touch(&event, Finger::Move))
      .on_touch_end(move |event: TouchEvent| lifted.touch(&event, Finger::Up))
      .on_touch_cancel(move |event: TouchEvent| taken.touch(&event, Finger::Cancel))
      .on_file_drag_enter(move |event: FileDragEvent| {
        entered.drag(
          (event.x, event.y),
          Dragged::Enter(event.paths.paths().map(PathBuf::from).collect()),
        );
      })
      .on_file_drag_over(move |event: FileDragEvent| {
        over.drag((event.x, event.y), Dragged::Over);
      })
      .on_file_drag_leave(move || left.drag((0.0, 0.0), Dragged::Leave))
      .on_file_drop(move |event: FileDropEvent| dropped.drag((event.x, event.y), Dragged::Drop));
    let place = Place {
      page: page.clone(),
      anchor: self.area.clone(),
      asks: self.asks.clone(),
      focus: self.focus.clone(),
      shows_stuck,
    };
    let full = Dimension::Pct(100.0);
    // Made anew for another page.
    let goes_on = ctx.mount_keyed::<GoesOn>(&format!("{:p}", Arc::as_ptr(&page.0)), to.clone());
    // Of a stack: what is over the page takes its presses from it.
    Stack::new()
      .width(full)
      .height(full)
      .child(area)
      .child(goes_on)
      .with_children(over::mount(ctx, place, shows_agent))
  }
}

/// Apart from the input, for a new size of the page is a new picture.
struct Pixels;

impl Component for Pixels {
  type Props = WebView;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  #[allow(
    deprecated,
    reason = "`ui::Picture` is for pictures that load, and has a look of the theme's"
  )]
  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let full = Dimension::Pct(100.0);
    match ctx.props::<WebView>().page.0.sink.picture.get() {
      Some(Picture { data, sides }) => {
        let picture = components::Image::new(data).width(full).height(full);
        match sides {
          None => Element::from(picture),
          Some((width, height)) => {
            let as_large = Row::new().absolute(0.0, 0.0, Dimension::Px(width), Dimension::Px(height));
            let all = Row::new().width(full).height(full).clip();
            all.child(as_large.child(picture)).into()
          }
        }
      }
      None => Row::new().width(full).height(full).into(),
    }
  }
}

#[derive(Clone)]
struct To {
  page: WebPage,
  area: ElementRef,
  hand: Arc<Mutex<Hand>>,
  composer: TextComposer,
  asks: ElementRef,
  focus: FocusHandle,
}

fn modifiers_of(event: &MouseEvent) -> Modifiers {
  Modifiers {
    shift: event.shift,
    ctrl: event.ctrl,
    alt: event.alt,
    meta: event.meta,
  }
}

impl To {
  fn point(&self, (x, y): (f32, f32)) -> (i32, i32) {
    let scale = self.page.0.sink.scale() as f32;
    (
      ((x - self.area.x()) * scale).floor() as i32,
      ((y - self.area.y()) * scale).floor() as i32,
    )
  }

  fn send(&self, (x, y): (i32, i32), held: Option<Button>, modifiers: Modifiers, what: Mouse) {
    self.page.0.page.input(Input::Mouse {
      x,
      y,
      held,
      modifiers,
      what,
    });
  }

  fn press(&self, event: &MouseEvent) {
    let button = match event.button {
      MouseButton::Left => Button::Left,
      MouseButton::Right => Button::Right,
      MouseButton::Middle => Button::Middle,
      _ => return,
    };
    self.page.0.hands.person_is_in(Touch::Press);
    let at = self.point((event.x, event.y));
    let mut hand = self.hand.lock().unwrap();
    // The left one takes the focus here by itself.
    if button != Button::Left && !hand.has_focus {
      self.focus.focus(&self.area);
    }
    let near = |a: i32, b: i32| (a - b).abs() <= DOUBLE.1;
    let double = hand.pressed.is_some_and(|(when, place, before)| {
      before == button && when.elapsed() <= DOUBLE.0 && near(place.0, at.0) && near(place.1, at.1)
    });
    hand.pressed = (!double).then(|| (Instant::now(), at, button));
    hand.held = Some(button);
    hand.at = Some(at);
    self.send(at, Some(button), modifiers_of(event), Mouse::Down { button, double });
  }

  /// Called by the element, by the drag's end, or by both.
  fn release(&self, point: (f32, f32), modifiers: Modifiers) {
    let at = self.point(point);
    let mut hand = self.hand.lock().unwrap();
    if let Some(button) = hand.held.take() {
      hand.at = Some(at);
      drop(hand);
      self.page.0.hands.person_is_in(Touch::Press);
      self.send(at, None, modifiers, Mouse::Up { button });
      self.follow_caret();
    }
  }

  fn comes(&self) {
    let tab = {
      let mut hand = self.hand.lock().unwrap();
      hand.has_focus = true;
      hand.tab.take()
    };
    // The page stands still until it is answered.
    if self.page.0.over.is_asking() {
      return self.focus.focus_visible(&self.asks);
    }
    self.page.has_focus(Some(true));
    if let Some(back) = tab {
      self.page.0.page.enter(back);
    }
    self.follow_caret();
  }

  fn goes(&self) {
    self.hand.lock().unwrap().has_focus = false;
    self.page.0.page.dismiss();
    self.page.has_focus(Some(false));
  }

  /// The page is asked where its caret is for the candidate window of an input method.
  fn follow_caret(&self) {
    let (composer, scale) = (self.composer.clone(), self.page.0.sink.scale());
    self.page.0.page.caret().then(move |caret| {
      if let Ok(Some([x, y, width, height])) =
        caret.map(|caret| caret.map(|caret| caret.map(|side| (side / scale) as f32)))
      {
        composer.set_caret(ImeCursorArea { x, y, width, height });
      }
    });
  }

  fn touch(&self, event: &TouchEvent, what: Finger) {
    self.page.0.hands.person_is_in(Touch::Finger);
    // The page makes its own clicks and scrolling of it.
    event.prevent_default();
    let (x, y) = self.point((event.x, event.y));
    self.page.0.page.input(Input::Touch {
      x,
      y,
      id: event.id as u32,
      pen: event.pointer_kind == PointerKind::Pen,
      pressure: event.force,
      what,
    });
    if what == Finger::Up {
      self.follow_caret();
    }
  }

  fn drag(&self, point: (f32, f32), what: Dragged) {
    // What is taken away again does nothing there.
    if what != Dragged::Leave {
      self.page.0.hands.person_is_in(Touch::Drag);
    }
    let (x, y) = self.point(point);
    self.page.0.page.input(Input::Drag { x, y, what });
  }

  fn moved(&self, point: (f32, f32), modifiers: Modifiers) {
    let at = self.point(point);
    let mut hand = self.hand.lock().unwrap();
    // A window taken to a monitor of another scale keeps its logical size, so its rect tells nothing.
    let scale = self.page.0.sink.scale();
    if hand.scale != scale {
      hand.scale = scale;
      self.page.0.page.look();
    }
    if hand.at.replace(at) != Some(at) {
      let held = hand.held;
      drop(hand);
      // A pointer that only passes is over the page and not in it.
      if held.is_some() {
        self.page.0.hands.person_is_in(Touch::Press);
      }
      self.send(at, held, modifiers, Mouse::Move);
    }
  }

  fn leave(&self) {
    let mut hand = self.hand.lock().unwrap();
    if hand.held.is_none() && hand.at.take().is_some() {
      self.send((0, 0), None, Modifiers::default(), Mouse::Leave);
    }
  }

  fn wheel(&self, event: &ScrollEvent) {
    event.prevent_default();
    let by = if event.notched { NOTCH.1 / NOTCH.0 } else { TRAVEL };
    let (x, y) = ((event.delta_x * by).round() as i32, (event.delta_y * by).round() as i32);
    if (x, y) != (0, 0) {
      self.page.0.hands.person_is_in(Touch::Wheel);
      let modifiers = Modifiers {
        shift: event.shift,
        ctrl: event.ctrl,
        alt: event.alt,
        meta: event.meta,
      };
      // lurq's horizontal wheel has the opposite sign.
      self.send(
        self.point((event.x, event.y)),
        None,
        modifiers,
        Mouse::Wheel { x: -x, y },
      );
    }
  }

  fn key(&self, event: &KeyboardEvent, down: bool) {
    // Every key of the window is told, whatever has the focus.
    if !event.focus_within {
      self.hand.lock().unwrap().tab = (down && event.key == "Tab").then_some(event.shift);
      return;
    }
    event.prevent_default();
    self.page.0.hands.person_is_in(Touch::Key);
    self.page.0.page.input(Input::Key(Key {
      key: event.key.clone(),
      code: event.code.clone(),
      down,
      modifiers: Modifiers {
        shift: event.shift,
        ctrl: event.ctrl,
        alt: event.alt,
        meta: event.meta,
      },
    }));
    if !down && !self.composer.is_composing() {
      self.follow_caret();
    }
  }
}

/// `IDC_ARROW`.
pub(crate) const ARROW: u32 = 32512;

fn cursor(number: u32) -> CursorIcon {
  match number {
    0 => CursorIcon::None,
    32513 => CursorIcon::Text,
    32514 => CursorIcon::Wait,
    32515 => CursorIcon::Crosshair,
    32642 => CursorIcon::NwseResize,
    32643 => CursorIcon::NeswResize,
    32644 => CursorIcon::EwResize,
    32645 => CursorIcon::NsResize,
    32646 => CursorIcon::Move,
    32648 => CursorIcon::NotAllowed,
    32649 => CursorIcon::Pointer,
    32650 => CursorIcon::Progress,
    32651 => CursorIcon::Help,
    _ => CursorIcon::Default,
  }
}
