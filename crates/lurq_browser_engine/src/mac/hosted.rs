use std::{
  cell::{Cell, RefCell},
  collections::HashMap,
  ffi::c_void,
  rc::Rc,
  sync::Arc,
};

use objc2::rc::Retained;
use objc2_foundation::{
  NSKeyValueObservingOptions, NSObjectNSKeyValueObserverRegistration, NSString, NSURL, NSURLRequest,
};
use objc2_web_kit::{WKFrameInfo, WKNavigation};
use serde_json::{Value, json};

use super::{
  HOSTS, Host,
  agent::Presses,
  alive::Alive,
  asks::{address, url},
  coming::Coming,
  data,
  ears::Ears,
  hand::Hand,
  makes::Made,
  plan::{Laid, Plan},
  traffic::Traffic,
  turns,
  view::View,
  world,
};
use crate::{Area, Error, Items, PageEvent, What, input::Input, kept, pending::Promise};

pub(super) type OnEvent = Arc<dyn Fn(PageEvent) + Send + Sync>;

/// What WebKit tells of a view by its properties.
const TOLD: [&str; 4] = ["URL", "title", "canGoBack", "canGoForward"];

pub(crate) struct Hosted {
  pub(crate) id: u64,
  pub(super) plan: Rc<Plan>,
  pub(super) view: Retained<View>,
  pub(super) ears: Retained<Ears>,
  /// Physical pixels of the page in a CSS pixel, and in a point of the window it is drawn in.
  pub(super) scale: Cell<f64>,
  pub(super) points: Cell<f64>,
  /// The frames whose documents have a script of ours, by its number.
  pub(super) frames: RefCell<HashMap<String, Retained<WKFrameInfo>>>,
  /// What servers answered for documents, by their addresses: the scripts are not told.
  pub(super) answers: RefCell<HashMap<String, isize>>,
  /// What the input of files pressed last takes.
  pub(super) accepts: RefCell<String>,
  pub(super) cursor: Cell<Option<u32>>,
  /// An address that is shown in place of its page, with why there is none.
  pub(super) is_shown_why: RefCell<Option<String>>,
  /// Where it was last told to go.
  pub(super) went: RefCell<Option<(Retained<WKNavigation>, String)>>,
  told: RefCell<Option<String>>,
  pub(crate) alive: Alive,
  pub(super) coming: Coming,
  pub(super) traffic: Traffic,
  pub(super) hand: Hand,
  pub(super) presses: Presses,
}

pub(crate) fn close(id: u64) {
  let plan = HOSTS.with_borrow_mut(|all| all.plans.remove(&id));
  // One let go of before it was made is closed once more as it is there.
  let plan = plan.or_else(|| Some(Rc::clone(&Host::page(id)?.plan)));
  leave(id);
  if let Some(plan) = plan {
    Host::ends(plan.of.engine, &plan.of.options.profile);
  }
}

/// Lets go of the view the page is in, if any.
pub(super) fn leave(id: u64) {
  // What waits for the app is answered while there is one to answer.
  if let Some(page) = Host::page(id) {
    page.wakes();
  }
  kept::let_go(|of| of == id);
  let Some(page) = HOSTS.with_borrow_mut(|all| all.pages.remove(&id)) else {
    return;
  };
  // SAFETY: called on the main thread, and what was given is taken back.
  unsafe {
    for name in TOLD {
      page
        .view
        .removeObserver_forKeyPath(&page.ears, &NSString::from_str(name));
    }
    page.view.setNavigationDelegate(None);
    page.view.setUIDelegate(None);
    let ours = page.view.configuration().userContentController();
    ours.removeAllScriptMessageHandlers();
    ours.removeAllUserScripts();
    page.view.stopLoading();
  }
  page.plan.of.spoken.parts(&page.view);
  page.plan.stage().has(None);
  page.hand.lets_go();
  // Often it is in a call of the view's own.
  turns::next(move || drop(page));
}

impl Hosted {
  pub(super) fn new(plan: Rc<Plan>, Made { view, ears }: Made) -> Rc<Self> {
    for name in TOLD {
      // SAFETY: taken back in `leave`.
      unsafe {
        view.addObserver_forKeyPath_options_context(
          &ears,
          &NSString::from_str(name),
          NSKeyValueObservingOptions::empty(),
          std::ptr::null_mut::<c_void>(),
        );
      }
    }
    Rc::new(Self {
      id: plan.of.id,
      plan,
      view,
      ears,
      scale: Cell::new(1.0),
      points: Cell::new(1.0),
      frames: RefCell::default(),
      answers: RefCell::default(),
      accepts: RefCell::default(),
      cursor: Cell::default(),
      is_shown_why: RefCell::default(),
      went: RefCell::default(),
      told: RefCell::default(),
      alive: Alive::default(),
      coming: Coming::default(),
      traffic: Traffic::default(),
      hand: Hand::default(),
      presses: Presses::default(),
    })
  }

  /// Gives the size of the frames in pixels: of whole points, as a window is.
  pub(super) fn lay(&self, (size, scale): Laid) -> (u32, u32) {
    let points = self.plan.stage().lay(size, scale);
    self.points.set(points);
    self.scale.set(scale * self.plan.zoom.get());
    // SAFETY: a plain number.
    unsafe { self.view.setPageZoom(self.scale.get() / points) };
    let side = |side: u32| ((f64::from(side) / points).ceil() * points).round() as u32;
    (side(size.0), side(size.1))
  }

  /// Where the page is.
  pub(super) fn address(&self) -> String {
    // SAFETY: called on the main thread.
    address(unsafe { self.view.URL() }.as_deref())
  }

  pub(super) fn go(&self, address: &str) -> Option<Retained<WKNavigation>> {
    let there = url(address)?;
    // SAFETY: called on the main thread.
    let goes = unsafe {
      match there.isFileURL() {
        // Else a file has none of those beside it.
        true => {
          let all = NSURL::fileURLWithPath(&NSString::from_str("/"));
          self.view.loadFileURL_allowingReadAccessToURL(&there, &all)
        }
        false => self.view.loadRequest(&NSURLRequest::requestWithURL(&there)),
      }
    };
    *self.went.borrow_mut() = goes.clone().zip(Some(address.to_owned()));
    goes
  }

  /// One of `TOLD`.
  pub(super) fn changed(&self, name: &str) {
    // SAFETY: called on the main thread.
    unsafe {
      match name {
        // On its way elsewhere, it is where it was.
        "URL" if !self.alive.on_its_way.get() => self.is_at(),
        "title" => {
          let title = self.view.title().map(|title| title.to_string()).unwrap_or_default();
          if !title.is_empty() {
            self.plan.say(PageEvent::Title(title));
          }
        }
        "canGoBack" | "canGoForward" => self.plan.say(PageEvent::History {
          back: self.view.canGoBack(),
          forward: self.view.canGoForward(),
        }),
        _ => {}
      }
    }
  }

  pub(super) fn is_at(&self) {
    let address = self.address();
    if address.is_empty() || self.told.borrow().as_ref() == Some(&address) {
      return;
    }
    *self.told.borrow_mut() = Some(address.clone());
    *self.plan.at.borrow_mut() = Some(address.clone());
    if self.plan.of.journal.options().is_on() {
      self.plan.of.journal.write(What::Went(address.clone()));
    }
    self.plan.say(PageEvent::Address(address));
  }

  /// WebKit has no protocol of DevTools.
  pub(crate) fn answer_app(&self, _method: &str, _params: &Value, answer: Promise<Value>) {
    answer.keep(Err(Error::Refused("on macOS there is no DevTools protocol".into())));
  }

  pub(crate) fn eval(self: &Rc<Self>, script: &str, answer: Promise<Value>) {
    let script = script.to_owned();
    self.once_free(Box::new(move |page| match page {
      Ok(page) => {
        page.hand.press();
        page.alive.owes.set(page.alive.owes.get() + 1);
        let of = Rc::downgrade(page);
        world::evaluate(&page.view.clone().into_super(), &script, move |said| {
          let page = of.upgrade();
          page
            .iter()
            .for_each(|page| page.alive.owes.set(page.alive.owes.get() - 1));
          match (said, page) {
            (Err(Error::Crashed), Some(page)) => page.once_fallen(move || answer.keep(Err(Error::Crashed))),
            (said, _) => answer.keep(said),
          }
        });
      }
      Err(why) => answer.keep(Err(why)),
    }));
  }

  pub(crate) fn storage(&self, area: Area, answer: Promise<Items>) {
    data::page_storage(self, area, answer);
  }

  pub(crate) fn change_storage(&self, area: Area, changes: Vec<(String, Option<String>)>, answer: Promise<()>) {
    data::change_page_storage(self, area, &changes, answer);
  }

  pub(crate) fn memory(&self, answer: Promise<u64>) {
    answer.keep(Err(Error::Refused(
      "on macOS it is not told which process a page is in".into(),
    )));
  }

  /// The system's own lists go where the page loses the focus.
  pub(crate) fn dismiss(&self) {
    if self.plan.of.options.system_pickers {
      self.plan.stage().has_focus(false);
      self.plan.stage().has_focus(true);
    }
  }

  /// WebKit has no way for an app to say which end of the page the focus comes from.
  pub(crate) fn enter(&self, _back: bool) {}

  pub(crate) fn input(self: &Rc<Self>, input: Input) {
    if let Some(input) = self.waits_for_keys(input) {
      self.gives(input);
    }
  }

  pub(super) fn gives(self: &Rc<Self>, input: Input) {
    self.plan.is_placed();
    if !matches!(&input, Input::Mouse { what, .. } if !what.is_press()) {
      self.hand.press();
      self.is_waited_for();
    }
    match input {
      Input::Key(key) => self.key(&key),
      Input::Text(text) => self.types(&text),
      Input::Composition(text) => self.composes(&text),
      Input::Mouse {
        x,
        y,
        held,
        modifiers,
        what,
      } => self.mouse((x, y), held, modifiers, what),
      Input::Touch { x, y, pen, what, .. } => self.touch((x, y), pen, what),
      Input::Drag { x, y, what } => self.dragged((x, y), what),
    }
  }

  /// Tells the page's own world, by `js/own.js`.
  pub(super) fn tell(&self, frame: Option<&WKFrameInfo>, what: &str, data: &Value) {
    let tells = format!("void lurqTell({}, {data})", json!(what));
    world::ask(&self.view, frame, &tells, |_| {});
  }
}
