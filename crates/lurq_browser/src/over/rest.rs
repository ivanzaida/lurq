//! What became of the page: it crashed, does not answer, or could not be made.

use std::sync::Arc;

use lurq::{
  app::{
    component::{Component, DevtoolsInspectable},
    ctx::Ctx,
    events::MouseEvent,
    theme::PaletteColor,
  },
  components::Row,
  core::Signal,
  layout::Alignment,
  node::{Element, dimension::Dimension},
  ui::{Button, EmptyState, MessageBox, MessageBoxRole, MessageBoxVariant, current_locale, icons},
};

use super::{Place, asks::Keys, layer};
use crate::Life;

pub(super) struct RestHost {
  asks: Signal<bool>,
}

impl Component for RestHost {
  type Props = Place;

  fn create(ctx: &mut Ctx) -> Self {
    let life = ctx.props::<Place>().page.life().clone();
    let asks = Signal::new(false);
    let told = asks.clone();
    let stuck = move |life: &Life| {
      let is_stuck = *life == Life::Stuck;
      if told.with_untracked(|asks| *asks != is_stuck) {
        told.set(is_stuck);
      }
    };
    life.with_untracked(&stuck);
    ctx.watch(&life, stuck);
    Self { asks }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let place = ctx.props::<Place>().clone();
    let page = place.page.clone();
    let words = current_locale().web.clone();
    let lies = |title: &str, text: &str| {
      let page = page.clone();
      let again = Button::new(&words.load_again).on_click(move |_: MouseEvent| page.reload());
      let mut state = EmptyState::new(title)
        .icon(icons::REFRESH)
        .bordered(false)
        .action(again);
      if !text.is_empty() {
        state = state.description(text);
      }
      let full = Dimension::Pct(100.0);
      Row::new()
        .absolute(0.0, 0.0, full, full)
        .align_items(Alignment::Center)
        .background(PaletteColor::Background)
        .child(state)
    };
    match page.life().get() {
      Life::Crashed(_) => lies(&words.crashed, &words.crashed_text),
      Life::Failed(_) => lies(&words.not_started, ""),
      Life::Stuck if place.shows_stuck && self.asks.get() => {
        let asks = self.asks.clone();
        layer().child(ctx.mount::<OpenStuck>(Stuck { place, asks }))
      }
      _ => layer(),
    }
  }
}

#[derive(Clone)]
struct Stuck {
  place: Place,
  asks: Signal<bool>,
}

impl PartialEq for Stuck {
  fn eq(&self, other: &Self) -> bool {
    self.place == other.place
  }
}

impl DevtoolsInspectable for Stuck {}

struct OpenStuck(Keys);

impl Component for OpenStuck {
  type Props = Stuck;

  fn create(ctx: &mut Ctx) -> Self {
    let Stuck { place, asks } = ctx.props::<Stuck>().clone();
    Self(Keys::new(ctx, &place, move || !asks.get_untracked()))
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Stuck { place, asks } = ctx.props::<Stuck>().clone();
    let words = current_locale().web.clone();
    let waits = Arc::new(move || asks.set(false));
    let (wait, stop) = (Arc::clone(&waits), Arc::clone(&waits));
    let dialog = MessageBox::new(Signal::new(true))
      .inline(true)
      .variant(MessageBoxVariant::Warning)
      .title(&words.stuck)
      .description(&words.stuck_text)
      .answer(&words.wait, MessageBoxRole::Cancel, move || wait())
      .answer(&words.stop, MessageBoxRole::Default, move || {
        stop();
        place.page.stop();
      });
    self.0.over(dialog, Some(waits))
  }
}
