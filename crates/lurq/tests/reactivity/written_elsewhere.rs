//! A signal written on another thread while the window renders.

use std::{
  sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
  },
  thread,
  time::{Duration, Instant},
};

use lurq::{
  app::{component::Component, ctx::Ctx},
  components::Column,
  core::Signal,
  node::Element,
};

use crate::support::window::Window;

/// A component `deep` levels above the two at the bottom: one reads `written`, the other `beside`.
#[derive(Clone)]
struct Given {
  deep: usize,
  written: Signal<u64>,
  beside: Signal<u64>,
  drawn: Arc<AtomicU64>,
}

impl PartialEq for Given {
  fn eq(&self, other: &Self) -> bool {
    self.deep == other.deep
  }
}

#[cfg(feature = "devtools")]
impl lurq::app::component::DevtoolsInspectable for Given {
  fn write_info(&self, _: &mut Vec<lurq::app::component::ComponentInfo>) {}
}

struct Nested;

impl Component for Nested {
  type Props = Given;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let given = ctx.props::<Given>().clone();
    let within: &[usize] = match given.deep {
      0 => {
        given.beside.get();
        &[]
      }
      1 => {
        given.drawn.store(given.written.get(), Ordering::SeqCst);
        &[]
      }
      2 => &[1, 0],
      deep => &[deep - 1],
    };
    let within = within.iter().map(|deep| {
      ctx.mount::<Nested>(Given {
        deep: *deep,
        ..given.clone()
      })
    });
    Column::new().with_children(within.collect::<Vec<_>>())
  }
}

/// Hours of an app in two seconds: the marks of a write and the end of a refresh meet by chance. The unit tests of
/// `app::ctx` hold one of the two in the middle.
#[test]
fn a_signal_written_while_the_window_renders_beside_its_reader_is_drawn() {
  let (written, beside, drawn) = (Signal::new(0), Signal::new(0), Arc::new(AtomicU64::new(0)));
  let given = Given {
    deep: 14,
    written: written.clone(),
    beside: beside.clone(),
    drawn: drawn.clone(),
  };
  let mut window = Window::of(200, 200, move |ctx| ctx.mount::<Nested>(given.clone()));
  let is_written = Arc::new(AtomicU64::new(0));
  let (asks, asked) = mpsc::channel();
  let says = is_written.clone();
  thread::spawn(move || {
    for round in asked {
      written.set(round);
      says.store(round, Ordering::SeqCst);
    }
  });

  let began = Instant::now();
  for round in 1.. {
    asks.send(round).unwrap();
    while is_written.load(Ordering::SeqCst) != round {
      beside.update(|times| *times += 1);
      window.tree.pass_headless(&mut window.app);
    }
    window.turn();
    assert_eq!(
      drawn.load(Ordering::SeqCst),
      round,
      "the write of round {round} is not drawn"
    );
    if began.elapsed() > Duration::from_secs(2) {
      break;
    }
  }
}
