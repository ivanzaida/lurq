//! Glass: a node bends, blurs and colours what was painted behind its box,
//! as a piece of glass lying on the page does, and lights its own edge.
//!
//! The material is macOS 27's, read from the system's own glass and checked
//! against pictures of it (`design/decisions.md`, 2027-01-01).
//!
//! A glass is a backdrop blur (see [`crate::layout::backdrop`]) with more
//! done as the blurred pixels are put back. What lies behind is seen twice:
//! once nearly sharp, and once as a [haze](GlassHaze), so blurred that only
//! its colours are left, laid over the first. Each pixel of the shape is
//! read from where a ray through the glass comes out, not from under itself:
//! the glass is flat in the middle and round along its edge over the width
//! of its `bezel`, so the middle shows the backdrop where it is and the edge
//! is a lens that pulls it in from further inside, the more the nearer the
//! edge ([`lens_pull`]). On the way the colours are fitted between the
//! glass's black and white ([`GlassTone`]), saturated and tinted; a light
//! lies on the edges that face up and down, a thin dark line runs beside the
//! others, and a shadow lies under it all.
//!
//! A glass is another one when it is large: its lens grows with its shorter
//! side, and from 64 to 160 pixels of it a button's glass becomes a panel's
//! ([`GlassLarge`]).
//!
//! Several shapes are one glass: where two of them come within `merge` of
//! each other their edges flow together, as two drops do. A shape is a
//! rounded box, and the surface is the smooth union of the boxes' distance
//! fields ([`GlassCmd::distance`]), which is what the shaders measure too.
//!
//! [`Glass`] is what a node is given (`Node::glass`), in logical pixels;
//! [`GlassCmd`] is what a render engine draws, in physical ones.

use crate::{
  layout::{glass_pictures::GlassPictures, opacity_layer::RoundedBox},
  node::color::Color,
};

/// The most shapes one glass has. A container with more children draws the
/// rest as glasses of their own.
pub const MAX_GLASS_SHAPES: usize = 8;

/// The material of a glass node. Lengths are logical pixels.
///
/// [`Glass::regular`] and [`Glass::clear`] are the two the system has; every
/// number can be changed from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
  /// The blur of what is seen through the glass, as
  /// [`Node::backdrop_blur`](crate::node::Node::backdrop_blur)'s radius.
  pub blur: f32,
  /// A second and far wider blur laid over the first. `None` for a glass of
  /// one blur, as [`Self::blur()`] makes it.
  pub haze: Option<GlassHaze>,
  /// How far inside itself the very edge of the glass shows the backdrop
  /// from: the strength of the lens. 0 bends nothing.
  pub bend: f32,
  /// The width of the curved edge: the lens. The glass is flat inside it. A
  /// shape narrower than two of them is curved all the way.
  pub bezel: f32,
  /// How much of its shorter side a shape bends by and is curved over at
  /// most, so that a small glass has a small lens.
  pub fit: GlassFit,
  /// How much of what lies just outside the glass shows in its outermost
  /// pixel, 0 to 1.
  pub outside: f32,
  /// How far apart red and blue are bent, as a part of the bend: 0 for
  /// none. It colours the edges of what the lens shows.
  pub dispersion: f32,
  /// The black and the white that what is behind is fitted between.
  pub tone: GlassTone,
  /// The saturation of what is behind: 1 leaves it, 0 is grey.
  pub saturation: f32,
  /// Light added to what is behind, -1 to 1.
  pub brightness: f32,
  /// The colour of the glass, laid over what is behind by its alpha.
  pub tint: Color,
  /// The tint at the far end of the person's setting, where they asked for
  /// the least to show through (see [`GlassLevel`]). `None` for a tint that
  /// does not follow the setting, as [`Self::tint()`] makes it.
  pub tinted: Option<Color>,
  /// The light on the edges that face up and down, 0 to 1.
  pub rim: f32,
  /// How much stronger that light is on something white than on something
  /// black, as a part of it: 0 for the same light over anything.
  pub rim_gain: f32,
  /// The glow just inside the rim, 0 to 1.
  pub glow: f32,
  /// The dark line just outside the glass.
  pub outline: GlassOutline,
  /// The shadow under the glass.
  pub shadow: GlassShadow,
  /// What the glass is as a large one. `None` for a glass that is the same
  /// at any size.
  pub large: Option<GlassLarge>,
  /// Whose say it is how much shows through: the person's, in the system's
  /// settings, or the app's.
  pub level: GlassLevel,
  /// How much of the material is there, 0 to 1: at 0 the node shows what is
  /// behind it as it is, and between the bending, the blur and the light
  /// grow in together. A glass comes and goes by this, not by opacity; it
  /// animates with the glass, as [`AnimatableProperty::Glass`](crate::animation::AnimatableProperty::Glass).
  pub amount: f32,
  /// Where a finger lights the glass, relative to the node's box, and how
  /// strongly (0 to 1). `None` for no touch.
  pub touch: Option<GlassTouch>,
  /// The colour of what is on the glass: the foreground of the node's
  /// words and symbols, where the node names none. `None` leaves them as
  /// they are.
  pub ink: Option<Color>,
  /// The glass's dark look: with it there are two, a light glass with dark
  /// words and this one with light words, and the glass goes from one to the
  /// other by what it [follows](Self::follows). `None` for a glass that
  /// looks the same over anything.
  pub over_dark: Option<GlassLook>,
  /// What decides between the glass's own look and its
  /// [dark one](Self::over_dark).
  pub follows: GlassFollows,
  /// The glass answers a press: while the node is held down it grows a
  /// little and is lit from where the pointer or the finger is, and let go
  /// it springs back. The light follows a finger that moves.
  pub interactive: bool,
}

/// The wide blur of a glass: what is behind, blurred until only its colours
/// are left, laid over the picture the glass shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassHaze {
  /// The radius of the blur, as [`Glass::blur`].
  pub blur: f32,
  /// How much of it is laid over the picture, 0 to 1.
  pub amount: f32,
  /// How far the picture is then lifted to the haze where it is the darker
  /// of the two, 0 to 1: dark words behind a light glass all but go.
  pub lighten: f32,
  /// How far it is brought down to the haze where it is the lighter: the
  /// same for a dark glass.
  pub darken: f32,
}

/// The most a shape takes of its glass's lens, as parts of its shorter side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassFit {
  /// Of [`Glass::bend`].
  pub bend: f32,
  /// Of [`Glass::bezel`]; half the side is where a shape is curved all the
  /// way.
  pub bezel: f32,
}

impl GlassFit {
  /// The bend as it is, whatever the shape.
  pub const ANY: Self = Self {
    bend: 1000.0,
    bezel: 0.5,
  };
}

/// What a glass makes of the lightness of what is behind it: the lightest is
/// held back first, then all of it is fitted between a black and a white of
/// the glass's own. It is what keeps words on a glass readable with little
/// blur. In the steps of a screen, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassTone {
  /// What black behind the glass is through it.
  pub black: f32,
  /// What a full white would be, before it is held back.
  pub white: f32,
  /// Where the lightest is held back to: 1 holds back nothing.
  pub ceiling: f32,
}

impl GlassTone {
  /// Lightness as it is.
  pub const PLAIN: Self = Self {
    black: 0.0,
    white: 1.0,
    ceiling: 1.0,
  };
}

/// The thin dark line beside a glass, half a pixel wide, 0 to 1 deep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassOutline {
  /// At the edges that face left and right.
  pub sides: f32,
  /// At the ones that face up and down.
  pub ends: f32,
}

impl GlassOutline {
  /// No line.
  pub const NONE: Self = Self { sides: 0.0, ends: 0.0 };
}

/// What a glass becomes as it grows: all of this once its shorter side is
/// 160 logical pixels or more, nothing of it at 64 or less.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassLarge {
  /// See [`Glass::blur`].
  pub blur: f32,
  /// See [`GlassTone::ceiling`]. It is reached sooner than the rest, at 104
  /// pixels.
  pub ceiling: f32,
  /// The light it takes up from what is behind it: this much over anything
  /// lighter than a dark grey, a quarter of it over black.
  pub lift: f32,
  pub shadow: GlassShadow,
}

/// How much shows through a glass, between the two ends of the setting a
/// person has for it ("Liquid Glass" in the settings of iOS and macOS): 0
/// the clearest, 1 the most tinted, and 0.5, where the system puts it, is
/// the glass as its numbers say.
///
/// It is followed by the [haze](Glass::haze), the [tint](Glass::tinted) and
/// a clear glass's blur. A number an app gave by itself stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum GlassLevel {
  /// As the person set it, or as the app says for all of its glass
  /// ([`Theme::set_glass_level`](crate::app::theme::Theme::set_glass_level)).
  /// Where the system has no such setting, or does not tell it, 0.5.
  #[default]
  System,
  /// This much, whatever the person set.
  Fixed(f32),
}

/// The level of a glass whose person has set nothing (see [`GlassLevel`]).
pub const DEFAULT_GLASS_LEVEL: f32 = 0.5;

/// What a node hears when its glass turns to its other look (`Node::on_glass_look`): whether the glass is now
/// the dark one. Two are the same when they are the same function.
#[derive(Clone)]
pub struct GlassLookHandler(pub std::sync::Arc<dyn Fn(bool) + Send + Sync>);

impl PartialEq for GlassLookHandler {
  fn eq(&self, other: &Self) -> bool {
    std::sync::Arc::ptr_eq(&self.0, &other.0)
  }
}

impl std::fmt::Debug for GlassLookHandler {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str("GlassLookHandler")
  }
}

/// What a glass with two looks takes its look from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassFollows {
  /// As the system's glass does: on a phone a small one, a button or a bar,
  /// follows [what is behind it](Self::Backdrop), and every other one the
  /// [app's appearance](Self::Appearance).
  #[default]
  System,
  /// What is painted behind it: a button over a list that scrolls. In the
  /// light appearance it turns dark over a backdrop darker than the middle;
  /// in the dark appearance it is dark over all but a very light one.
  Backdrop,
  /// The app's appearance alone: the light look in a light theme and the
  /// dark look in a dark one (one whose page is dark), whatever is behind.
  Appearance,
}

impl GlassFollows {
  /// Whether a glass whose shorter side is `side` logical pixels goes by
  /// what is behind it, and not by the app's appearance.
  pub const fn backdrop(self, side: f32) -> bool {
    match self {
      Self::System => cfg!(any(target_os = "ios", target_os = "android")) && side <= SMALL_SIDE,
      Self::Backdrop => true,
      Self::Appearance => false,
    }
  }
}

/// The part of a glass that is another one in its dark look (see
/// [`Glass::over_dark`]). Each is as the glass's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassLook {
  pub haze: Option<GlassHaze>,
  pub tone: GlassTone,
  pub tint: Color,
  pub tinted: Option<Color>,
  pub brightness: f32,
  pub saturation: f32,
  pub rim: f32,
  pub outline: GlassOutline,
  pub shadow: GlassShadow,
  pub large: Option<GlassLarge>,
  /// The colour of what is on the glass.
  pub ink: Color,
}

/// How dark a backdrop must get for a glass that follows it to turn dark,
/// then how light for it to turn light, as [`backdrop_lightness`](crate::layout::glass_tone::backdrop_lightness)
/// measures it. Between the two a glass stays as it is, so one over a
/// backdrop near the line does not flicker. The system's glass turns at a
/// grey of 128 of 255 (0.54) in the light appearance, and in the dark one
/// stays dark up to a grey of 225 (0.9).
pub const fn glass_turns(dark_appearance: bool) -> (f32, f32) {
  if dark_appearance { (0.86, 0.9) } else { (0.51, 0.56) }
}

/// The shadow a glass casts: soft, straight down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassShadow {
  /// How far it is blurred, as a box shadow's blur.
  pub radius: f32,
  /// How far down it lies.
  pub y: f32,
  /// How dark it is under the glass, 0 to 1; half of that is seen where
  /// the shadow's own edge is.
  pub alpha: f32,
}

impl GlassShadow {
  /// No shadow.
  pub const NONE: Self = Self {
    radius: 0.0,
    y: 0.0,
    alpha: 0.0,
  };
}

/// The light a touch makes in a glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassTouch {
  /// Where, from the node's top left corner.
  pub x: f32,
  pub y: f32,
  /// How far the light reaches.
  pub radius: f32,
  /// How bright, 0 to 1.
  pub strength: f32,
}

/// The haze of the system's regular glass.
const HAZE: GlassHaze = GlassHaze {
  blur: 33.0,
  amount: 0.5,
  lighten: 0.9,
  darken: 0.0,
};

/// The shadow of the system's regular glass: next to nothing under a small
/// one, and `alpha` deep under a large one.
const SMALL_SHADOW: GlassShadow = GlassShadow {
  radius: 8.4,
  y: 8.0,
  alpha: 0.012,
};
const fn large_shadow(alpha: f32) -> GlassShadow {
  GlassShadow {
    radius: 50.6,
    y: 8.0,
    alpha,
  }
}

/// The shorter side up to which a glass is a small one, the one from which
/// it is a large one, and the one at which a large glass holds back what is
/// light as far as it does.
const SMALL_SIDE: f32 = 64.0;
const LARGE_SIDE: f32 = 160.0;
const DIMMED_SIDE: f32 = 104.0;

/// How much denser the tint of a large glass is, where it is the one that
/// follows the person's setting.
const LARGE_VEIL: f32 = 0.09;

impl Glass {
  /// The glass of buttons, bars, menus and panels: the system's regular
  /// glass. What is behind shows through, its lightness held between a
  /// black and a white that words on it can be read over, in a light look
  /// with dark words and a dark one with light words.
  pub const fn regular() -> Self {
    Self {
      blur: 0.0,
      haze: Some(HAZE),
      bend: 60.0,
      bezel: 20.0,
      fit: GlassFit { bend: 0.5, bezel: 0.25 },
      outside: 0.6,
      dispersion: 0.0,
      tone: GlassTone {
        black: 0.4,
        white: 1.03,
        ceiling: 0.94,
      },
      saturation: 1.2,
      brightness: 0.0,
      tint: Color::new(255, 255, 255, 51),
      tinted: Some(Color::new(255, 255, 255, 128)),
      rim: 0.24,
      rim_gain: 0.0,
      glow: 0.0,
      outline: GlassOutline {
        sides: 0.26,
        ends: 0.073,
      },
      shadow: SMALL_SHADOW,
      large: Some(GlassLarge {
        blur: 12.0,
        ceiling: 0.94,
        lift: 0.032,
        shadow: large_shadow(0.12),
      }),
      level: GlassLevel::System,
      amount: 1.0,
      touch: None,
      ink: Some(Color::new(0, 0, 0, 217)),
      over_dark: Some(GlassLook {
        haze: Some(GlassHaze {
          lighten: 0.0,
          darken: HAZE.lighten,
          ..HAZE
        }),
        tone: GlassTone {
          black: 0.125,
          white: 1.125,
          ceiling: 0.6,
        },
        tint: Color::new(0, 0, 0, 0),
        tinted: Some(Color::new(32, 32, 32, 128)),
        brightness: 0.0,
        saturation: 1.3,
        rim: 0.24,
        outline: GlassOutline { sides: 0.26, ends: 0.0 },
        shadow: SMALL_SHADOW,
        large: Some(GlassLarge {
          blur: 12.0,
          ceiling: 0.35,
          lift: 0.0,
          shadow: large_shadow(0.18),
        }),
        ink: Color::new(255, 255, 255, 255),
      }),
      follows: GlassFollows::System,
      interactive: false,
    }
  }

  /// The regular glass of a surface: a sheet, a panel, a sidebar. It is
  /// light or dark by the app's appearance on a phone too, however small it
  /// is, and never by what is behind it.
  pub const fn panel() -> Self {
    Self {
      follows: GlassFollows::Appearance,
      ..Self::regular()
    }
  }

  /// A glass that leaves what is behind nearly sharp, for over pictures and
  /// video: the system's clear glass. It looks the same over anything and
  /// gives no colour to what is on it: words on it need a backdrop that is
  /// calm, or dimmed.
  pub const fn clear() -> Self {
    Self {
      blur: 3.15,
      haze: Some(GlassHaze {
        amount: 0.0,
        lighten: 0.0,
        ..HAZE
      }),
      fit: GlassFit {
        bend: 0.65,
        bezel: 0.36,
      },
      outside: 0.0,
      tone: GlassTone {
        black: 0.125,
        white: 1.08,
        ceiling: 1.0,
      },
      saturation: 1.06,
      tint: Color::new(255, 255, 255, 0),
      tinted: None,
      rim: 0.37,
      rim_gain: 1.3,
      outline: GlassOutline { sides: 0.26, ends: 0.0 },
      shadow: GlassShadow::NONE,
      large: None,
      ink: None,
      over_dark: None,
      ..Self::regular()
    }
  }

  /// The glass in this colour, laid over what is behind by its alpha: a
  /// coloured glass has that colour over anything, with white on it where
  /// the colour is dark and black where it is light.
  pub fn tint(mut self, tint: Color) -> Self {
    self.tint = tint;
    self.tinted = None;
    self.over_dark = None;
    let luma = 0.2126 * f32::from(tint.r()) + 0.7152 * f32::from(tint.g()) + 0.0722 * f32::from(tint.b());
    self.ink = Some(if luma < 150.0 {
      Color::new(255, 255, 255, 255)
    } else {
      Color::new(0, 0, 0, 217)
    });
    self
  }

  /// One blur of `radius` in place of the glass's own two, at any size and
  /// whatever the person's setting (see [`Self::haze`]).
  pub const fn blur(mut self, radius: f32) -> Self {
    self.blur = radius;
    self.haze = None;
    if let Some(mut large) = self.large {
      large.blur = radius;
      self.large = Some(large);
    }
    if let Some(mut look) = self.over_dark {
      look.haze = None;
      if let Some(mut large) = look.large {
        large.blur = radius;
        look.large = Some(large);
      }
      self.over_dark = Some(look);
    }
    self
  }

  /// How much shows through: as the person set it in the system's settings,
  /// which it is unless told otherwise, or as the app says (see
  /// [`GlassLevel`]).
  pub const fn level(mut self, level: GlassLevel) -> Self {
    self.level = level;
    self
  }

  /// How much of what lies just outside the glass shows at its edge (see
  /// [`Self::outside`]).
  pub const fn outside(mut self, outside: f32) -> Self {
    self.outside = outside;
    self
  }

  /// How far inside itself the edge shows the backdrop from (see
  /// [`Self::bend`]), whatever the size of the shape.
  pub const fn bend(mut self, bend: f32) -> Self {
    self.bend = bend;
    self.fit.bend = GlassFit::ANY.bend;
    self
  }

  /// How wide the curved edge is (see [`Self::bezel`]), up to half the
  /// shape.
  pub const fn bezel(mut self, bezel: f32) -> Self {
    self.bezel = bezel;
    self.fit.bezel = GlassFit::ANY.bezel;
    self
  }

  pub const fn dispersion(mut self, dispersion: f32) -> Self {
    self.dispersion = dispersion;
    self
  }

  pub const fn saturation(mut self, saturation: f32) -> Self {
    self.saturation = saturation;
    self
  }

  pub const fn brightness(mut self, brightness: f32) -> Self {
    self.brightness = brightness;
    self
  }

  pub const fn rim(mut self, rim: f32) -> Self {
    self.rim = rim;
    self
  }

  pub const fn glow(mut self, glow: f32) -> Self {
    self.glow = glow;
    self
  }

  /// The shadow under the glass, in both of its looks and at any size.
  pub const fn shadow(mut self, shadow: GlassShadow) -> Self {
    self.shadow = shadow;
    if let Some(mut large) = self.large {
      large.shadow = shadow;
      self.large = Some(large);
    }
    if let Some(mut look) = self.over_dark {
      look.shadow = shadow;
      if let Some(mut large) = look.large {
        large.shadow = shadow;
        look.large = Some(large);
      }
      self.over_dark = Some(look);
    }
    self
  }

  /// How much of the material is there (see [`Self::amount`]).
  pub const fn amount(mut self, amount: f32) -> Self {
    self.amount = amount;
    self
  }

  /// The colour of what is on the glass (see [`Self::ink`]).
  pub const fn ink(mut self, ink: Option<Color>) -> Self {
    self.ink = ink;
    self
  }

  /// What the glass looks like over a dark backdrop; `None` for the same
  /// look over anything (see [`Self::over_dark`]).
  pub const fn over_dark(mut self, look: Option<GlassLook>) -> Self {
    self.over_dark = look;
    self
  }

  /// Whether the glass answers a press (see [`Self::interactive`]).
  pub const fn interactive(mut self, interactive: bool) -> Self {
    self.interactive = interactive;
    self
  }

  /// What decides between the two looks (see [`GlassFollows`]).
  pub const fn follows(mut self, follows: GlassFollows) -> Self {
    self.follows = follows;
    self
  }

  /// The glass as it looks when what is behind it is `dark` of the way to
  /// dark (0 over a light backdrop, 1 over a dark one): its own look, its
  /// look [over dark](Self::over_dark), or between the two. The result
  /// follows nothing.
  pub fn toned(&self, dark: f32) -> Self {
    let Some(look) = self.over_dark else {
      return *self;
    };
    let dark = dark.clamp(0.0, 1.0);
    let own = self.look(look.ink).lerp(&look, dark);
    Self {
      haze: own.haze,
      tone: own.tone,
      tint: own.tint,
      tinted: own.tinted,
      brightness: own.brightness,
      saturation: own.saturation,
      rim: own.rim,
      outline: own.outline,
      shadow: own.shadow,
      large: own.large,
      ink: Some(own.ink),
      over_dark: None,
      ..*self
    }
  }

  /// What of the glass its dark look has too, with `ink` where it names
  /// none.
  const fn look(&self, ink: Color) -> GlassLook {
    GlassLook {
      haze: self.haze,
      tone: self.tone,
      tint: self.tint,
      tinted: self.tinted,
      brightness: self.brightness,
      saturation: self.saturation,
      rim: self.rim,
      outline: self.outline,
      shadow: self.shadow,
      large: self.large,
      ink: match self.ink {
        Some(own) => own,
        None => ink,
      },
    }
  }

  /// The glass at the level the person set, `told`, or at its own where the
  /// app says so (see [`GlassLevel`]). The result follows no setting.
  pub fn at_level(&self, told: f32) -> Self {
    let level = match self.level {
      GlassLevel::System => told,
      GlassLevel::Fixed(level) => level,
    }
    .clamp(0.0, 1.0);
    // Below the middle what the glass adds goes, above it there comes more.
    let (less, more) = ((level * 2.0).min(1.0), (level * 2.0 - 1.0).max(0.0));
    let haze = |haze: GlassHaze| {
      let lifted = 0.75 + 0.25 * less;
      GlassHaze {
        amount: haze.amount * less + (1.0 - haze.amount) * more,
        lighten: haze.lighten * lifted,
        darken: haze.darken * lifted,
        ..haze
      }
    };
    let tint = |tint: Color, tinted: Option<Color>| match tinted {
      Some(tinted) if more > 0.0 => mix_color(tint, tinted, more),
      Some(_) => mix_color(Color::new(tint.r(), tint.g(), tint.b(), 0), tint, less),
      None => tint,
    };
    Self {
      blur: if self.haze.is_some() {
        self.blur * less
      } else {
        self.blur
      },
      haze: self.haze.map(haze),
      tint: tint(self.tint, self.tinted),
      level: GlassLevel::Fixed(DEFAULT_GLASS_LEVEL),
      over_dark: self.over_dark.map(|look| GlassLook {
        haze: look.haze.map(haze),
        tint: tint(look.tint, look.tinted),
        ..look
      }),
      ..*self
    }
  }

  /// The glass in its own look with a shorter side of `side` logical pixels
  /// (see [`GlassLarge`]), of which only the lift is left to add.
  fn sized(&self, side: f32) -> Self {
    let Some(large) = self.large else {
      return *self;
    };
    let grown = |full: f32| ((side - SMALL_SIDE) / (full - SMALL_SIDE)).clamp(0.0, 1.0);
    let t = grown(LARGE_SIDE);
    let tint = match self.tinted {
      Some(_) => {
        let alpha = f32::from(self.tint.a()) * (1.0 + LARGE_VEIL * t);
        Color::new(
          self.tint.r(),
          self.tint.g(),
          self.tint.b(),
          alpha.round().min(255.0) as u8,
        )
      }
      None => self.tint,
    };
    Self {
      blur: mix(self.blur, large.blur, t),
      tint,
      tone: GlassTone {
        ceiling: mix(self.tone.ceiling, large.ceiling, grown(DIMMED_SIDE)),
        ..self.tone
      },
      shadow: self.shadow.lerp(&large.shadow, t),
      large: Some(GlassLarge {
        lift: large.lift * t,
        ..large
      }),
      ..*self
    }
  }

  /// Lit by a touch (see [`GlassTouch`]).
  pub const fn touch(mut self, touch: Option<GlassTouch>) -> Self {
    self.touch = touch;
    self
  }

  /// The glass between this one and `other`, `t` of the way: every number
  /// and the tint go straight across.
  pub fn lerp(&self, other: &Self, t: f32) -> Self {
    let touch = match (self.touch, other.touch) {
      (Some(a), Some(b)) => Some(GlassTouch {
        x: mix(a.x, b.x, t),
        y: mix(a.y, b.y, t),
        radius: mix(a.radius, b.radius, t),
        strength: mix(a.strength, b.strength, t),
      }),
      (Some(a), None) => Some(GlassTouch {
        strength: a.strength * (1.0 - t),
        ..a
      }),
      (None, Some(b)) => Some(GlassTouch {
        strength: b.strength * t,
        ..b
      }),
      (None, None) => None,
    };
    let none = Color::new(0, 0, 0, 0);
    let own = self.look(none).lerp(&other.look(none), t);
    Self {
      blur: mix(self.blur, other.blur, t),
      haze: own.haze,
      bend: mix(self.bend, other.bend, t),
      bezel: mix(self.bezel, other.bezel, t),
      fit: GlassFit {
        bend: mix(self.fit.bend, other.fit.bend, t),
        bezel: mix(self.fit.bezel, other.fit.bezel, t),
      },
      outside: mix(self.outside, other.outside, t),
      dispersion: mix(self.dispersion, other.dispersion, t),
      tone: own.tone,
      saturation: own.saturation,
      brightness: own.brightness,
      tint: own.tint,
      tinted: own.tinted,
      rim: own.rim,
      rim_gain: mix(self.rim_gain, other.rim_gain, t),
      glow: mix(self.glow, other.glow, t),
      outline: own.outline,
      shadow: own.shadow,
      large: own.large,
      level: match (self.level, other.level) {
        (GlassLevel::Fixed(a), GlassLevel::Fixed(b)) => GlassLevel::Fixed(mix(a, b, t)),
        (a, b) => nearer(a, b, t),
      },
      amount: mix(self.amount, other.amount, t),
      touch,
      ink: match (self.ink, other.ink) {
        (Some(_), Some(_)) => Some(own.ink),
        (a, b) => nearer(a, b, t),
      },
      over_dark: match (self.over_dark, other.over_dark) {
        (Some(a), Some(b)) => Some(a.lerp(&b, t)),
        (a, b) => nearer(a, b, t),
      },
      follows: nearer(self.follows, other.follows, t),
      interactive: nearer(self.interactive, other.interactive, t),
    }
  }
}

impl GlassLook {
  /// The look `t` of the way from this one to `other`.
  fn lerp(&self, other: &Self, t: f32) -> Self {
    Self {
      haze: GlassHaze::between(self.haze, other.haze, t),
      tone: GlassTone {
        black: mix(self.tone.black, other.tone.black, t),
        white: mix(self.tone.white, other.tone.white, t),
        ceiling: mix(self.tone.ceiling, other.tone.ceiling, t),
      },
      tint: mix_color(self.tint, other.tint, t),
      tinted: match (self.tinted, other.tinted) {
        (Some(a), Some(b)) => Some(mix_color(a, b, t)),
        (a, b) => nearer(a, b, t),
      },
      brightness: mix(self.brightness, other.brightness, t),
      saturation: mix(self.saturation, other.saturation, t),
      rim: mix(self.rim, other.rim, t),
      outline: GlassOutline {
        sides: mix(self.outline.sides, other.outline.sides, t),
        ends: mix(self.outline.ends, other.outline.ends, t),
      },
      shadow: self.shadow.lerp(&other.shadow, t),
      large: match (self.large, other.large) {
        (Some(a), Some(b)) => Some(GlassLarge {
          blur: mix(a.blur, b.blur, t),
          ceiling: mix(a.ceiling, b.ceiling, t),
          lift: mix(a.lift, b.lift, t),
          shadow: a.shadow.lerp(&b.shadow, t),
        }),
        (a, b) => nearer(a, b, t),
      },
      ink: mix_color(self.ink, other.ink, t),
    }
  }
}

impl GlassHaze {
  /// The haze `t` of the way from `a` to `b`, where none is one that is
  /// not there yet.
  fn between(a: Option<Self>, b: Option<Self>, t: f32) -> Option<Self> {
    let none = |of: Self| Self {
      amount: 0.0,
      lighten: 0.0,
      darken: 0.0,
      ..of
    };
    let (a, b) = match (a, b) {
      (None, None) => return None,
      (Some(a), Some(b)) => (a, b),
      (Some(a), None) => (a, none(a)),
      (None, Some(b)) => (none(b), b),
    };
    Some(Self {
      blur: mix(a.blur, b.blur, t),
      amount: mix(a.amount, b.amount, t),
      lighten: mix(a.lighten, b.lighten, t),
      darken: mix(a.darken, b.darken, t),
    })
  }
}

impl GlassShadow {
  /// The shadow `t` of the way from this one to `other`.
  fn lerp(&self, other: &Self, t: f32) -> Self {
    Self {
      radius: mix(self.radius, other.radius, t),
      y: mix(self.y, other.y, t),
      alpha: mix(self.alpha, other.alpha, t),
    }
  }
}

/// The number `t` of the way from `a` to `b`.
fn mix(a: f32, b: f32, t: f32) -> f32 {
  a * (1.0 - t) + b * t
}

/// Of two things with nothing between them, the one `t` is nearer to.
fn nearer<T>(a: T, b: T, t: f32) -> T {
  if t < 0.5 { a } else { b }
}

/// The colour `t` of the way from `a` to `b`, channel by channel.
fn mix_color(a: Color, b: Color, t: f32) -> Color {
  let channel = |a: u8, b: u8| mix(f32::from(a), f32::from(b), t).round().clamp(0.0, 255.0) as u8;
  Color::new(
    channel(a.r(), b.r()),
    channel(a.g(), b.g()),
    channel(a.b(), b.b()),
    channel(a.a(), b.a()),
  )
}

impl Default for Glass {
  fn default() -> Self {
    Self::regular()
  }
}

/// Where the light on a glass's rim comes from when nothing says otherwise:
/// straight above the screen, so that the rim is lit the same all the way
/// round. The vector points toward the light across the screen, y down, and
/// is as long as the light is off to that side, up to 1: the edge that
/// faces it is lit more and the one that faces away less.
pub const DEFAULT_GLASS_LIGHT: [f32; 2] = [0.0, 0.0];

/// A glass as a render engine draws it: the shapes and the material, in
/// physical pixels of the window. Its [`BackdropCmd`](crate::layout::backdrop::BackdropCmd)
/// (the one whose `glass` is this command's index in
/// [`RenderList::glasses`](crate::layout::render_list::RenderList::glasses))
/// says when it is drawn, the blur, the clip and the opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassCmd {
  /// The boxes that are the glass; the first `count` are used.
  pub shapes: [RoundedBox; MAX_GLASS_SHAPES],
  pub count: usize,
  /// How near two shapes flow together.
  pub merge: f32,
  /// Each shape's lens: how far inward its very edge is read from, and how
  /// wide its curved edge is.
  pub lenses: [[f32; 2]; MAX_GLASS_SHAPES],
  /// What the outermost logical pixel shows of what is outside: how much,
  /// how far outward its very edge reads, and the width of the curve it
  /// reads by.
  pub outside: [f32; 3],
  pub dispersion: f32,
  /// The deviations of the two blurs the glass shows.
  pub pictures: GlassPictures,
  /// How much of the haze is laid over, and how far what is darker than it
  /// is lifted to it and what is lighter brought down.
  pub haze: [f32; 3],
  pub tone: GlassTone,
  pub saturation: f32,
  pub brightness: f32,
  /// The light a large one takes up (see [`GlassLarge::lift`]).
  pub lift: f32,
  /// The tint, premultiplied, 0 to 1.
  pub tint: [f32; 4],
  pub rim: f32,
  pub rim_gain: f32,
  /// How far round from straight up or down the rim's light reaches, in
  /// degrees.
  pub rim_spread: f32,
  pub glow: f32,
  /// The dark line outside the edges that face to the sides, and the ones
  /// that face up and down.
  pub outline: [f32; 2],
  /// The shadow's radius, how far down it lies, and its alpha.
  pub shadow: [f32; 3],
  /// Toward the light across the screen (see [`DEFAULT_GLASS_LIGHT`]).
  pub light: [f32; 2],
  /// A touch's light: its centre in the window, its radius, its strength.
  pub touch: [f32; 4],
  /// Physical pixels to a logical one: what the rim's light and the dark
  /// line are as wide as.
  pub point: f32,
}

/// A box no pixel is in: what the unused shapes of a [`GlassCmd`] hold.
pub const NO_GLASS_SHAPE: RoundedBox = RoundedBox {
  center: [0.0, 0.0],
  half: [0.0, 0.0],
  radii: [0.0; 4],
  inverse: [1.0, 0.0, 0.0, 1.0],
  scale: 1.0,
};

impl GlassCmd {
  /// The command of `glass` over `shapes` (already in physical pixels), with
  /// the material's lengths multiplied by `scale`. `merge` is in physical
  /// pixels, and `touch_origin` is the window pixel a [`GlassTouch`] is
  /// measured from. A `glass` of two looks is drawn in its own.
  pub fn new(
    glass: &Glass,
    shapes: &[RoundedBox],
    merge: f32,
    scale: f32,
    light: [f32; 2],
    touch_origin: [f32; 2],
  ) -> Self {
    let amount = glass.amount.clamp(0.0, 1.0);
    let mut boxes = [NO_GLASS_SHAPE; MAX_GLASS_SHAPES];
    let count = shapes.len().min(MAX_GLASS_SHAPES);
    boxes[..count].copy_from_slice(&shapes[..count]);
    let side = shorter_side(&boxes[..count], scale);
    let glass = glass.sized(side);
    let mut lenses = [[0.0, 1.0]; MAX_GLASS_SHAPES];
    for (lens, shape) in lenses.iter_mut().zip(&boxes[..count]) {
      // A shape turned or scaled as a whole has its lens scaled with it.
      let side = 2.0 * shape.half[0].min(shape.half[1]);
      *lens = [
        ((glass.bend * scale).min(glass.fit.bend * side) * shape.scale * amount).max(0.0),
        ((glass.bezel * scale).min(glass.fit.bezel * side) * shape.scale).max(1.0),
      ];
    }
    let alpha = f32::from(glass.tint.a()) / 255.0 * amount;
    let tint = [
      f32::from(glass.tint.r()) / 255.0 * alpha,
      f32::from(glass.tint.g()) / 255.0 * alpha,
      f32::from(glass.tint.b()) / 255.0 * alpha,
      alpha,
    ];
    let touch = glass.touch.map_or([0.0; 4], |touch| {
      [
        touch_origin[0] + touch.x * scale,
        touch_origin[1] + touch.y * scale,
        (touch.radius * scale).max(1.0),
        touch.strength.clamp(0.0, 1.0) * amount,
      ]
    });
    let part = |value: f32| value.clamp(0.0, 1.0) * amount;
    let haze = glass
      .haze
      .map_or([0.0; 3], |haze| [haze.amount, haze.lighten, haze.darken].map(part));
    let from_one = |value: f32| 1.0 + (value.max(0.0) - 1.0) * amount;
    Self {
      shapes: boxes,
      count,
      merge: merge.max(0.0),
      lenses,
      outside: [
        part(glass.outside),
        (side * 0.25).clamp(OUTSIDE_BEND[0], OUTSIDE_BEND[1]) * scale,
        (side * 0.2).clamp(OUTSIDE_BEND[0], OUTSIDE_BEND[1]) * scale,
      ],
      dispersion: glass.dispersion.clamp(0.0, 0.5),
      pictures: GlassPictures::new(&glass, haze != [0.0; 3], amount, scale),
      haze,
      tone: GlassTone {
        black: glass.tone.black.clamp(0.0, 1.0) * amount,
        white: from_one(glass.tone.white),
        ceiling: from_one(glass.tone.ceiling.min(1.0)),
      },
      saturation: from_one(glass.saturation),
      brightness: glass.brightness.clamp(-1.0, 1.0) * amount,
      lift: part(glass.large.map_or(0.0, |large| large.lift)),
      tint,
      rim: part(glass.rim),
      rim_gain: glass.rim_gain.max(0.0),
      rim_spread: mix(80.0, 90.0, ((side - 96.0) / 104.0).clamp(0.0, 1.0)),
      glow: part(glass.glow),
      outline: [glass.outline.sides, glass.outline.ends].map(part),
      shadow: [
        (glass.shadow.radius * scale).max(0.0),
        glass.shadow.y * scale,
        part(glass.shadow.alpha),
      ],
      light,
      touch,
      point: scale,
    }
  }

  /// The shorter side of its largest shape, in logical pixels: what a glass
  /// is small or large by (see [`GlassLarge`]).
  pub fn side(&self) -> f32 {
    shorter_side(self.shapes(), self.point)
  }

  /// The shapes in use.
  pub fn shapes(&self) -> &[RoundedBox] {
    &self.shapes[..self.count.min(MAX_GLASS_SHAPES)]
  }

  /// How far outside the glass a pixel of it may be read from: what the
  /// copy of the backdrop is grown by. The edge reads its bend inward, which
  /// is past the far side of a shape narrower than that, and by
  /// [`Self::outside`] outward. Where shapes flow together the way in is not
  /// straight across one of them, and the whole bend is allowed for.
  pub fn reach(&self) -> f32 {
    let past = self
      .shapes()
      .iter()
      .zip(&self.lenses)
      .map(|(shape, [bend, _])| {
        let across = match self.count {
          1 => 2.0 * shape.half[0].min(shape.half[1]) * shape.scale,
          _ => 0.0,
        };
        bend * (1.0 + self.dispersion) - across
      })
      .fold(0.0, f32::max);
    let past = if self.outside[0] > 0.0 {
      past.max(self.outside[1])
    } else {
      past
    };
    if past > 0.0 { past.ceil() + 1.0 } else { 0.0 }
  }

  /// How far outside the shapes the glass paints: its dark line and its
  /// shadow.
  pub fn spread(&self) -> f32 {
    let line = if self.outline != [0.0; 2] {
      self.point * 0.5
    } else {
      0.0
    };
    let shadow = if self.shadow[2] > 0.0 {
      // The shadow is under a hundredth of its darkness three quarters of its radius out.
      self.shadow[0] * 0.75 + self.shadow[1].abs()
    } else {
      0.0
    };
    let out = line.max(shadow);
    if out > 0.0 { out.ceil() + 1.0 } else { 0.0 }
  }

  /// The bounds of the shapes in the window: x0, y0, x1, y1. `None` without
  /// a shape.
  pub fn extent(&self) -> Option<[f32; 4]> {
    self
      .shapes()
      .iter()
      .filter(|shape| shape.half[0] > 0.0 && shape.half[1] > 0.0)
      .map(RoundedBox::extent)
      .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
  }

  /// The distance from the window pixel (`x`, `y`) to the glass's edge, in
  /// physical pixels: negative inside. The smooth union of the shapes'
  /// distances, as the shaders take it.
  pub fn distance(&self, x: f32, y: f32) -> f32 {
    let mut distance = f32::MAX;
    for shape in self.shapes() {
      distance = smooth_min(distance, box_distance(shape, x, y), self.merge);
    }
    distance
  }
}

/// The distance from (`x`, `y`) to the rounded edge of `shape`, in window
/// pixels; negative inside. A box without a size is infinitely far.
pub(crate) fn box_distance(shape: &RoundedBox, x: f32, y: f32) -> f32 {
  if !(shape.half[0] > 0.0 && shape.half[1] > 0.0) {
    return f32::MAX;
  }
  let (dx, dy) = (x - shape.center[0], y - shape.center[1]);
  let [a, b, c, d] = shape.inverse;
  let p = [a * dx + c * dy, b * dx + d * dy];
  let radius = match (p[0] >= 0.0, p[1] >= 0.0) {
    (false, false) => shape.radii[0],
    (true, false) => shape.radii[1],
    (true, true) => shape.radii[2],
    (false, true) => shape.radii[3],
  };
  let q = [p[0].abs() - shape.half[0] + radius, p[1].abs() - shape.half[1] + radius];
  (q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - radius) * shape.scale
}

/// The lower of two distances, rounded where they are within `k` of each
/// other: the union of two shapes with the corner between them filled in.
pub(crate) fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
  if k <= 0.0 || a == f32::MAX || b == f32::MAX {
    return a.min(b);
  }
  let h = (k - (a - b).abs()).max(0.0) / k;
  a.min(b) - h * h * k * 0.25
}

/// The shorter side of the largest of `shapes`, in logical pixels of
/// `scale` physical ones, as they are before they are turned or scaled.
fn shorter_side(shapes: &[RoundedBox], scale: f32) -> f32 {
  shapes
    .iter()
    .map(|shape| 2.0 * shape.half[0].min(shape.half[1]))
    .fold(0.0, f32::max)
    / scale.max(f32::EPSILON)
}

/// The least and the most the outermost pixel of a glass bends what is
/// outside it by, in logical pixels.
const OUTSIDE_BEND: [f32; 2] = [16.0, 24.0];

/// How much of its bend the glass pulls the backdrop in by `u` of the way
/// in from its edge over the bezel: all of it at the edge (0), none where
/// the glass is flat (1 and on). The edge is round, a quarter of a circle,
/// so it falls fast at first.
pub fn lens_pull(u: f32) -> f32 {
  let out = 1.0 - u.clamp(0.0, 1.0);
  1.0 - (1.0 - out * out).sqrt()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_glass_of_two_looks_is_between_them() {
    let glass = Glass::regular();
    let look = glass.over_dark.unwrap();
    let light = glass.toned(0.0);
    assert_eq!((light.tint, light.ink, light.tone), (glass.tint, glass.ink, glass.tone));
    assert_eq!(light.over_dark, None);
    let dark = glass.toned(1.0);
    assert_eq!((dark.tint, dark.tone, dark.shadow), (look.tint, look.tone, look.shadow));
    assert_eq!(dark.ink, Some(Color::new(255, 255, 255, 255)));
    // What is light is brought down to the haze in the dark look, and what is dark lifted to it in the light one.
    let lifts = |glass: Glass| glass.haze.map(|haze| (haze.lighten, haze.darken)).unwrap();
    assert_eq!((lifts(light), lifts(dark)), ((0.9, 0.0), (0.0, 0.9)));
    assert_eq!(lifts(glass.toned(0.5)), (0.45, 0.45));
    // A glass that follows nothing is itself over anything.
    assert_eq!(Glass::clear().toned(1.0), Glass::clear());
    // A coloured glass keeps its colour, with white on it where it is dark.
    let blue = Glass::regular().tint(Color::new(0, 122, 255, 200));
    assert_eq!(blue.toned(1.0), blue);
    assert_eq!(blue.ink, Some(Color::new(255, 255, 255, 255)));
  }

  #[test]
  fn a_glass_follows_the_persons_setting_and_a_number_of_the_apps_does_not() {
    let glass = Glass::regular();
    let middle = glass.at_level(DEFAULT_GLASS_LEVEL);
    assert_eq!(
      (middle.haze, middle.tint, middle.over_dark),
      (glass.haze, glass.tint, glass.over_dark)
    );
    // As the system's was read: how much of the haze, how far it lifts, and how much of the veil.
    for (level, amount, lighten, veil) in [
      (0.0, 0.0, 0.675, 0),
      (0.25, 0.25, 0.7875, 26),
      (0.75, 0.75, 0.9, 90),
      (1.0, 1.0, 0.9, 128),
    ] {
      let set = glass.at_level(level);
      let haze = set.haze.unwrap();
      assert!(
        (haze.amount - amount).abs() < 1e-5 && (haze.lighten - lighten).abs() < 1e-5,
        "{level}: {haze:?}"
      );
      assert_eq!(set.tint, Color::new(255, 255, 255, veil), "{level}");
      assert_eq!((set.bend, set.rim, set.shadow), (glass.bend, glass.rim, glass.shadow));
      // And it is not followed twice.
      assert_eq!(set.at_level(0.0), set);
    }
    assert_eq!(glass.at_level(0.75).toned(1.0).tint, Color::new(16, 16, 16, 64));
    // A clear glass is sharp at the one end and hazy at the other, and has no veil.
    let clear = Glass::clear();
    assert_eq!((clear.at_level(0.0).blur, clear.at_level(1.0).blur), (0.0, clear.blur));
    assert_eq!(clear.at_level(1.0).haze.unwrap().amount, 1.0);
    assert_eq!(clear.at_level(1.0).tint.a(), 0);
    // What the app said stays: a blur, a colour, and a level of its own.
    let blurred = glass.blur(8.0);
    assert_eq!((blurred.at_level(0.0).blur, blurred.at_level(0.0).haze), (8.0, None));
    let blue = glass.tint(Color::new(0, 122, 255, 200));
    assert_eq!(blue.at_level(1.0).tint, blue.tint);
    let fixed = glass.level(GlassLevel::Fixed(0.5));
    assert_eq!(
      (fixed.at_level(1.0).haze, fixed.at_level(1.0).tint),
      (glass.haze, glass.tint)
    );
  }

  #[test]
  fn a_glass_becomes_a_large_one_as_it_grows() {
    let glass = Glass::regular().toned(1.0);
    let large = glass.large.unwrap();
    let small = glass.sized(48.0);
    assert_eq!(
      (small.blur, small.tone, small.shadow),
      (glass.blur, glass.tone, glass.shadow)
    );
    let grown = glass.sized(300.0);
    assert_eq!(
      (grown.blur, grown.tone.ceiling, grown.shadow),
      (large.blur, large.ceiling, large.shadow)
    );
    let between = glass.sized(112.0);
    assert!(between.blur > small.blur && between.blur < grown.blur);
    assert_eq!(between.tone.ceiling, large.ceiling, "a dark one dims sooner");
    // The app's own blur and shadow are so at any size.
    let own = Glass::regular().blur(8.0).shadow(GlassShadow::NONE).toned(1.0);
    assert_eq!((own.sized(48.0).blur, own.sized(300.0).blur), (8.0, 8.0));
    assert_eq!(own.sized(300.0).shadow, GlassShadow::NONE);
  }

  #[test]
  fn on_a_desktop_a_glass_goes_by_the_apps_appearance() {
    let phone = cfg!(any(target_os = "ios", target_os = "android"));
    assert_eq!(GlassFollows::System.backdrop(48.0), phone);
    assert!(!GlassFollows::System.backdrop(200.0));
    assert!(GlassFollows::Backdrop.backdrop(200.0) && !GlassFollows::Appearance.backdrop(48.0));
  }

  fn pill(x: f32, y: f32, width: f32, height: f32) -> RoundedBox {
    RoundedBox::rect(x, y, width, height, [height * 0.5; 4])
  }

  fn cmd(shapes: &[RoundedBox], merge: f32) -> GlassCmd {
    GlassCmd::new(&Glass::regular(), shapes, merge, 1.0, DEFAULT_GLASS_LIGHT, [0.0, 0.0])
  }

  #[test]
  fn a_shape_is_as_far_as_its_rounded_edge() {
    let glass = cmd(&[pill(10.0, 10.0, 100.0, 40.0)], 0.0);
    assert!(
      (glass.distance(60.0, 30.0) + 20.0).abs() < 1e-4,
      "the middle is half the height in"
    );
    assert!((glass.distance(60.0, 10.0)).abs() < 1e-4, "the top edge");
    assert!((glass.distance(60.0, 0.0) - 10.0).abs() < 1e-4);
    // The corner of the box is outside the pill's round end.
    assert!(glass.distance(11.0, 11.0) > 0.0);
    assert_eq!(glass.extent(), Some([10.0, 10.0, 110.0, 50.0]));
  }

  #[test]
  fn shapes_near_each_other_flow_together() {
    let (left, right) = (pill(0.0, 0.0, 40.0, 40.0), pill(48.0, 0.0, 40.0, 40.0));
    // Between the two, 4 pixels from either.
    let apart = cmd(&[left, right], 0.0);
    assert!((apart.distance(44.0, 20.0) - 4.0).abs() < 1e-4);
    let joined = cmd(&[left, right], 24.0);
    assert!(joined.distance(44.0, 20.0) < 0.0, "the gap is glass");
    // Far from the other shape nothing changes.
    assert_eq!(joined.distance(-10.0, 20.0), apart.distance(-10.0, 20.0));
    // Moved apart by more than the merge, they are two again.
    let far = cmd(&[left, pill(80.0, 0.0, 40.0, 40.0)], 24.0);
    assert!(far.distance(60.0, 20.0) > 10.0, "the gap is no glass");
    assert!(
      (far.distance(41.0, 20.0) - 1.0).abs() < 1e-4,
      "and the edge is where it was"
    );
  }

  #[test]
  fn the_edge_pulls_in_and_the_middle_does_not() {
    assert_eq!(lens_pull(0.0), 1.0);
    assert_eq!(lens_pull(1.0), 0.0);
    assert_eq!(lens_pull(3.0), 0.0);
    // A quarter of a circle: a fifth of the way in two fifths of the bend are left.
    assert!((lens_pull(0.2) - 0.4).abs() < 1e-5, "{}", lens_pull(0.2));
    assert!(lens_pull(0.5) < 0.14);
  }

  #[test]
  fn a_lens_is_as_large_as_its_shape_lets_it_be() {
    let lens = |height: f32| cmd(&[pill(0.0, 0.0, 400.0, height)], 0.0).lenses[0];
    assert_eq!((lens(40.0), lens(80.0)), ([20.0, 10.0], [40.0, 20.0]));
    assert_eq!(lens(300.0), [60.0, 20.0]);
    // A bend and a bezel the app gave are so on any shape.
    let own = GlassCmd::new(
      &Glass::regular().bend(45.0).bezel(19.0),
      &[pill(0.0, 0.0, 100.0, 40.0), pill(0.0, 80.0, 100.0, 20.0)],
      0.0,
      1.0,
      DEFAULT_GLASS_LIGHT,
      [0.0, 0.0],
    );
    assert_eq!(own.lenses[..2], [[45.0, 19.0], [45.0, 10.0]]);
  }

  #[test]
  fn a_glass_is_read_past_its_edge() {
    let reach = |glass: Glass, shapes: &[RoundedBox]| {
      GlassCmd::new(&glass, shapes, 20.0, 1.0, DEFAULT_GLASS_LIGHT, [0.0, 0.0]).reach()
    };
    let (low, high) = (pill(0.0, 0.0, 100.0, 40.0), pill(0.0, 0.0, 100.0, 60.0));
    // The outermost pixel of the system's shows what is 16 outside.
    assert_eq!(reach(Glass::regular(), &[low]), 17.0);
    // 45 inward from the edge of a pill 40 high comes out 5 past it.
    let bent = Glass::regular().outside(0.0).bend(45.0);
    assert_eq!((reach(bent, &[low]), reach(bent, &[high])), (6.0, 0.0));
    // Shapes that flow together are read from anywhere within the bend.
    assert_eq!(reach(bent, &[high, pill(0.0, 70.0, 100.0, 60.0)]), 46.0);
  }

  #[test]
  fn a_glass_that_is_not_there_changes_nothing() {
    let glass = GlassCmd::new(
      &Glass::regular().amount(0.0),
      &[pill(0.0, 0.0, 100.0, 40.0)],
      0.0,
      2.0,
      DEFAULT_GLASS_LIGHT,
      [0.0, 0.0],
    );
    assert_eq!((glass.reach(), glass.spread()), (0.0, 0.0));
    assert_eq!(
      (glass.saturation, glass.brightness, glass.rim, glass.glow),
      (1.0, 0.0, 0.0, 0.0)
    );
    assert_eq!(
      (glass.tone, glass.haze, glass.outside[0]),
      (GlassTone::PLAIN, [0.0; 3], 0.0)
    );
    assert_eq!((glass.pictures.near, glass.pictures.halved), (0.0, false));
    assert_eq!(glass.tint, [0.0; 4]);
  }

  #[test]
  fn the_material_is_scaled_to_the_window() {
    let glass = GlassCmd::new(
      &Glass::regular().touch(Some(GlassTouch {
        x: 10.0,
        y: 5.0,
        radius: 30.0,
        strength: 0.5,
      })),
      &[pill(0.0, 0.0, 300.0, 120.0)],
      0.0,
      3.0,
      DEFAULT_GLASS_LIGHT,
      [100.0, 200.0],
    );
    // 40 high in logical pixels: a small glass.
    assert_eq!(glass.side(), 40.0);
    assert_eq!(glass.lenses[0], [60.0, 30.0]);
    assert_eq!(glass.touch, [130.0, 215.0, 90.0, 0.5]);
    assert_eq!((glass.shadow[1], glass.shadow[2]), (24.0, 0.012));
    // Half the pixels are enough where there are so many, and the haze is 16.5 logical pixels wide.
    assert_eq!(
      (glass.pictures.near, glass.pictures.halved, glass.pictures.haze),
      (0.0, true, 49.5)
    );
  }

  #[test]
  fn two_glasses_meet_half_way() {
    let half = Glass::regular().lerp(&Glass::clear(), 0.5);
    assert_eq!(half.blur, 1.575);
    assert_eq!(half.haze.unwrap().amount, 0.25);
    assert_eq!(half.tint, Color::new(255, 255, 255, 26));
    assert_eq!(half.amount, 1.0);
    // One without a haze meets it half way too, and a bend of the app's own starts from the system's.
    let own = Glass::regular().blur(8.0).bend(30.0);
    assert_eq!(Glass::regular().lerp(&own, 0.5).haze.unwrap().amount, 0.25);
    assert_eq!(Glass::regular().lerp(&own, 0.0).fit, Glass::regular().fit);
  }
}
