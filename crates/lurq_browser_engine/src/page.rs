use std::{
  collections::HashSet,
  rc::Rc,
  sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
  },
  time::Duration,
};

use serde_json::Value;

use crate::{
  Area, Error, FrameStats, Items, Journal, Pending, Settle, Settled,
  input::Input,
  kept,
  pending::{Promise, pending},
  secrets::{Held, Secrets},
  settling::{Sent, settled},
  sys::{Bell, Host, Hosted, Plan, Spoken, Thread, Way, close, turns},
};

/// Told of the page, or why there is none.
pub(crate) type Asked = Box<dyn FnOnce(Result<&Rc<Hosted>, Error>) + Send>;

/// A caret past the last letter has no box of its own: the letter's is taken.
const CARET: &str = r"(() => {
  const physical = (...sides) => sides.map(side => side * devicePixelRatio);
  let at = document.activeElement;
  while (at?.shadowRoot?.activeElement) at = at.shadowRoot.activeElement;
  if (!at || at === document.body) return null;
  const said = getSelection();
  if (at.isContentEditable && said.rangeCount) {
    const range = said.getRangeAt(0).cloneRange();
    range.collapse(false);
    let box = range.getClientRects()[0];
    if (box) return physical(box.left, box.top, 1, box.height);
    range.setStart(range.endContainer, Math.max(0, range.endOffset - 1));
    box = [...range.getClientRects()].at(-1);
    if (box) return physical(box.right, box.top, 1, box.height);
  }
  const { left, top, width, height } = at.getBoundingClientRect();
  return physical(left, top, width, height);
})()";

pub(crate) enum State {
  /// Being made, with what is to be done then.
  Opening(Vec<Asked>),
  /// It fell and is brought back, with what is to be done then.
  Coming(Vec<Asked>),
  Open,
  /// It crashed or could not be made, and waits to be brought back.
  Down(Error),
  Gone,
}

#[derive(Clone)]
pub struct Page(pub(crate) Arc<Opened>);

pub(crate) struct Opened {
  pub(crate) id: u64,
  pub(crate) thread: Arc<Thread>,
  pub(crate) bell: Arc<Bell>,
  pub(crate) state: Arc<Mutex<State>>,
  pub(crate) journal: Journal,
  pub(crate) secrets: Secrets,
  /// Of `StaysAwake`.
  pub(crate) held: Arc<AtomicUsize>,
  pub(crate) spoken: Arc<Spoken>,
}

impl Drop for Opened {
  fn drop(&mut self) {
    self.bell.stop();
    let id = self.id;
    *self.state.lock().unwrap() = State::Gone;
    self.thread.run(move || close(id));
  }
}

impl PartialEq for Page {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.0, &other.0)
  }
}

impl std::fmt::Debug for Page {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_tuple("Page").field(&self.0.id).finish()
  }
}

impl Page {
  fn tell(&self, work: Asked) {
    let Some(work) = wait(&self.0.state, work) else { return };
    let (id, state) = (self.0.id, Arc::clone(&self.0.state));
    self.0.thread.run(move || match Host::page(id) {
      Some(page) if page.alive.fallen.get().is_none() => work(Ok(&page)),
      // It fell since.
      _ => {
        if let Some(work) = wait(&state, work) {
          work(Err(Error::Gone));
        }
      }
    });
  }

  /// A page that is not there has nothing done to it.
  pub(crate) fn with(&self, work: impl FnOnce(&Rc<Hosted>) + Send + 'static) {
    self.tell(Box::new(move |page| {
      if let Ok(page) = page {
        page.used();
        work(page);
      }
    }));
  }

  fn act(&self, way: Way) {
    let id = self.0.id;
    // One that comes back goes elsewhere at once: what brings it may never end.
    let is_revived = {
      let mut state = self.0.state.lock().unwrap();
      let (is_revived, now) = match &*state {
        State::Down(Error::Crashed) => (true, Some(State::Coming(Vec::new()))),
        State::Down(_) => (true, Some(State::Opening(Vec::new()))),
        now => (matches!(now, State::Coming(_)), None),
      };
      if let Some(now) = now {
        *state = now;
      }
      is_revived
    };
    if is_revived {
      self.0.thread.run(move || {
        if let Some(plan) = Host::plan(id) {
          plan.revive(way);
        }
      });
    } else {
      self.with(move |page| {
        page.act(way);
      });
    }
  }

  pub fn go(&self, address: &str) {
    self.act(Way::To(address.to_owned()));
  }

  pub fn back(&self) {
    self.act(Way::Back);
  }

  pub fn forward(&self) {
    self.act(Way::Forward);
  }

  /// Loads the page again, and brings one that crashed back.
  ///
  /// Where a form led to the page, Windows sends the form again with no word to anyone, so what was ordered by it is
  /// ordered twice: an app that would not have that asks the person first. macOS asks for the address alone, as both
  /// do for a page that crashed.
  pub fn reload(&self) {
    self.act(Way::Again);
  }

  /// As `reload`, but never sends a form again: for an agent.
  #[doc(hidden)]
  pub fn reload_unsent(&self) {
    self.act(Way::Unsent);
  }

  /// Stops what loads, and a script that never ends.
  pub fn stop(&self) {
    if matches!(*self.0.state.lock().unwrap(), State::Coming(_)) {
      let id = self.0.id;
      self.0.thread.run(move || {
        if let Some(plan) = Host::plan(id) {
          plan.stop();
        }
      });
      return;
    }
    self.with(|page| page.stop());
  }

  /// What the processes that show the page take, in bytes. Pages of one site may be in one process, which is then of
  /// each. Refused on macOS, which does not tell it.
  pub fn memory(&self) -> Pending<u64> {
    let (promise, answer) = pending();
    self.tell(Box::new(move |page| match page {
      Ok(page) => page.memory(promise),
      Err(error) => promise.keep(Err(error)),
    }));
    answer
  }

  pub fn input(&self, input: Input) {
    self.with(move |page| page.input(input));
  }

  /// Closes what the system draws over the page, a `<select>`'s list among them: what shows the page lost the focus.
  pub fn dismiss(&self) {
    self.tell(Box::new(|page| drop(page.map(|page| page.dismiss()))));
  }

  /// Where text is typed, in physical pixels of the page: x, y, width and height. The caret where the page says it,
  /// else the field.
  pub fn caret(&self) -> Pending<Option<[f64; 4]>> {
    let said = self.ask(|page, answer| page.eval_after_input(CARET, answer));
    said.map(|said: Value| {
      let at: Option<Vec<_>> = said.as_array().map(|at| at.iter().filter_map(Value::as_f64).collect());
      Ok(at.and_then(|at| at.try_into().ok()))
    })
  }

  /// How large the page is shown: 1 is as it is made. It stays so for a page that crashed and is loaded again.
  pub fn zoom(&self, zoom: f64) {
    self.plan(move |plan| plan.zooms(zoom));
  }

  /// Whether what shows the page has the focus. A page is told that it has it until this says otherwise, and on
  /// macOS always.
  pub fn focus(&self, has: bool) {
    self.plan(move |plan| plan.focuses(has));
  }

  /// The focus goes into the page at its first stop of Tab, or with `back` at its last. The page asks for the focus to
  /// go on with `PageEvent::FocusLeaves`. On macOS it stays where it was in the page.
  pub fn enter(&self, back: bool) {
    self.with(move |page| page.enter(back));
  }

  fn plan(&self, work: impl FnOnce(&Rc<Plan>) + Send + 'static) {
    let id = self.0.id;
    self.0.thread.run(move || {
      if let Some(plan) = Host::plan(id) {
        work(&plan);
      }
    });
  }

  /// Where the page is shown, or whether it is, is no longer as it was.
  pub fn look(&self) {
    self.0.bell.look();
  }

  pub fn frame_stats(&self) -> FrameStats {
    *self.0.bell.stats.lock().unwrap()
  }

  /// Has `work` answer on the browser's thread.
  pub(crate) fn ask<T: Send + 'static>(
    &self,
    work: impl FnOnce(&Rc<Hosted>, Promise<T>) + Send + 'static,
  ) -> Pending<T> {
    let (promise, answer) = pending();
    self.tell(Box::new(move |page| match page {
      Ok(page) => {
        page.used();
        work(page, promise);
      }
      Err(error) => promise.keep(Err(error)),
    }));
    answer
  }

  /// Any method of the DevTools protocol. WebKit has none: it is refused on macOS.
  ///
  /// A hidden page draws nothing, so what waits for a frame of it (`Page.captureScreenshot`) does not answer until it
  /// is seen, or held awake: `stay_awake`.
  ///
  /// What it turns on (a domain, a binding, a script for new documents) lasts as long as the view the page is in: other
  /// documents leave it, and a crash the page comes back from in that view. A page made anew has none of it, and says
  /// `PageEvent::Ready` again before it goes anywhere. What is asked then is done once the document is there, and its
  /// first scripts may be before it: `PageOptions::start_scripts` run before them in every view.
  pub fn cdp(&self, method: &str, params: Value) -> Pending<Value> {
    let method = method.to_owned();
    self.ask(move |page, answer| page.answer_app(&method, &params, answer))
  }

  /// The value of the last expression, a promise's once it is kept. What the script throws is an error.
  pub fn eval(&self, script: &str) -> Pending<Value> {
    let script = script.to_owned();
    self.ask(move |page, answer| page.eval(&script, answer))
  }

  /// What the site the page is at keeps, read apart from the page's scripts.
  pub fn storage(&self, area: Area) -> Pending<Items> {
    self.ask(move |page, answer| page.storage(area, answer))
  }

  /// An item with no value is removed.
  pub fn change_storage(&self, area: Area, changes: impl IntoIterator<Item = (String, Option<String>)>) -> Pending<()> {
    let changes = changes.into_iter().collect();
    self.ask(move |page, answer| page.change_storage(area, changes, answer))
  }

  /// Watches what comes of what is done from here on: `page.watch()`, then the act, then `settled`.
  pub fn watch(&self) -> Watch {
    let (promise, before) = pending();
    self.tell(Box::new(move |page| promise.keep(page.map(|page| page.watch()))));
    Watch {
      page: self.clone(),
      before,
    }
  }

  /// Neither hides nor sleeps until this is dropped, though nobody sees it. It holds the page open too.
  pub fn stay_awake(&self) -> StaysAwake {
    self.0.held.fetch_add(1, Ordering::Relaxed);
    self.with(Hosted::look);
    StaysAwake(self.clone())
  }

  /// Whether its scripts stand still until the app answers: a dialog of theirs, a window they open, a sign-in.
  pub fn stands_still(&self) -> Pending<bool> {
    let (promise, answer) = pending();
    self.tell(Box::new(move |page| {
      promise.keep(page.map(|page| kept::stands_still(page.id).is_some()));
    }));
    answer
  }

  /// A while, told by the browser's thread: a clock for work that has no runtime.
  pub fn after(&self, delay: Duration) -> Pending<()> {
    let (promise, over) = pending();
    self
      .0
      .thread
      .run(move || turns::after(delay, move || promise.keep(Ok(()))));
    over
  }

  pub fn journal(&self) -> &Journal {
    &self.0.journal
  }

  /// What was written in its fields for passwords and codes, for what tells an agent of the page to leave it out.
  #[doc(hidden)]
  pub fn secrets(&self) -> &Secrets {
    &self.0.secrets
  }

  /// Has its documents say what these fields hold now. For a picture: of the whole page, or of what is in view.
  #[doc(hidden)]
  pub fn held(&self, whole: Option<bool>) -> Pending<Held> {
    self.ask(move |page, answer| page.held(whole, answer))
  }

  /// What an agent is about to write is its own. `None` once it is written.
  #[doc(hidden)]
  pub fn agent_writes(&self, text: Option<String>) -> Pending<()> {
    self.ask(move |page, answer| page.agent_writes(text, answer))
  }

  /// A domain sends events once it is enabled (`Network.enable`), and again after `PageEvent::Ready`.
  pub fn on_cdp(&self, event: &str, told: impl Fn(Value) + Send + 'static) {
    let (id, event) = (self.0.id, event.to_owned());
    self.0.thread.run(move || {
      if let Some(plan) = Host::plan(id) {
        plan.hears(event, told);
      }
    });
  }
}

/// Holds a page awake, of `stay_awake`. Of several, the last to be dropped lets it go.
#[must_use]
pub struct StaysAwake(Page);

impl Drop for StaysAwake {
  fn drop(&mut self) {
    let page = &self.0.0;
    page.held.fetch_sub(1, Ordering::Relaxed);
    let id = page.id;
    page.thread.run(move || {
      if let Some(page) = Host::page(id) {
        page.look();
      }
    });
  }
}

/// What goes on in a page since an act.
pub struct Watch {
  page: Page,
  before: Pending<HashSet<Sent>>,
}

impl Watch {
  /// Once the page settled, or the limit came.
  pub fn settled(self, settle: Settle) -> Pending<Settled> {
    let (promise, answer) = pending();
    let page = self.page;
    self.before.then(move |before| match before {
      Ok(before) => page.tell(Box::new(move |page| match page {
        Ok(page) => settled(page.id, before, settle, promise),
        Err(error) => promise.keep(Err(error)),
      })),
      Err(error) => promise.keep(Err(error)),
    });
    answer
  }
}

/// Gives the work back where it need not wait. What cannot be done is told so.
fn wait(state: &Mutex<State>, work: Asked) -> Option<Asked> {
  let mut state = state.lock().unwrap();
  let why = match &mut *state {
    State::Open => return Some(work),
    State::Opening(asked) | State::Coming(asked) => {
      asked.push(work);
      return None;
    }
    State::Down(why) => why.clone(),
    State::Gone => Error::Gone,
  };
  drop(state);
  work(Err(why));
  None
}
