//! A page among what reads the screen finds in the app's window: WebKit's own view, told as a part of it.

#[path = "../../../lurq_browser_engine/tests/common/mod.rs"]
mod common;
#[path = "../stage/mod.rs"]
mod stage;

use common::Folder;
use lurq::{
  app::{
    App, Tree,
    component::{Component, DevtoolsInspectable},
    ctx::Ctx,
  },
  components::Row,
  core::Signal,
  node::Element,
};
use lurq_browser::{Browser, EngineOptions, PageOptions, WebPage, WebView};
use stage::Stage;

#[derive(Clone)]
struct Shown(Signal<Option<WebPage>>);

impl PartialEq for Shown {
  fn eq(&self, other: &Self) -> bool {
    self.0.id() == other.0.id()
  }
}

impl DevtoolsInspectable for Shown {}

struct Root;

impl Component for Root {
  type Props = Shown;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let room = Row::new().size(1280.0, 760.0);
    match ctx.props::<Shown>().0.get() {
      Some(page) => room.child(WebView::new(&page)),
      None => room,
    }
  }
}

fn stage_of(shown: &Signal<Option<WebPage>>) -> Stage {
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.mount_root::<Root>(&mut app, Shown(shown.clone()));
  Stage::new(app, tree)
}

pub fn a_page_is_told_of_in_the_window_that_shows_it() {
  let folder = Folder::new("spoken");
  let browser = Browser::start(EngineOptions {
    folder: folder.0.clone(),
    ..Default::default()
  })
  .unwrap();
  let page = browser.open("data:text/html,<title>Hats</title><h1>Hats", PageOptions::default());
  let (here, there) = (Signal::new(Some(page.clone())), Signal::new(None));
  let (mut one, mut other) = (stage_of(&here), stage_of(&there));
  let told = |stage: &mut Stage, pages| {
    stage.until(&format!("{pages} told of"), |stage| {
      (stage.window.pages_told() == pages).then_some(())
    });
  };
  told(&mut one, 1);
  assert_eq!(other.window.pages_told(), 0);

  here.set(None);
  there.set(Some(page));
  told(&mut one, 0);
  told(&mut other, 1);
  there.set(None);
  told(&mut other, 0);
}
