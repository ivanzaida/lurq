//! What a render reads of the theme renders it again as the theme changes, by whichever way it was read: through
//! the context's theme or the current one, a palette's color, a style of text or a size.

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use lurq::{
  app::{
    App, Tree,
    component::Component,
    ctx::Ctx,
    theme::{PaletteColor, Theme, TypographyStyle},
  },
  components::Row,
  node::{Element, color::Color},
  ui::current_theme,
};

use crate::support::run_pass_in;

type Read = Arc<dyn Fn(&mut Ctx) + Send + Sync>;

#[derive(Clone, lurq::DevtoolsInspectable)]
struct Props {
  #[devtools_ignore]
  read: Read,
  #[devtools_ignore]
  renders: Arc<AtomicUsize>,
}

impl PartialEq for Props {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.read, &other.read)
  }
}

struct Reader;

impl Component for Reader {
  type Props = Props;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Props { read, renders } = ctx.props::<Props>().clone();
    renders.fetch_add(1, Ordering::Relaxed);
    read(ctx);
    Row::new()
  }
}

/// How many times a component whose render does `read` renders for one change of the theme.
fn renders_for_a_change(read: impl Fn(&mut Ctx) + Send + Sync + 'static) -> usize {
  let renders = Arc::new(AtomicUsize::new(0));
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.mount_root::<Reader>(
    &mut app,
    Props {
      read: Arc::new(read),
      renders: renders.clone(),
    },
  );
  run_pass_in(&mut tree, &mut app);
  run_pass_in(&mut tree, &mut app);
  let before = renders.load(Ordering::Relaxed);
  app
    .theme()
    .set_palette_color(PaletteColor::Primary, Color::new(255, 0, 0, 255));
  run_pass_in(&mut tree, &mut app);
  run_pass_in(&mut tree, &mut app);
  renders.load(Ordering::Relaxed) - before
}

#[test]
fn every_read_of_the_current_theme_follows_it() {
  let reads: [(&str, fn(&Theme)); 7] = [
    ("palette", |theme| _ = theme.palette()),
    ("palette_color", |theme| _ = theme.palette_color(PaletteColor::Primary)),
    ("typography_style", |theme| {
      _ = theme.typography_style(TypographyStyle::Body)
    }),
    ("default_text_style", |theme| _ = theme.default_text_style()),
    ("spacing", |theme| _ = theme.spacing()),
    ("radii", |theme| _ = theme.radii()),
    ("density", |theme| _ = theme.density()),
  ];
  for (name, read) in reads {
    assert_eq!(renders_for_a_change(move |_| read(&current_theme())), 1, "{name}");
  }
}

#[test]
fn a_render_that_reads_no_theme_is_not_rendered_by_it() {
  assert_eq!(renders_for_a_change(|_| {}), 0);
}
