//! A node with a glass is a piece of glass over what is painted behind it: its backdrop is put back bent,
//! blurred and tinted (`RenderList::glasses`). The glasses under a container are one; a regular glass is light or
//! dark as the app is or as what is behind it, its words with it, and shows as much through as the person set for
//! the system's; an interactive one answers a press.

use std::{
  sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
  },
  time::Duration,
};

use lurq::{
  app::{App, Tree, events::MouseButton, window::SystemSettings},
  components::{Column, Rect, Row, Stack, Text},
  layout::glass::{GlassCmd, MAX_GLASS_SHAPES},
  node::{Glass, GlassFollows, GlassLevel, color::Color},
};

use crate::support::{RenderSnapshot, render_pass, render_pass_with_app};

const DARK: Color = Color::new(0x10, 0x10, 0x10, 255);
const LIGHT: Color = Color::new(0xf4, 0xf4, 0xf4, 255);

fn tree_of(root: impl Into<lurq::node::Element>, scale: f32) -> Tree {
  let mut tree = Tree::new();
  tree.set_scale_factor(scale);
  tree.resize((300.0 * scale) as u32, (200.0 * scale) as u32);
  tree.set_root(root);
  tree
}

fn render(root: impl Into<lurq::node::Element>, scale: f32) -> RenderSnapshot {
  render_pass(&mut tree_of(root, scale))
}

/// `content`, `inset` logical pixels into a 300 x 200 window of `fill`.
fn window(fill: Color, inset: f32, content: impl Into<lurq::node::Element>) -> Column {
  Column::new()
    .size(300.0, 200.0)
    .background(fill)
    .padding(inset)
    .child(content)
}

fn pill(width: f32, glass: Glass) -> Row {
  Row::new().size(width, 56.0).rounded(28.0).glass(glass)
}

/// The one glass of a frame.
fn only(snapshot: &RenderSnapshot) -> GlassCmd {
  assert_eq!(snapshot.glasses.len(), 1, "{:?}", snapshot.glasses);
  snapshot.glasses[0]
}

#[test]
fn a_glass_is_its_nodes_box_put_back_through_a_lens() {
  let snapshot = render(window(LIGHT, 40.0, pill(120.0, Glass::regular())), 2.0);
  assert_eq!(snapshot.backdrops.len(), 1, "{:?}", snapshot.backdrops);
  let backdrop = snapshot.backdrops[0];
  assert_eq!(backdrop.glass, Some(0));
  // One shape is the command's own box: an engine that draws no glass blurs inside it.
  assert_eq!(
    (backdrop.x, backdrop.y, backdrop.width, backdrop.height),
    (80.0, 80.0, 240.0, 112.0)
  );
  assert_eq!(backdrop.radii, [56.0; 4]);
  // Such an engine blurs by a third of the haze: a deviation of 5.5, in a window twice as dense.
  assert_eq!(backdrop.sigma, 11.0);

  let glass = only(&snapshot);
  assert_eq!(glass.count, 1);
  // Half of the pill's height and a quarter of it: a small glass has a small lens.
  assert_eq!(glass.lenses[0], [56.0, 28.0]);
  assert_eq!(glass.shapes[0].center, [200.0, 136.0]);
  assert_eq!(glass.shapes[0].half, [120.0, 56.0]);
  // The edge reads 56 inward, which is short of the far side of a pill 112 high, and 32 outward; the shadow
  // paints past it.
  assert_eq!(backdrop.reach, 33.0);
  assert!(backdrop.spread > 0.0);
  // The glass is under everything the node paints, and over the window's fill.
  let background = snapshot.rects.iter().find(|rect| rect.color == LIGHT).unwrap();
  assert!(background.order < backdrop.order);
}

#[test]
fn a_glass_that_is_not_there_paints_nothing() {
  let snapshot = render(window(LIGHT, 40.0, pill(120.0, Glass::regular().amount(0.0))), 1.0);
  assert!(snapshot.backdrops.is_empty() && snapshot.glasses.is_empty());
}

#[test]
fn the_glasses_under_a_container_are_one_and_the_rest_are_their_own() {
  let snapshot = render(
    window(
      LIGHT,
      20.0,
      Column::new()
        .spacing(10.0)
        .child(
          Row::new()
            .glass_container(24.0)
            .spacing(8.0)
            .child(pill(56.0, Glass::clear()))
            // What is not glass is no shape of it.
            .child(Rect::new(10.0, 10.0))
            .child(Column::new().child(pill(80.0, Glass::regular()))),
        )
        .child(pill(56.0, Glass::regular())),
    ),
    1.0,
  );
  assert_eq!(snapshot.backdrops.len(), 2, "{:?}", snapshot.backdrops);
  assert_eq!(snapshot.glasses.len(), 2);
  let joined = snapshot.glasses[0];
  assert_eq!((joined.count, joined.merge), (2, 24.0));
  // The first shape's glass is the material: clear has no shadow.
  assert_eq!(joined.shadow[2], 0.0);
  assert_eq!(joined.shapes[0].center, [48.0, 48.0]);
  assert_eq!(joined.shapes[1].center, [20.0 + 56.0 + 8.0 + 10.0 + 8.0 + 40.0, 48.0]);
  // Between the two it is glass, as far as they flow together.
  assert!(joined.distance(78.0, 48.0) < 2.0);
  // The command covers both, and reads the whole bend around them.
  let backdrop = snapshot.backdrops[0];
  assert_eq!((backdrop.x, backdrop.width), (20.0, 162.0));
  assert_eq!(backdrop.reach, 38.0);
  assert_eq!(snapshot.glasses[1].count, 1);
}

#[test]
fn a_container_holds_no_more_shapes_than_a_glass_has() {
  let mut row = Row::new().glass_container(4.0);
  for _ in 0..MAX_GLASS_SHAPES + 2 {
    row = row.child(Row::new().size(20.0, 20.0).glass(Glass::clear()));
  }
  let snapshot = render(window(LIGHT, 10.0, row), 1.0);
  assert_eq!(snapshot.glasses.len(), 3);
  assert_eq!(snapshot.glasses[0].count, MAX_GLASS_SHAPES);
  assert_eq!((snapshot.glasses[1].count, snapshot.glasses[2].count), (1, 1));
}

/// The colour of the words of a frame.
fn ink(snapshot: &RenderSnapshot) -> [f32; 4] {
  snapshot.glyphs.first().expect("words").color
}

/// What black behind a glass is through it: 0.4 in the regular glass's light look, 0.125 in its dark one.
fn black(snapshot: &RenderSnapshot) -> f32 {
  only(snapshot).tone.black
}

#[test]
fn a_regular_glass_is_light_or_dark_as_the_app_is_and_its_words_with_it() {
  let scene = |fill: Color| window(fill, 40.0, pill(120.0, Glass::regular()).child(Text::new("Glass")));
  let mut app = App::new();

  let mut tree = tree_of(scene(LIGHT), 1.0);
  let light = render_pass_with_app(&mut tree, &mut app);
  assert_eq!(black(&light), 0.4);
  let words = ink(&light);
  assert!(words[..3] == [0.0; 3] && (words[3] - 0.85).abs() < 0.01, "{words:?}");

  // In a dark window it is the dark glass from its first frame, and its words are light from the next.
  let mut tree = tree_of(scene(DARK), 1.0);
  let dark = render_pass_with_app(&mut tree, &mut app);
  assert_eq!(black(&dark), 0.125);
  let dark = render_pass_with_app(&mut tree, &mut app);
  assert_eq!(ink(&dark), [1.0; 4]);
}

#[test]
fn what_is_behind_a_glass_turns_the_one_that_follows_it_alone() {
  // A dark card in a light window.
  let scene = |follows: GlassFollows| {
    let card = Column::new().size(220.0, 120.0).background(DARK).padding(20.0);
    window(
      LIGHT,
      40.0,
      card.child(pill(120.0, Glass::regular().follows(follows)).child(Text::new("Glass"))),
    )
  };
  let seen = |follows: GlassFollows| {
    let mut app = App::new();
    let mut tree = tree_of(scene(follows), 1.0);
    render_pass_with_app(&mut tree, &mut app);
    black(&render_pass_with_app(&mut tree, &mut app))
  };
  assert_eq!(seen(GlassFollows::Backdrop), 0.125);
  assert_eq!(seen(GlassFollows::Appearance), 0.4);
  // The system's own: a small one follows what is behind it on a phone.
  let small = if cfg!(any(target_os = "ios", target_os = "android")) {
    0.125
  } else {
    0.4
  };
  assert_eq!(seen(GlassFollows::System), small);
}

/// Tells the window how much the person set to show through glass.
fn set_level(tree: &Tree, level: Option<f32>) {
  tree.window().set_system_settings(SystemSettings {
    glass_level: level,
    ..SystemSettings::default()
  });
}

#[test]
fn a_glass_shows_as_much_through_as_the_person_set_for_the_systems() {
  let mut app = App::new();
  let mut frames = |glass: Glass| {
    let mut tree = tree_of(window(LIGHT, 40.0, pill(120.0, glass)), 1.0);
    // Where nothing is told, in the middle, at the two ends, and once nothing is told again: one window, running.
    [None, Some(0.5), Some(0.0), Some(1.0), None].map(|level| {
      set_level(&tree, level);
      let glass = only(&render_pass_with_app(&mut tree, &mut app));
      (glass.haze[0], glass.tint[3])
    })
  };
  let regular = frames(Glass::regular());
  assert_eq!(regular[0], (0.5, 51.0 / 255.0), "as the system's at its default");
  assert_eq!(regular[1], regular[0]);
  assert_eq!(regular[2], (0.0, 0.0), "the clearest has no haze and no veil");
  assert_eq!(regular[3], (1.0, 128.0 / 255.0), "the most tinted is all haze");
  assert_eq!(regular[4], regular[0]);
  assert_ne!(frames(Glass::panel())[2], frames(Glass::panel())[3]);

  // What an app says by itself is the app's: a level, and a blur and a colour of its own.
  let fixed = frames(Glass::regular().level(GlassLevel::Fixed(0.5)));
  assert!(fixed.iter().all(|frame| *frame == regular[0]), "{fixed:?}");
  let own = frames(Glass::regular().blur(8.0).tint(Color::new(0, 122, 255, 204)));
  assert!(own.iter().all(|frame| *frame == own[0]), "{own:?}");
  // And it can be at one end of it whatever the person set.
  let clearest = frames(Glass::regular().level(GlassLevel::Fixed(0.0)));
  assert!(clearest.iter().all(|frame| *frame == regular[2]), "{clearest:?}");
}

#[test]
fn an_app_says_once_how_much_shows_through_all_of_its_glass() {
  let mut app = App::new();
  let mut haze = |tree: &mut Tree, level: GlassLevel| {
    app.theme().set_glass_level(level);
    only(&render_pass_with_app(tree, &mut app)).haze[0]
  };
  let mut tree = tree_of(window(LIGHT, 40.0, pill(120.0, Glass::regular())), 1.0);
  set_level(&tree, Some(1.0));
  assert_eq!(haze(&mut tree, GlassLevel::System), 1.0, "the person's");
  assert_eq!(haze(&mut tree, GlassLevel::Fixed(0.25)), 0.25, "the app's");
  assert_eq!(haze(&mut tree, GlassLevel::System), 1.0);
  // A glass with a level of its own keeps it.
  let own = Glass::regular().level(GlassLevel::Fixed(0.0));
  let mut tree = tree_of(window(LIGHT, 40.0, pill(120.0, own)), 1.0);
  assert_eq!(haze(&mut tree, GlassLevel::Fixed(0.75)), 0.0);
}

#[test]
fn a_glass_turns_in_time_when_what_is_behind_it_changes_and_tells_who_asked() {
  let heard = Arc::new(AtomicU32::new(0));
  let scene = |fill: Color| {
    let heard = heard.clone();
    window(
      fill,
      40.0,
      pill(120.0, Glass::regular().follows(GlassFollows::Backdrop)).on_glass_look(move |dark| {
        heard.fetch_add(if dark { 100 } else { 1 }, Ordering::SeqCst);
      }),
    )
  };
  let mut app = App::new();
  let mut tree = tree_of(scene(LIGHT), 1.0);
  let start = lurq::time::Instant::now();
  tree.set_animation_clock(Some(start));
  let light = black(&render_pass_with_app(&mut tree, &mut app));
  assert_eq!(heard.load(Ordering::SeqCst), 1, "told its first look");

  tree.set_root(scene(DARK));
  let turning = black(&render_pass_with_app(&mut tree, &mut app));
  assert_eq!(turning, light, "the turn starts from where it was");
  assert_eq!(heard.load(Ordering::SeqCst), 101, "told as it turns");
  tree.set_animation_clock(Some(start + Duration::from_millis(140)));
  let half = black(&render_pass_with_app(&mut tree, &mut app));
  assert!(half < light && half > 0.125, "{half:?}");
  tree.set_animation_clock(Some(start + Duration::from_millis(600)));
  let dark = black(&render_pass_with_app(&mut tree, &mut app));
  assert_eq!(dark, 0.125);
  assert_eq!(heard.load(Ordering::SeqCst), 101, "and not again");
}

#[test]
fn a_coloured_glass_and_a_clear_one_follow_nothing() {
  let blue = Color::new(0, 122, 255, 204);
  for fill in [LIGHT, DARK] {
    let tinted = only(&render(
      window(fill, 40.0, pill(120.0, Glass::regular().tint(blue))),
      1.0,
    ));
    assert!(
      (tinted.tint[2] - 0.8).abs() < 0.01 && tinted.tint[0] == 0.0,
      "{:?}",
      tinted.tint
    );
    let clear = only(&render(window(fill, 40.0, pill(120.0, Glass::clear())), 1.0));
    assert_eq!(clear.tint, [0.0; 4]);
  }
}

#[test]
fn an_interactive_glass_grows_under_a_press_is_lit_there_and_springs_back() {
  let scene = Stack::new()
    .size(300.0, 200.0)
    .background(LIGHT)
    .child(pill(120.0, Glass::regular().interactive(true)).absolute_position(40.0, 40.0));
  let mut app = App::new();
  let mut tree = tree_of(scene, 1.0);
  let start = lurq::time::Instant::now();
  tree.set_animation_clock(Some(start));
  let rest = only(&render_pass_with_app(&mut tree, &mut app));
  assert_eq!((rest.touch[3], rest.shapes[0].scale), (0.0, 1.0));

  tree.mouse_move(70.0, 60.0);
  tree.mouse_down(70.0, 60.0, MouseButton::Left);
  render_pass_with_app(&mut tree, &mut app);
  tree.set_animation_clock(Some(start + Duration::from_millis(400)));
  render_pass_with_app(&mut tree, &mut app);
  tree.set_animation_clock(Some(start + Duration::from_millis(900)));
  let held = only(&render_pass_with_app(&mut tree, &mut app));
  assert!(held.touch[3] > 0.9, "{:?}", held.touch);
  // Lit from where the pointer is.
  assert_eq!(held.touch[..2], [70.0, 60.0]);
  assert!(held.shapes[0].scale > 1.05, "{}", held.shapes[0].scale);

  tree.mouse_up(70.0, 60.0, MouseButton::Left);
  let mut at = 900;
  let mut last = held;
  for _ in 0..80 {
    at += 16;
    tree.set_animation_clock(Some(start + Duration::from_millis(at)));
    last = only(&render_pass_with_app(&mut tree, &mut app));
  }
  assert_eq!((last.touch[3], last.shapes[0].scale), (0.0, 1.0), "at rest again");
}
