//! A page falls and comes back, hangs, hides and sleeps.

use std::{
  cell::Cell,
  rc::Rc,
  time::{Duration, Instant},
};

use serde_json::json;
use webview2_com::{
  ContentLoadingEventHandler, GetProcessExtendedInfosCompletedHandler, Microsoft::Web::WebView2::Win32::*,
  NavigationCompletedEventHandler, NavigationStartingEventHandler, TrySuspendCompletedHandler,
};
use windows::{
  Win32::UI::Input::KeyboardAndMouse::SetFocus,
  core::{HSTRING, Interface, Result, w},
};

use super::{
  HOST, Host,
  asked::{self, Asked, owes},
  data::refused,
  fall::{self, Fall},
  hosted::{Hosted, text},
  plan::Way,
  processes::{memory, shows},
  profile::close_later,
  turns,
};
use crate::{Crash, Life, PageEvent, Part, Request, Unseen, What, kept, pending::Promise};

/// A script that keeps the page from leaving it for longer is ended.
const PATIENCE: Duration = Duration::from_millis(500);
/// A page that may not sleep yet is looked at again no sooner.
const SOON: Duration = Duration::from_secs(1);

pub(crate) struct Alive {
  /// Until the page is there again.
  pub(crate) fallen: Cell<Option<Crash>>,
  stuck: Cell<bool>,
  loading: Cell<bool>,
  /// The load that ended with what loads for every page.
  cut: Cell<Option<u64>>,
  /// The last load that sent a form, and whether the document the page is at came of one: loaded again as it was, it
  /// sends the form again.
  sends: Cell<Option<u64>>,
  is_of_a_form: Cell<bool>,
  /// The load that brought the document the page is at.
  came_by: Cell<u64>,
  hidden: Cell<bool>,
  asleep: Cell<bool>,
  /// When something was last asked of it.
  used: Cell<Instant>,
  /// Whether it will be looked at for having slept long enough.
  watched: Cell<bool>,
}

impl Default for Alive {
  fn default() -> Self {
    Self {
      fallen: Cell::default(),
      stuck: Cell::default(),
      loading: Cell::default(),
      cut: Cell::default(),
      sends: Cell::default(),
      is_of_a_form: Cell::default(),
      came_by: Cell::default(),
      hidden: Cell::default(),
      asleep: Cell::default(),
      used: Cell::new(Instant::now()),
      watched: Cell::default(),
    }
  }
}

/// The browser's history does not tell: it says `reload` of a form that was sent again.
fn sends_a_form(going: &ICoreWebView2NavigationStartingEventArgs) -> Result<bool> {
  let mut sends = Default::default();
  unsafe { going.RequestHeaders()?.Contains(w!("Content-Type"), &mut sends)? };
  Ok(sends.as_bool())
}

impl Hosted {
  pub(super) fn hear_life(self: &Rc<Self>) -> Result<()> {
    let page = Rc::downgrade(self);
    fall::hear(&self.view, move |fall| {
      if let Some(page) = page.upgrade() {
        match fall {
          Fall::Ended(crash) => page.fall(crash),
          Fall::Stuck => page.hang(),
          Fall::Cut => page.cut(),
        }
      }
    })?;
    let mut token = 0;
    unsafe {
      let page = Rc::downgrade(self);
      self.view.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, going| {
          if let (Some(page), Some(going)) = (page.upgrade(), going) {
            let mut load = 0;
            going.NavigationId(&mut load)?;
            page.coming.begins(load);
            page.alive.loading.set(true);
            *page.plan.going.borrow_mut() = text(|out| going.Uri(out));
            if sends_a_form(&going)? {
              page.alive.sends.set(Some(load));
            }
          }
          Ok(())
        })),
        &mut token,
      )?;
      let page = Rc::downgrade(self);
      self.view.add_ContentLoading(
        &ContentLoadingEventHandler::create(Box::new(move |_, came| {
          if let (Some(page), Some(came)) = (page.upgrade(), came) {
            let mut load = 0;
            came.NavigationId(&mut load)?;
            page.alive.is_of_a_form.set(page.alive.sends.get() == Some(load));
            page.alive.came_by.set(load);
            page.arrive();
          }
          Ok(())
        })),
        &mut token,
      )?;
      let page = Rc::downgrade(self);
      self.view.add_NavigationCompleted(
        &NavigationCompletedEventHandler::create(Box::new(move |_, ended| {
          if let (Some(page), Some(ended)) = (page.upgrade(), ended) {
            let mut load = 0;
            ended.NavigationId(&mut load)?;
            page.loaded(load);
          }
          Ok(())
        })),
        &mut token,
      )
    }
  }

  fn arrive(self: &Rc<Self>) {
    if self.is_closing() {
      return;
    }
    // `Source` is empty where the address is of data.
    if let Some(address) = self.plan.going.take() {
      *self.plan.at.borrow_mut() = Some(address);
    }
    self.plan.of.secrets.is_left(self.plan.of.journal.mark());
    self.plan.say(PageEvent::Document);
    let was_stuck = self.alive.stuck.replace(false);
    if self.alive.fallen.take().is_some() {
      self.coming.came();
      self.plan.is_open(self);
    } else if was_stuck {
      self.plan.say(PageEvent::Life(Life::Awake));
    }
  }

  fn loaded(self: &Rc<Self>, load: u64) {
    let fallen = self.alive.fallen.get();
    if self.is_closing() || fallen.is_some() && self.coming.is_another(load) {
      return;
    }
    self.alive.loading.set(false);
    let going = self.plan.going.take();
    let is_cut = self.alive.cut.take() == Some(load);
    match fallen {
      Some(_) if is_cut && self.plan.comes_back() && self.plan.is_revived() => self.come_again(going),
      // It went nowhere: the app did not let it, or it was a file.
      Some(crash) if self.plan.comes_back() => self.plan.lie(Life::Crashed(crash)),
      _ => self.plan.say(PageEvent::Loading(false)),
    }
  }

  fn come_again(&self, going: Option<String>) {
    let (plan, watched) = (Rc::clone(&self.plan), self.plan.watched.get());
    turns::next(move || {
      // It may have been told to go elsewhere meanwhile, or to stop.
      if plan.watched.get() == watched && plan.comes_back() {
        let elsewhere = going.filter(|going| plan.at.borrow().as_ref() != Some(going));
        plan.revive(elsewhere.map_or(Way::Again, Way::To));
      }
    });
  }

  /// Of a load that was cut WebView2 says that it is over, but not where the address is of data: until it is stopped,
  /// that one never ends.
  fn cut(self: &Rc<Self>) {
    let under_way = |page: &Self| page.coming.begun().filter(|_| page.plan.going.borrow().is_some());
    let Some(load) = under_way(self) else {
      return;
    };
    self.alive.cut.set(Some(load));
    let page = Rc::downgrade(self);
    turns::next(move || {
      if let Some(page) = page.upgrade()
        && under_way(&page) == Some(load)
      {
        let _ = unsafe { page.view.Stop() };
      }
    });
  }

  fn fall(self: &Rc<Self>, crash: Crash) {
    self.plan.crashed(crash);
    if crash.of == Part::Frame {
      return;
    }
    self.alive.fallen.set(Some(crash));
    self.plan.fell.set(Some(crash));
    self.coming.falls();
    let alive = &self.alive;
    for off in [&alive.stuck, &alive.loading, &alive.asleep] {
      off.set(false);
    }
    if let Some(address) = self.plan.going.take() {
      *self.plan.at.borrow_mut() = Some(address);
    }
    self.lets_go();
    kept::let_go(|of| of == self.id);
    let comes_back = !self.is_closing() && self.plan.is_revived();
    if comes_back {
      self.plan.wait();
    }
    asked::crashed(asked::of(&self.view));
    if crash.of == Part::Browser {
      let page = HOST.with_borrow_mut(|host| {
        let pages = &mut host.as_mut()?.pages;
        pages.remove(&self.id)
      });
      if let Some(page) = page {
        close_later(page.controller.clone(), page);
      }
    }
    if comes_back {
      self.come_again(None);
    } else if !self.is_closing() {
      self.plan.lie(Life::Crashed(crash));
    }
  }

  fn hang(self: &Rc<Self>) {
    // One that comes back is looked after already.
    if self.alive.fallen.get().is_some() || self.alive.stuck.replace(true) {
      return;
    }
    if self.plan.of.journal.options().is_on() {
      self.plan.of.journal.write(What::Stuck);
    }
    self.plan.say(PageEvent::Life(Life::Stuck));
    let page = Rc::downgrade(self);
    self.cdp("Runtime.evaluate", &json!({ "expression": "0" }), move |said| {
      if let Some(page) = page.upgrade()
        && said.is_ok()
        && page.alive.stuck.replace(false)
      {
        page.plan.say(PageEvent::Life(Life::Awake));
      }
    });
  }

  /// A page held by a script that never ends goes nowhere, whatever it is told. One that answers is not held.
  pub(super) fn free(&self) {
    let held = Rc::new(Cell::new(true));
    let answered = Rc::clone(&held);
    self.cdp("Runtime.evaluate", &json!({ "expression": "0" }), move |_| {
      answered.set(false);
    });
    end_script(self.id, held);
  }

  /// The address of what a form led to, where the page loaded again would send that form again.
  pub(super) fn form(&self) -> Option<String> {
    match self.plan.at.borrow().clone() {
      // The first load of a window is begun again, and is not there yet.
      None => self
        .plan
        .going
        .borrow()
        .clone()
        .filter(|_| self.alive.sends.get().is_some()),
      at => at.filter(|_| self.alive.is_of_a_form.get()),
    }
  }

  /// WebView2 would send it with no word to anyone. Whether the app is asked.
  fn asks_to_send(&self, address: String) -> bool {
    let (id, came_by) = (self.id, self.alive.came_by.get());
    let reply = kept::reply(id, move |allowed: Option<()>| {
      let is_there = |page: &Rc<Self>| page.alive.came_by.get() == came_by && page.alive.fallen.get().is_none();
      if let Some(page) = allowed.and_then(|()| Host::page(id)).filter(is_there) {
        page.free();
        let _ = unsafe { page.view.Reload() };
      }
    });
    let Ok(reply) = reply else { return false };
    kept::asker(&self.plan.of.options.on_request)(Request::Resend { address, reply });
    true
  }

  /// Whether it goes anywhere.
  pub(crate) fn act(&self, way: Way) -> bool {
    // Until its dialog is answered a page goes nowhere.
    kept::let_go(|of| of == self.id);
    if let (Way::Again, Some(address)) = (&way, self.form()) {
      return self.asks_to_send(address);
    }
    if self.alive.fallen.get().is_none() {
      self.free();
    }
    let mut can = Default::default();
    unsafe {
      match way {
        Way::To(address) => self.view.Navigate(&HSTRING::from(address)),
        Way::Unsent => match self.form() {
          // To a place in the document that is there nothing is loaded.
          Some(address) => {
            let whole = address.split('#').next().unwrap_or_default();
            self.view.Navigate(&HSTRING::from(whole))
          }
          None => self.view.Reload(),
        },
        Way::Again => self.view.Reload(),
        Way::Back => match self.view.CanGoBack(&mut can) {
          Ok(()) if can.as_bool() => self.view.GoBack(),
          _ => return false,
        },
        Way::Forward => match self.view.CanGoForward(&mut can) {
          Ok(()) if can.as_bool() => self.view.GoForward(),
          _ => return false,
        },
      }
    }
    .is_ok()
  }

  /// Comes back in its own view.
  pub(super) fn come(&self, way: Way) {
    self.coming.hear(&self.view, self.plan.of.options.journal.network);
    let way = match (way, self.form()) {
      (Way::Again | Way::Unsent, Some(address)) => Way::To(address),
      (way, _) => way,
    };
    if let Way::To(address) = &way {
      *self.plan.going.borrow_mut() = Some(address.clone());
    }
    self.coming.told.set(self.coming.told.get() + 1);
    if !self.act(way)
      && let Some(crash) = self.alive.fallen.get()
    {
      self.coming.is_left();
      self.plan.lie(Life::Crashed(crash));
    }
  }

  pub(crate) fn is_loading(&self) -> bool {
    self.alive.loading.get()
  }

  fn is_seen(&self) -> bool {
    self.plan.seen.get() == Some(true)
  }

  /// Someone came to see it, or the last went.
  pub(crate) fn look(self: &Rc<Self>) {
    self.settle();
    if self.is_seen() {
      self.wake();
    }
    self.hide(self.plan.is_to_hide());
    self.rest();
  }

  /// Something is asked of it.
  pub(crate) fn used(self: &Rc<Self>) {
    self.alive.used.set(Instant::now());
    self.wake();
    self.rest();
  }

  fn hide(&self, hide: bool) {
    if self.alive.hidden.replace(hide) == hide {
      return;
    }
    let _ = unsafe { self.controller.SetIsVisible(!hide) };
    // A page that has the focus draws on, hidden or not.
    self.has_focus(!hide && self.plan.focused.get());
  }

  /// The view that shows it got the focus, or lost it.
  pub(super) fn focuses(&self) {
    let has = self.plan.focused.get();
    self.has_focus(has && !self.alive.hidden.get());
    if !has {
      // A press in the page gives WebView2 the system's focus, whatever the page is told. Given to a window it would
      // make that one active; to none, it is only taken away.
      let _ = unsafe { SetFocus(None) };
    }
  }

  pub(super) fn has_focus(&self, has: bool) {
    self.cdp("Emulation.setFocusEmulationEnabled", &json!({ "enabled": has }), |_| {});
  }

  fn wake(self: &Rc<Self>) {
    if self.alive.asleep.replace(false) {
      if let Ok(view) = self.view.cast::<ICoreWebView2_3>() {
        let _ = unsafe { view.Resume() };
      }
      self.hide(self.plan.is_to_hide());
      self.plan.say(PageEvent::Life(Life::Awake));
    }
  }

  fn sleeps_after(&self) -> Option<Duration> {
    match self.plan.of.options.unseen {
      Unseen::Asleep { after } if !self.is_seen() && !self.plan.is_held_awake() => Some(after),
      _ => None,
    }
  }

  fn rest(self: &Rc<Self>) {
    let Some(after) = self.sleeps_after() else { return };
    Host::crowds();
    if !self.alive.watched.replace(true) {
      self.look_after(after);
    }
  }

  fn look_after(self: &Rc<Self>, delay: Duration) {
    let page = Rc::downgrade(self);
    turns::after(delay, move || {
      if let Some(page) = page.upgrade() {
        page.tire();
      }
    });
  }

  fn tire(self: &Rc<Self>) {
    let after = self.sleeps_after().filter(|_| !self.alive.asleep.get());
    let Some(after) = after else {
      self.alive.watched.set(false);
      return;
    };
    let left = after.saturating_sub(self.alive.used.get().elapsed());
    if !left.is_zero() {
      self.look_after(left);
    } else if self.is_busy() {
      self.look_after(after.max(SOON));
    } else {
      self.alive.watched.set(false);
      self.sleep();
    }
  }

  fn is_busy(&self) -> bool {
    let mut sounds = Default::default();
    if let Ok(view) = self.view.cast::<ICoreWebView2_8>() {
      let _ = unsafe { view.IsDocumentPlayingAudio(&mut sounds) };
    }
    sounds.as_bool() || self.alive.loading.get() || self.alive.fallen.get().is_some() || owes(&self.view)
  }

  fn sleep(self: &Rc<Self>) {
    self.hide(true);
    self.alive.asleep.set(true);
    let page = Rc::downgrade(self);
    let asked = Asked::new(&self.view, move |slept| {
      let Some(page) = page.upgrade().filter(|page| page.alive.asleep.get()) else {
        return;
      };
      if slept == Ok(true) {
        page.plan.say(PageEvent::Life(Life::Asleep));
      } else {
        page.alive.asleep.set(false);
        page.hide(page.plan.is_to_hide());
        page.alive.used.set(Instant::now());
        page.rest();
      }
    });
    let told = Rc::clone(&asked);
    let slept = TrySuspendCompletedHandler::create(Box::new(move |result, slept| {
      told.answer(result.map(|()| slept).map_err(refused));
      Ok(())
    }));
    let sleeps = self.view.cast::<ICoreWebView2_3>();
    if let Err(error) = sleeps.and_then(|view| unsafe { view.TrySuspend(&slept) }) {
      asked.answer(Err(refused(error)));
    }
  }

  /// What the processes that show the page take, those of its frames too.
  pub(crate) fn memory(&self, answer: Promise<u64>) {
    let asked = Asked::new(&self.view, move |said| answer.keep(said));
    let told = Rc::clone(&asked);
    let mut main = 0;
    let ask = || unsafe {
      self.view.cast::<ICoreWebView2_20>()?.FrameId(&mut main)?;
      let environment = HOST
        .with_borrow(|host| host.as_ref()?.environment.clone())
        .ok_or_else(windows::core::Error::empty)?;
      let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, list| {
        let sum = || match list {
          Some(list) => shows(&list, main)?.into_iter().map(memory).sum(),
          None => Ok(0),
        };
        told.answer(result.and_then(|()| sum()).map_err(refused));
        Ok(())
      }));
      environment
        .cast::<ICoreWebView2Environment13>()?
        .GetProcessExtendedInfos(&handler)
    };
    if let Err(error) = ask() {
      asked.answer(Err(refused(error)));
    }
  }
}

/// Ends what holds the page for too long.
fn end_script(id: u64, held: Rc<Cell<bool>>) {
  turns::after(PATIENCE, move || {
    let Some(page) = Host::page(id).filter(|_| held.get()) else {
      return;
    };
    match kept::stands_still(id) {
      None => page.cdp("Runtime.terminateExecution", &json!({}), |_| {}),
      // One dialog after another, each refused at once.
      Some(since) if since < PATIENCE / 2 => end_script(id, held),
      // One that asks whether to be left is not held by itself, and what was ended would be its next script.
      Some(_) => {}
    }
  });
}

impl Host {
  /// The browser ends a script that holds a page, and the page stays.
  pub(crate) fn is_leaving(_id: u64) -> bool {
    false
  }

  /// Has those of the pages nobody sees that were used longest ago sleep, where more are awake than may be.
  fn crowds() {
    let limited = HOST.with_borrow_mut(|host| {
      let host = host.as_mut()?;
      host.options.awake?;
      (!std::mem::replace(&mut host.crowded, true)).then_some(())
    });
    if limited.is_some() {
      turns::after(SOON, Self::thin);
    }
  }

  fn thin() {
    let mut idle = Vec::new();
    let most = HOST.with_borrow_mut(|host| {
      let host = host.as_mut()?;
      host.crowded = false;
      let may = |page: &&Rc<Hosted>| page.sleeps_after().is_some() && !page.alive.asleep.get();
      idle.extend(host.pages.values().filter(may).cloned());
      host.options.awake
    });
    let over = idle.len().saturating_sub(most.unwrap_or(usize::MAX));
    idle.sort_by_key(|page| page.alive.used.get());
    let (busy, tired): (Vec<_>, Vec<_>) = idle.into_iter().partition(|page| page.is_busy());
    tired.iter().take(over).for_each(|page| page.sleep());
    if tired.len() < over && !busy.is_empty() {
      Self::crowds();
    }
  }
}
