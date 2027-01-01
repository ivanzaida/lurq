//! Unchanged components that an element declares (`Element::component`) where the place they stood in leaves with an
//! exit animation: they are there at once where they stand now, and what leaves is drawn with them until it has left
//! (issue #548).

use std::{
  collections::{HashMap, HashSet},
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use lurq::{
  animation::{AnimatableProperty, AnimatableValue, Animation, Keyframes, KeyframesId},
  app::{
    App, Tree,
    component::Component,
    ctx::Ctx,
    events::{MouseButton, ScrollPhase},
  },
  components::{Column, Modal, Popup, Rect, Root, Row, ScrollVertical, Select, TextInput},
  core::{ElementRef, NodeId, Signal},
  layout::{Constraints, Size, quad::QuadContent},
  node::{Element, ElementRef as NodeRef, SelectPartStyle, SelectStyle, color::Color},
};

use crate::support::pointer_click;

const FADE_IN: u16 = 81;
const FADE_OUT: u16 = 82;

const CARD: Color = Color::new(200, 30, 30, 255);
const OTHER: Color = Color::new(30, 200, 30, 255);
/// A card that was counted.
const COUNTED: Color = Color::new(30, 30, 200, 255);

fn fade(id: u16, from: f32, to: f32) -> Keyframes {
  Keyframes::new(KeyframesId::new(id))
    .frame(0.0, |frame| {
      frame.set(AnimatableProperty::Opacity, AnimatableValue::Float(from));
    })
    .frame(1.0, |frame| {
      frame.set(AnimatableProperty::Opacity, AnimatableValue::Float(to));
    })
}

fn exit_in(millis: u64) -> Animation {
  Animation::new(KeyframesId::new(FADE_OUT)).duration_ms(millis).linear()
}

fn exit() -> Animation {
  exit_in(200)
}

/// What the cards of a test share with it.
#[derive(Default)]
struct Book {
  counts: Mutex<HashMap<&'static str, Signal<u32>>>,
  refs: Mutex<HashMap<&'static str, ElementRef>>,
  renders: Mutex<usize>,
}

impl Book {
  fn count(&self, name: &str) {
    let count = self.counts.lock().unwrap()[name].clone();
    count.set(count.get_untracked() + 1);
  }

  fn element(&self, name: &str) -> ElementRef {
    self.refs.lock().unwrap()[name].clone()
  }

  fn renders(&self) -> usize {
    *self.renders.lock().unwrap()
  }
}

#[derive(Clone, lurq::DevtoolsInspectable)]
struct CardProps {
  name: &'static str,
  #[devtools_ignore]
  color: Color,
  /// Fades in as it mounts, and out as it leaves.
  fades: bool,
  #[devtools_ignore]
  book: Arc<Book>,
}

impl PartialEq for CardProps {
  fn eq(&self, other: &Self) -> bool {
    self.name == other.name
  }
}

/// A rectangle that takes the focus, with an id, a ref and a count of its own.
struct Card {
  count: Signal<u32>,
  element: ElementRef,
}

impl Component for Card {
  type Props = CardProps;

  fn create(ctx: &mut Ctx) -> Self {
    let props = ctx.props::<CardProps>().clone();
    let (count, element) = (ctx.signal(0), ElementRef::new());
    props.book.counts.lock().unwrap().insert(props.name, count.clone());
    props.book.refs.lock().unwrap().insert(props.name, element.clone());
    Self { count, element }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let props = ctx.props::<CardProps>().clone();
    *props.book.renders.lock().unwrap() += 1;
    let color = if self.count.get() == 0 { props.color } else { COUNTED };
    let card = Rect::new(40.0, 20.0)
      .background(color)
      .id(props.name)
      .tab_index(0)
      .ref_element(self.element.clone());
    if props.fades {
      card
        .animation(Animation::new(KeyframesId::new(FADE_IN)).duration_ms(200).linear())
        .exit_animation(exit())
    } else {
      card
    }
  }
}

fn card_of(name: &'static str, color: Color, fades: bool, book: &Arc<Book>) -> Element {
  Element::component::<Card>(CardProps {
    name,
    color,
    fades,
    book: book.clone(),
  })
  .key(name)
}

fn card(name: &'static str, book: &Arc<Book>) -> Element {
  card_of(name, CARD, false, book)
}

type Build = Arc<dyn Fn() -> Element + Send + Sync>;

/// A component that renders what it is given, again when its width changes.
#[derive(Clone, lurq::DevtoolsInspectable)]
struct BoxProps {
  width: u32,
  #[devtools_ignore]
  build: Build,
}

impl PartialEq for BoxProps {
  fn eq(&self, other: &Self) -> bool {
    self.width == other.width
  }
}

struct Boxed;

impl Component for Boxed {
  type Props = BoxProps;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let props = ctx.props::<BoxProps>().clone();
    Column::new().width(props.width as f32).child((props.build)())
  }
}

type Scene = Arc<dyn Fn(&mut Ctx, u32) -> Element + Send + Sync>;

#[derive(Clone, lurq::DevtoolsInspectable)]
struct PageProps {
  #[devtools_ignore]
  step: Signal<u32>,
  #[devtools_ignore]
  scene: Scene,
}

impl PartialEq for PageProps {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.scene, &other.scene)
  }
}

struct Page;

impl Component for Page {
  type Props = PageProps;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let props = ctx.props::<PageProps>().clone();
    let step = props.step.get();
    (props.scene)(ctx, step)
  }
}

/// Holds the page, which then renders again by itself and not as the root of the window.
struct Around;

impl Component for Around {
  type Props = PageProps;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let props = ctx.props::<PageProps>().clone();
    Column::new().child(ctx.mount::<Page>(props))
  }
}

struct Stage {
  app: App,
  tree: Tree,
  step: Signal<u32>,
  start: Instant,
}

impl Stage {
  fn new(scene: impl Fn(&mut Ctx, u32) -> Element + Send + Sync + 'static) -> Self {
    Self::with_root::<Around>(Arc::new(scene))
  }

  fn with_root<C: Component<Props = PageProps>>(scene: Scene) -> Self {
    let mut app = App::new();
    let mut tree = Tree::new();
    tree.register_keyframes(fade(FADE_IN, 0.0, 1.0));
    tree.register_keyframes(fade(FADE_OUT, 1.0, 0.0));
    tree.set_layout_constraints_override(Some(Constraints::tight(Size::new(800.0, 300.0))));
    let step = Signal::new(0);
    tree.mount_root::<C>(
      &mut app,
      PageProps {
        step: step.clone(),
        scene,
      },
    );
    let mut stage = Self {
      app,
      tree,
      step,
      start: Instant::now(),
    };
    stage.at(0);
    stage
  }

  /// Runs the passes of the frame `millis` after the start. No node has the id of another in any of them.
  fn at(&mut self, millis: u64) {
    self
      .tree
      .set_animation_clock(Some(self.start + Duration::from_millis(millis)));
    for _ in 0..2 {
      self.tree.request_redraw();
      self.tree.pass_headless(&mut self.app);
      let ids = self.ids();
      assert_eq!(
        ids.iter().collect::<HashSet<_>>().len(),
        ids.len(),
        "an id is given once"
      );
    }
  }

  fn step(&mut self, step: u32, millis: u64) {
    self.step.set(step);
    self.at(millis);
  }

  /// The opacity of each rectangle painted in `color`, in paint order.
  fn opacities(&self, color: Color) -> Vec<f32> {
    self
      .tree
      .resolve_quads(self.tree.last_layout().unwrap())
      .iter()
      .filter(|quad| matches!(&quad.content, QuadContent::Rect { color: fill, .. } if *fill == color))
      .map(|quad| quad.opacity)
      .collect()
  }

  fn drawn(&self, color: Color) -> usize {
    self.opacities(color).len()
  }

  /// Where each rectangle painted in `color` starts from the top, in paint order.
  fn tops(&self, color: Color) -> Vec<f32> {
    self
      .tree
      .resolve_quads(self.tree.last_layout().unwrap())
      .iter()
      .filter(|quad| matches!(&quad.content, QuadContent::Rect { color: fill, .. } if *fill == color))
      .map(|quad| quad.y)
      .collect()
  }

  fn ids(&self) -> Vec<NodeId> {
    fn collect(node: NodeRef<'_>, ids: &mut Vec<NodeId>) {
      ids.push(node.node_id());
      for child in node.children() {
        collect(child, ids);
      }
    }
    let mut ids = Vec::new();
    collect(self.tree.root().unwrap(), &mut ids);
    ids
  }

  fn id_of(&mut self, id: &str) -> Option<NodeId> {
    self.tree.get_element_by_id(id).map(|element| element.node_id())
  }

  fn focused(&self) -> Option<String> {
    self
      .tree
      .focused_element()
      .and_then(|element| element.id().map(str::to_owned))
  }
}

/// A place that leaves with an exit animation when nothing stands in it.
fn place(name: &str, content: Option<Element>) -> Element {
  let content = content.map(|content| Column::new().key(name.to_owned()).exit_animation(exit()).child(content));
  Row::new().presence().with_children(content).into()
}

/// How what moves is written.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
  Declared,
  NoExit,
  SameProps,
  Mounted,
}

struct MountedCard;

impl Component for MountedCard {
  type Props = BoxProps;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let width = ctx.props::<BoxProps>().width;
    let card = ctx.mount_keyed::<Boxed>(
      "card",
      BoxProps {
        width: 40,
        build: Arc::new(|| Rect::new(40.0, 20.0).background(CARD).into()),
      },
    );
    Column::new().width(width as f32).child(card)
  }
}

/// The page of the issue: cards beside the list, and over it in the step after.
fn issue(way: Way) -> Scene {
  let book = Arc::new(Book::default());
  Arc::new(move |ctx, step| {
    let over = step % 2 == 1;
    let width = if over && way != Way::SameProps { 300 } else { 200 };
    let book = book.clone();
    let props = BoxProps {
      width,
      build: Arc::new(move || card("a", &book)),
    };
    let cards = match way {
      Way::Mounted => ctx.mount_keyed::<MountedCard>("cards", props),
      _ => ctx.mount_keyed::<Boxed>("cards", props),
    };
    let (beside, over) = if over { (None, Some(cards)) } else { (Some(cards), None) };
    let beside = beside.map(|cards| {
      let column = Column::new().key("beside");
      match way {
        Way::NoExit => column.child(cards),
        _ => column.exit_animation(exit()).child(cards),
      }
    });
    Row::new()
      .child(Row::new().presence().with_children(beside))
      .with_children(over)
      .into()
  })
}

/// How many cards are drawn before the move, 10 ms after it, 400 ms after it and 2 s after it.
fn drawn_through(mut stage: Stage) -> [usize; 4] {
  stage.at(1000);
  let before = stage.drawn(CARD);
  stage.step(1, 1000);
  [before]
    .into_iter()
    .chain([1010, 1400, 3000].map(|at| {
      stage.at(at);
      stage.drawn(CARD)
    }))
    .collect::<Vec<_>>()
    .try_into()
    .unwrap()
}

#[test]
fn an_unchanged_component_is_drawn_where_its_parent_moved_to_and_in_what_leaves() {
  for (way, expected) in [
    (Way::Declared, [1, 2, 1, 1]),
    (Way::NoExit, [1, 1, 1, 1]),
    (Way::SameProps, [1, 2, 1, 1]),
    (Way::Mounted, [1, 2, 1, 1]),
  ] {
    let inside = drawn_through(Stage::with_root::<Around>(issue(way)));
    let root = drawn_through(Stage::with_root::<Page>(issue(way)));
    assert_eq!((inside, root), (expected, expected), "{way:?}");
  }
}

/// Cards in one place or the other, each of which leaves with an animation.
fn two_places(book: &Arc<Book>, fades: bool) -> Stage {
  let book = book.clone();
  Stage::new(move |_, step| {
    let card = card_of("a", CARD, fades, &book);
    let (left, right) = if step % 2 == 0 {
      (Some(card), None)
    } else {
      (None, Some(card))
    };
    Row::new()
      .child(place("left", left))
      .child(place("right", right))
      .into()
  })
}

#[test]
fn what_it_renders_later_goes_to_where_it_stands_now() {
  let book = Arc::new(Book::default());
  let mut stage = two_places(&book, false);
  stage.at(1000);
  let nodes = stage.ids().len();
  stage.step(1, 1000);
  assert_eq!(book.renders(), 1, "it is not rendered for the move");

  // While the old place leaves: that one goes on showing what it showed.
  stage.at(1100);
  book.count("a");
  stage.at(1100);
  assert_eq!(
    (stage.opacities(COUNTED), stage.opacities(CARD)),
    (vec![1.0], vec![0.5])
  );

  stage.at(1400);
  assert_eq!((stage.drawn(COUNTED), stage.drawn(CARD)), (1, 0));
  book.count("a");
  stage.at(1400);
  assert_eq!(stage.drawn(COUNTED), 1);
  assert_eq!(book.renders(), 3);
  assert_eq!(stage.ids().len(), nodes, "nothing of what left is kept");
  assert!(!stage.tree.has_active_timeline());
}

#[test]
fn its_focus_its_hover_its_ref_and_its_ids_go_with_it() {
  let book = Arc::new(Book::default());
  let mut stage = two_places(&book, false);
  stage.at(1000);
  stage.tree.get_element_by_id_mut("a").unwrap().focus();
  stage.tree.mouse_move(10.0, 10.0);
  stage.at(1000);
  let element = book.element("a");
  let id = stage.id_of("a");
  assert_eq!(stage.focused().as_deref(), Some("a"));
  assert!(element.hovered() && element.focused());

  stage.step(1, 1000);
  for at in [1100, 1400] {
    stage.at(at);
    assert_eq!(stage.focused().as_deref(), Some("a"), "at {at}");
    assert!(element.is_attached() && element.focused(), "at {at}");
    assert_eq!(stage.id_of("a"), id, "at {at}");
    let bounds = stage.tree.get_element_by_id_mut("a").unwrap().bounds().unwrap();
    assert_eq!(element.bounds().x, bounds.x, "at {at}");
    assert_eq!(
      bounds.x,
      if at == 1100 { 40.0 } else { 0.0 },
      "beside the one that leaves"
    );
  }
  assert!(element.hovered(), "it is under the pointer again");
}

#[test]
fn one_declared_in_a_declared_component_goes_with_it() {
  let book = Arc::new(Book::default());
  let its = book.clone();
  // The box in the box renders again in the last step but one, and the card in it does not.
  let mut stage = Stage::new(move |_, step| {
    let inner_width = if step >= 2 { 90 } else { 80 };
    let its = its.clone();
    let inner = Element::component::<Boxed>(BoxProps {
      width: inner_width,
      build: Arc::new(move || card("a", &its)),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(inner), None)
    } else {
      (None, Some(inner))
    };
    Row::new()
      .child(place("left", left))
      .child(place("right", right))
      .into()
  });
  for (step, at) in [(1, 1000), (2, 2000), (3, 3000)] {
    stage.step(step, at);
    stage.at(at + 100);
    assert_eq!(stage.opacities(CARD).len(), 2, "step {step}");
    stage.at(at + 400);
    assert_eq!(stage.opacities(CARD), [1.0], "step {step}");
  }
  assert_eq!(book.renders(), 1);
  book.count("a");
  stage.at(3400);
  assert_eq!((stage.drawn(COUNTED), stage.drawn(CARD)), (1, 0));
}

#[test]
fn of_several_only_those_in_what_leaves_are_drawn_twice() {
  let book = Arc::new(Book::default());
  let mut stage = Stage::new(move |_, step| {
    let (a, b) = (card("a", &book), card_of("b", OTHER, false, &book));
    let (left, right) = if step == 0 {
      (Some(a), Column::new())
    } else {
      (None, Column::new().child(a))
    };
    Row::new().child(place("left", left)).child(right.child(b)).into()
  });
  stage.step(1, 1000);
  stage.at(1100);
  assert_eq!((stage.drawn(CARD), stage.drawn(OTHER)), (2, 1));
  stage.at(1400);
  assert_eq!((stage.drawn(CARD), stage.drawn(OTHER)), (1, 1));
}

#[test]
fn one_that_comes_back_while_its_place_leaves_is_there_once() {
  let book = Arc::new(Book::default());
  let its = book.clone();
  // Only the left place leaves with an animation.
  let mut stage = Stage::new(move |_, step| {
    let card = card("a", &its);
    let (left, right) = if step % 2 == 0 {
      (Some(card), None)
    } else {
      (None, Some(card))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  let nodes = stage.ids().len();
  stage.tree.get_element_by_id_mut("a").unwrap().focus();
  let id = stage.id_of("a");
  stage.step(1, 1000);
  stage.at(1100);
  assert_eq!(stage.drawn(CARD), 2);
  book.count("a");
  stage.at(1100);

  stage.step(2, 1100);
  for at in [1100, 1150, 1400, 3000] {
    stage.at(at);
    assert_eq!((stage.drawn(COUNTED), stage.drawn(CARD)), (1, 0), "at {at}");
    assert_eq!(
      stage.id_of("a"),
      id,
      "it is the one that was shown, not the one that left"
    );
    assert_eq!(stage.focused().as_deref(), Some("a"));
  }
  assert_eq!(stage.ids().len(), nodes);
  assert!(!stage.tree.has_active_timeline());
}

#[test]
fn one_that_goes_to_and_fro_between_places_that_leave_is_not_lost() {
  let book = Arc::new(Book::default());
  let mut stage = two_places(&book, false);
  stage.at(1000);
  let nodes = stage.ids().len();
  for (step, at) in [(1, 1000), (2, 1050), (3, 1100), (4, 1150)] {
    stage.step(step, at);
    assert_eq!(
      stage.drawn(CARD),
      2,
      "here and in the one place that leaves, in step {step}"
    );
  }
  stage.at(1400);
  assert_eq!(stage.opacities(CARD), [1.0]);
  stage.step(5, 2000);
  stage.at(2400);
  assert_eq!(stage.opacities(CARD), [1.0]);
  assert_eq!(stage.ids().len(), nodes);
  assert_eq!(book.renders(), 1);
}

#[test]
fn one_that_leaves_by_itself_is_in_its_new_list_at_once() {
  // A board: the card is the child of the one list or of the other, and fades itself.
  let book = Arc::new(Book::default());
  let its = book.clone();
  let mut stage = Stage::new(move |_, step| {
    let list = |here: bool| {
      Column::new()
        .width(100.0)
        .presence()
        .with_children(here.then(|| card_of("a", CARD, true, &its)))
    };
    Row::new().child(list(step % 2 == 0)).child(list(step % 2 == 1)).into()
  });
  stage.at(1000);
  let nodes = stage.ids().len();
  let id = stage.id_of("a");
  stage.step(1, 1000);
  stage.at(1100);
  assert_eq!(stage.opacities(CARD), [0.5, 1.0], "the one leaves, the other stands");
  assert_eq!(stage.id_of("a"), id);

  // Back on the way, and there to stay.
  stage.step(2, 1150);
  stage.at(1200);
  assert_eq!(stage.opacities(CARD), [1.0, 0.75]);
  stage.at(1400);
  assert_eq!(stage.opacities(CARD), [1.0]);
  assert_eq!(stage.ids().len(), nodes);
  assert_eq!(book.renders(), 1);
}

#[test]
fn one_with_an_id_of_its_own_stays_in_its_list_as_the_list_renders_again() {
  let book = Arc::new(Book::default());
  let mut stage = Stage::new(move |_, step| {
    Column::new()
      .presence()
      .child(card_of("a", CARD, true, &book))
      .child(Rect::new(10.0 + step as f32, 10.0))
      .into()
  });
  stage.at(1000);
  let id = stage.id_of("a");
  stage.step(1, 1000);
  for at in [1000, 1100, 1400] {
    stage.at(at);
    assert_eq!(stage.opacities(CARD), [1.0], "at {at}");
    assert_eq!(stage.id_of("a"), id);
  }
}

#[test]
fn one_that_comes_back_does_not_enter_again() {
  let book = Arc::new(Book::default());
  let mut stage = two_places(&book, true);
  stage.at(1000);
  for (step, at) in [(1, 1000), (2, 1100), (3, 1150)] {
    stage.step(step, at);
    let shown = stage.opacities(CARD);
    assert!(
      shown.contains(&1.0),
      "it stands as it stood before step {step}: {shown:?}"
    );
  }
}

#[test]
fn what_leaves_does_not_enter_again() {
  let book = Arc::new(Book::default());
  let its = book.clone();
  let mut stage = Stage::new(move |_, step| {
    let fading = Element::component::<Boxed>(BoxProps {
      width: 50,
      build: Arc::new(|| {
        Rect::new(10.0, 10.0)
          .background(OTHER)
          .animation(Animation::new(KeyframesId::new(FADE_IN)).duration_ms(1000).linear())
          .into()
      }),
    });
    let content = Column::new().child(fading).child(card("a", &its));
    let (left, right) = if step % 2 == 0 {
      (Some(content.into()), None)
    } else {
      (None, Some(Element::from(content)))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(500);
  assert_eq!(stage.opacities(OTHER), [0.5]);
  stage.step(1, 500);
  stage.at(600);
  let faded = stage.opacities(OTHER);
  assert_eq!(faded, [0.6, 0.6], "both go on from where it was");
  stage.at(2000);
  assert_eq!(stage.opacities(OTHER), [1.0]);
  assert!(!stage.tree.has_active_timeline());
}

#[test]
fn a_field_it_holds_keeps_the_focus_and_what_leaves_shows_no_caret() {
  const CARET: Color = Color::new(1, 2, 3, 255);
  let value = Signal::new("text".to_owned());
  let its = value.clone();
  let mut stage = Stage::new(move |_, step| {
    let its = its.clone();
    let holder = Element::component::<Boxed>(BoxProps {
      width: 100,
      build: Arc::new(move || {
        Column::new()
          .child(Rect::new(40.0, 20.0).background(CARD))
          .child(TextInput::new(its.clone()).id("field").width(100.0).caret_color(CARET))
          .into()
      }),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(holder), None)
    } else {
      (None, Some(holder))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  stage.tree.get_element_by_id_mut("field").unwrap().focus();
  stage.at(1000);
  assert_eq!(stage.drawn(CARET), 1);
  stage.step(1, 1000);
  for (at, cards) in [(1100, 2), (1400, 1)] {
    stage.at(at);
    assert_eq!((stage.drawn(CARD), stage.drawn(CARET)), (cards, 1), "at {at}");
    assert_eq!(stage.focused().as_deref(), Some("field"));
  }
  stage.tree.text_input_replace(4..4, "s");
  assert_eq!(value.get_untracked(), "texts");
}

#[test]
fn what_it_scrolls_stays_scrolled_and_moves_nothing_in_what_leaves() {
  let mut stage = Stage::new(move |_, step| {
    let holder = Element::component::<Boxed>(BoxProps {
      width: 100,
      build: Arc::new(|| {
        let list = Column::new()
          .child(Rect::new(100.0, 30.0))
          .child(Rect::new(100.0, 100.0).background(CARD));
        ScrollVertical::new(list).size(100.0, 60.0).into()
      }),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(holder), None)
    } else {
      (None, Some(holder))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  stage.tree.scroll(50.0, 30.0, 0.0, -20.0, ScrollPhase::Scroll);
  stage.at(1000);
  assert_eq!(stage.tops(CARD), [10.0]);
  stage.step(1, 1000);
  assert_eq!(stage.tops(CARD), [10.0, 10.0]);
  stage.tree.scroll(150.0, 30.0, 0.0, -20.0, ScrollPhase::Scroll);
  stage.at(1100);
  assert_eq!(stage.tops(CARD), [10.0, -10.0]);
  stage.at(1400);
  assert_eq!(stage.tops(CARD), [-10.0]);
}

#[test]
fn the_list_of_a_select_it_holds_is_open_once() {
  const LIST: Color = Color::new(90, 90, 10, 255);
  let value = Signal::new("a".to_owned());
  let mut stage = Stage::new(move |_, step| {
    let value = value.clone();
    let holder = Element::component::<Boxed>(BoxProps {
      width: 100,
      build: Arc::new(move || {
        Select::new(value.clone())
          .options([("a".to_owned(), "A"), ("b".to_owned(), "B")])
          .style(SelectStyle::default().menu(SelectPartStyle::default().background(LIST)))
          .width(100.0)
          .height(30.0)
          .into()
      }),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(holder), None)
    } else {
      (None, Some(holder))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  pointer_click(&mut stage.tree, 50.0, 15.0, MouseButton::Left);
  stage.at(1000);
  assert_eq!(stage.drawn(LIST), 1);
  stage.step(1, 1000);
  for at in [1100, 1400] {
    stage.at(at);
    assert_eq!(stage.drawn(LIST), 1, "at {at}");
  }
}

#[test]
fn a_popup_it_has_open_is_there_once() {
  const MENU: Color = Color::new(90, 90, 10, 255);
  let anchor = ElementRef::new();
  let mut stage = Stage::new(move |_, step| {
    let anchor = anchor.clone();
    let holder = Element::component::<Boxed>(BoxProps {
      width: 50,
      build: Arc::new(move || {
        Column::new()
          .child(Rect::new(40.0, 20.0).background(CARD).ref_element(anchor.clone()))
          .child(Popup::new(anchor.clone(), Rect::new(30.0, 30.0).background(MENU)))
          .into()
      }),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(holder), None)
    } else {
      (None, Some(holder))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  assert_eq!(stage.drawn(MENU), 1);
  stage.step(1, 1000);
  for (at, cards) in [(1000, 2), (1100, 2), (1400, 1)] {
    stage.at(at);
    assert_eq!((stage.drawn(CARD), stage.drawn(MENU)), (cards, 1), "at {at}");
  }
}

#[test]
fn one_goes_into_a_popup_or_a_dialog_and_out_of_it() {
  for dialog in [false, true] {
    let book = Arc::new(Book::default());
    let its = book.clone();
    let anchor = ElementRef::new();
    let mut stage = Stage::new(move |_, step| {
      let card = card("a", &its);
      let (left, layer) = if step % 2 == 0 {
        (Some(card), None)
      } else {
        (None, Some(card))
      };
      let layer = layer.map(|card| -> Element {
        let content = Column::new().child(Rect::new(10.0, 10.0)).child(card);
        if dialog {
          Modal::new(content).target(Root).into()
        } else {
          Popup::new(anchor.clone(), content).into()
        }
      });
      Column::new()
        .child(Rect::new(100.0, 20.0).ref_element(anchor.clone()))
        .child(place("left", left))
        .with_children(layer)
        .into()
    });
    stage.step(1, 1000);
    stage.at(1100);
    assert_eq!(stage.drawn(CARD), 2, "dialog {dialog}");
    stage.at(1400);
    assert_eq!(stage.opacities(CARD), [1.0], "dialog {dialog}");
    book.count("a");
    stage.at(1400);
    assert_eq!((stage.drawn(COUNTED), stage.drawn(CARD)), (1, 0), "dialog {dialog}");
    stage.step(2, 2000);
    stage.at(2400);
    assert_eq!(stage.opacities(COUNTED), [1.0], "dialog {dialog}");
  }
}

#[test]
fn a_place_that_leaves_in_a_place_that_leaves_shows_it_too() {
  let book = Arc::new(Book::default());
  // First the inner place leaves and the card stands beside it; then the outer leaves, with what is left of the
  // inner, and the card stands outside.
  let mut stage = Stage::new(move |_, step| {
    let card = card("a", &book);
    let (inner, beside, outside) = match step {
      0 => (Some(card), None, None),
      1 => (None, Some(card), None),
      _ => (None, None, Some(card)),
    };
    let outer = (step < 2).then(|| Column::new().child(place("inner", inner)).with_children(beside).into());
    Row::new().child(place("outer", outer)).with_children(outside).into()
  });
  stage.step(1, 1000);
  stage.at(1100);
  assert_eq!(stage.opacities(CARD), [0.5, 1.0]);
  stage.step(2, 1100);
  assert_eq!(stage.drawn(CARD), 3);
  stage.at(1250);
  assert_eq!(stage.opacities(CARD), [0.25, 1.0], "the inner has left the outer");
  stage.at(1400);
  assert_eq!(stage.opacities(CARD), [1.0]);
  assert!(!stage.tree.has_active_timeline());
}

#[test]
fn what_leaves_in_it_goes_on_leaving_where_it_stands_now_and_in_what_leaves() {
  // The component has a list of its own, an entry of which is on its way out as the component moves.
  let shown = Signal::new(true);
  let its = shown.clone();
  let mut stage = Stage::new(move |_, step| {
    let its = its.clone();
    let holder = Element::component::<Boxed>(BoxProps {
      width: 50,
      build: Arc::new(move || {
        let entry = Rect::new(40.0, 20.0)
          .background(CARD)
          .key("entry")
          .exit_animation(exit());
        Column::new()
          .presence()
          .with_children(its.get().then_some(entry))
          .into()
      }),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(holder), None)
    } else {
      (None, Some(holder))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  shown.set(false);
  stage.at(1000);
  stage.step(1, 1100);
  let entries = stage.opacities(CARD);
  assert_eq!((entries.len(), entries[1]), (2, 0.5));
  // Taken back: the entry goes on leaving there, and nothing of its copy stays.
  stage.step(2, 1150);
  assert_eq!(stage.opacities(CARD), [0.25]);
  stage.at(1200);
  assert_eq!(stage.drawn(CARD), 0);
  assert!(!stage.tree.has_active_timeline());
}

#[test]
fn an_exit_that_takes_no_time_leaves_it_where_it_stands_now() {
  // What an app gives for an exit where motion is reduced.
  let book = Arc::new(Book::default());
  let mut stage = Stage::new(move |ctx, step| {
    let still = ctx.reduced_motion();
    let card = card("a", &book);
    let (left, right) = if step % 2 == 0 {
      (Some(card), None)
    } else {
      (None, Some(card))
    };
    let left = left.map(|card| {
      Column::new()
        .key("left")
        .exit_animation(exit_in(if still { 0 } else { 200 }))
        .child(card)
    });
    Row::new()
      .child(Row::new().presence().with_children(left))
      .with_children(right)
      .into()
  });
  stage.app.theme().set_reduced_motion(Some(true));
  stage.at(1000);
  stage.step(1, 1000);
  for at in [1000, 1100, 1400] {
    stage.at(at);
    assert_eq!(stage.opacities(CARD), [1.0], "at {at}");
  }
}

#[cfg(feature = "canvas")]
#[test]
fn what_was_drawn_on_its_canvas_stays_on_it() {
  let element = ElementRef::new();
  let its = element.clone();
  let mut stage = Stage::new(move |_, step| {
    let its = its.clone();
    let holder = Element::component::<Boxed>(BoxProps {
      width: 50,
      build: Arc::new(move || {
        lurq::components::Canvas::new()
          .size(40.0, 20.0)
          .ref_element(its.clone())
          .into()
      }),
    });
    let (left, right) = if step % 2 == 0 {
      (Some(holder), None)
    } else {
      (None, Some(holder))
    };
    Row::new().child(place("left", left)).with_children(right).into()
  });
  stage.at(1000);
  let surface = element.as_canvas().expect("it is bound").surface_id();
  stage.step(1, 1000);
  for at in [1100, 1400, 3000] {
    stage.at(at);
    let canvas = element.as_canvas().expect("it is bound still");
    assert_eq!(canvas.surface_id(), surface, "at {at}");
  }
}
