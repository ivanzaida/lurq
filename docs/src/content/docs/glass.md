---
title: Glass
description: An element that is a piece of glass over what is painted behind it, as a phone's newest system draws its bars and buttons.
---

# Glass

`.glass(Glass)` makes an element a piece of glass lying on the page. What is painted behind its box is:

- **bent** along the element's edge, as through a lens: the middle shows what is behind it where it is, and the edge
  pulls it in from further inside, the more the nearer the edge;
- seen twice: once nearly sharp, and once so **blurred** that only its colours are left, the **haze**, laid over the
  first;
- held between a black and a white of the glass's own, saturated and **tinted**, so that words on it can be read;
- lit on the edges that face up and down, the **rim**, with a thin dark line beside the others and a **shadow** under
  the glass.

The element then paints itself over the glass. It wants no fill of its own.

```rust
use lurq::{app::theme::RadiusSize, components::{Row, Text}, node::Glass};

Row::new()
  .padding_horizontal(18.0)
  .height(48.0)
  .rounded(RadiusSize::Full)
  .glass(Glass::regular())
  .child(Text::new("Glass"))
```

Glass is drawn by lurq's own renderer on every platform, not by a view of the system. It looks as macOS 27's own glass
does, on every platform: its numbers were read from a glass of the system's and checked against pictures of it.

## The Materials

| Material | For | What it does |
|---|---|---|
| `Glass::regular()` | Buttons, bars, menus, panels | Holds what is behind it where words on it can be read over anything; [light or dark](#light-or-dark) |
| `Glass::panel()` | A sheet, a sidebar | The regular glass, light or dark by the theme on a phone too, where a small regular glass goes by what is behind it |
| `Glass::clear()` | Over a picture or a video | Leaves what is behind it nearly sharp; gives no colour to what is on it |

Every number of a material can be changed from there:

| Builder | Default (regular) | What it is |
|---|---|---|
| `level(GlassLevel)` | `System` | How much shows through: [as the person set it](#as-much-through-as-the-person-set), or `Fixed(0.0..=1.0)` |
| `bend(f32)` | 60 | How far inside itself the very edge shows the backdrop from. 0 bends nothing |
| `bezel(f32)` | 20 | The width of the curved edge; the glass is flat inside it |
| `outside(f32)` | 0.6 | How much of what lies just outside the glass shows in its outermost pixel |
| `blur(f32)` | a near blur and a haze | One blur in place of the two, as [`backdrop_blur`](../blur/#frosted-glass)'s radius |
| `saturation(f32)`, `brightness(f32)` | 1.2, 0 | What is done to the colours behind before the tint |
| `tint(Color)` | white, a fifth | The colour of the glass, laid over what is behind by its alpha |
| `rim(f32)` | 0.24 | The light on the edges that face up and down |
| `shadow(GlassShadow)` | by its size | The shadow under the glass; `GlassShadow::NONE` for none |
| `dispersion(f32)` | 0 | How far apart red and blue are bent: colours the edges of what the lens shows |
| `ink(Option<Color>)` | black | The colour of what is on the glass |
| `over_dark(Option<GlassLook>)` | a dark glass | The dark look; `None` for one look over anything |
| `follows(GlassFollows)` | `System` | What decides between the two looks |
| `interactive(bool)` | false | [Answers a press](#it-answers-a-press) |
| `amount(f32)` | 1 | How much of the material is there |

Lengths are logical pixels. What has no builder is a field: `haze`, `tone`, `outline`, `fit` and `large`.

### Small and Large

A regular glass is another one when it is large. A button's is almost sharp, has a small lens and casts next to no
shadow; from 64 to 160 pixels of its shorter side it turns into a panel's, which blurs more, dims what is light behind
it in the dark look and lies on a deep soft shadow (`GlassLarge`). Set `large: None` for a glass that is the same at any
size.

The lens of a material is at most a part of the glass's shorter side (`GlassFit`): for the regular one half of it is
the bend and a quarter the bezel, so that a glass 48 high bends by 24. A `bend` or a `bezel` an app gives is as it is at
any size.

## As Much Through as the Person Set

iOS and macOS let a person say how much shows through glass: the **Liquid Glass** setting. lurq's glass follows it by
default, from 0, the clearest, through 0.5, where the system puts it, to 1, the most tinted:

| | Clearest | The system's default | Most tinted |
|---|---|---|---|
| The haze over the picture | none | half | all of it |
| How far what is darker than the haze is lifted to it (in the dark look, what is lighter brought down) | two thirds | nine tenths | nine tenths |
| The white veil (light look) | none | a fifth | half |
| The dark veil (dark look) | none | none | half |
| `Glass::clear()` | sharp | a faint blur | all haze, still without a veil |

The lens, the light, the shadow and the size of things do not change with it.

```rust
use lurq::node::{Glass, GlassLevel};

Glass::regular()                                // as the person set it
Glass::regular().level(GlassLevel::Fixed(0.5))  // as the system's default, whatever the person set
Glass::regular().blur(8.0)                      // the app's own blur, and the person's tint
```

- **A number an app gives is the app's.** A `blur` and a `tint` of its own do not follow the setting; what the app left
  does. `app.theme().set_glass_level(..)` says it for all of the app's glass, lurq's own components' too.
- **Reduce Transparency and Increase Contrast come first.** [lurq's own components](#lurqs-own-components) have no glass
  then, whatever the level. An app that builds its own glass asks `ctx.window().system` for them.
- **When a change is taken.** On macOS at once, while the app runs. On iOS as the app comes back from the settings.
- **Where nothing is told** the level is 0.5: on Windows, Linux, Android and the web, on macOS before 27 and on iOS
  before 26, and where the system keeps no value. iOS 26 has two choices and no slider: "Tinted" is 1 and "Clear" is its
  default look.
- `ctx.window().system.glass_level` is what the system told, if it did.

Apple has **no public API** for this setting. lurq reads the key the system keeps it under in the person's defaults
(`NSGlassTintAmount` on macOS, `UIViewGlassTintAmount` and `UIViewGlassLegibilitySetting` of `com.apple.UIKit` on iOS),
which Apple does not document and may rename with any release; the glass then looks as at 0.5. No private function or
class is called for it. The App Store's guidelines ask for public APIs alone (2.5.1), and say nothing of such a key. An
app that will not lean on one sets its own level, once, and lurq reads nothing:

```rust
app.theme().set_glass_level(GlassLevel::Fixed(0.5));
```

## Light or Dark

A regular glass has two looks, a light glass with dark words and a dark one with light words. `GlassFollows` says what
decides:

| | |
|---|---|
| `System` (the default) | The theme. On iOS and Android a glass up to 64 pixels high, a button or a bar, goes by what is behind it, as the system's does there |
| `Backdrop` | What is behind it, at any size and on any platform |
| `Appearance` | The theme alone; `Glass::panel()` is so |

By what is behind it, it is a light glass over something light and a dark one over something dark; when that changes (a
list scrolls under a bar) it turns from one to the other in a quarter of a second.

What is on the glass turns with it: a `Text` that names no colour, and everything else that takes the inherited
[`foreground`](../styling-events/), is drawn in the glass's `ink`, black on the light glass and white on the dark one.
What has a colour of its own to choose, a picture or a mark, hears the glass turn:

```rust
let dark = ctx.signal(false);
let set = dark.clone();
Row::new()
  .glass(Glass::regular())
  .on_glass_look(move |now_dark| set.set(now_dark))
  .child(icon(if dark.get() { WHITE } else { BLACK }))
```

- In a light theme the glass turns dark over a backdrop darker than the middle grey; in a dark theme it is dark over
  all but a very light one, as the system's is. A theme is dark when its page (`PaletteColor::Background`) is.
- How light the backdrop is is told from what is painted behind the glass: fills, gradients and pictures whose
  pixels are in memory. Words are not counted, nor a video's frames; a glass over a video keeps the look it had.
- A glass with a `tint` of its own, and `Glass::clear()`, have one look and follow nothing.

## Shapes That Flow Together

A glass does not bend another glass as glass. Glasses that are one surface are the children of a container:

```rust
Row::new()
  .glass_container(24.0)
  .spacing(8.0)
  .child(Row::new().size(48.0, 48.0).rounded(RadiusSize::Full).glass(Glass::regular()))
  .child(Row::new().size(160.0, 48.0).rounded(RadiusSize::Full).glass(Glass::regular()))
```

- Two shapes that come within the container's distance of each other flow into one, as two drops do, and part again
  further off. Move them with a transition and they join and part as they go.
- The glass elements may be anywhere under the container; the material is the first one's. Everything else in the
  container is painted over the glass.
- A glass has at most eight shapes (`MAX_GLASS_SHAPES`); the glass elements after the eighth are glasses of their own.

## It Answers a Press

```rust
Row::new().rounded(RadiusSize::Full).glass(Glass::regular().interactive(true)).on_click(..)
```

While it is held down an interactive glass grows a little, with what is on it, and is lit from where the pointer or
the finger is; the light follows a finger that moves. Let go, it springs back.

## Shape and Presence

A glass has its element's box and corner radii, inside the clips the element is under, and under a `.transform(...)`
the transformed box. An element that grows, moves or changes its corners with a [transition](../animation-transforms/)
is a glass that flows from one shape to the other.

A glass comes and goes as a material, not by fading: `Transition::glass()` takes it to and from no glass through its
`amount`, so that its bend, its blur and its light grow in together. Between two materials every number moves.

```rust
let mut pane = Row::new().rounded(RadiusSize::Full).transition(Transition::glass().duration_ms(450));
if shown {
  pane = pane.glass(Glass::regular());
}
```

## The Light

The light comes from straight above by default: it lies on the edges that face up and down, and on neither side.
`Tree::set_glass_light([x, y])` says where the light is: a vector across the window toward the light, as long as the
light is off to that side (up to 1). On a phone lurq's shell sets it from the way the device is held, so the light stays
above the person as the device is tilted; the sensor is read only while there is glass on screen.

## lurq's Own Components

On a phone these are of glass, unless the person asked the system to reduce transparency or increase contrast:

| Component | With glass |
|---|---|
| [`TabBar::floating()`](../routing/) | The bar and the round place beside it are one glass, which goes by what scrolls under it on a phone. The mark of the chosen tab slides from place to place; under a finger dragged along the bar it is a lens of clear glass, and the tab it is let go over is chosen |
| `NavigationBar` | No fill of its own: what scrolls under it fades into the page. A screen's toolbar is a bar of glass that floats over the screen, and the list of the screens to go back to is of glass |
| `Sheet` | The sheet is of `Glass::panel()` |

`TabBar::glass(..)`, `NavigationBar::glass(..)` and `SheetStyle::glass(..)` give each another glass, or `None` for
the fill and the blur they had. `NavigationBar` and `Sheet` are of glass by default on iOS only.

## What It Costs, and Where It Is Drawn

A glass is a backdrop blur with one more pass, and is kept from frame to frame as a backdrop blur is: while nothing
painted behind it changes, the blurred copy is not made again. A press, a light that moves and a turn to the other
look repaint the glass without blurring anew.

Nearly all a glass costs is what is made of the picture behind it: the sharp one of half the screen's pixels, and the
haze from a copy reduced so far that it costs next to nothing. A large glass, which is not sharp, costs more than its
size alone would say.

Glasses that stand apart and near each other, a row of round buttons, are cheaper in one backdrop group (see
[Glass Side By Side](../blur/#glass-side-by-side)): the first of them blurs what is behind them all, and each is put
back from that blur with its own lens, light and shadow.

```rust
Row::new()
    .rounded(RadiusSize::Full)
    .glass(Glass::regular())
    .backdrop_group("toolbar")
```

On a Mac with an M4, over a page that scrolls and takes 2.4 ms of the GPU a frame by itself, one bar of glass adds half
a millisecond, eight bars each on its own 2.1 ms, and the same eight in one group 1.3 ms. Twelve on their own lost one
frame in ten at 120 a second; in one group they lost none. The group's blur is of the rectangle that holds them all:
glasses far apart (a button at the top and a bar at the bottom) blur everything between them, and are better left on
their own. A glass of a group does not show the ones before it behind it. `mobile_demo` measures all of this in the app
(`LURQ_GLASS_PROBE=1`, its `probe` feature).

- The `wgpu` renderer (Metal, Vulkan, Direct3D 12 through wgpu, WebGPU and WebGL) draws glass.
- lurq's own `dx12` renderer and DevTools' software capture do not have the pass yet: they draw a glass as its blur
  alone, inside its box (the bounds of the shapes, for a container).
