use std::{
  collections::BTreeMap,
  future::{pending, poll_fn},
  pin::pin,
  sync::{Arc, Mutex, Weak},
  task::Poll,
  time::{Duration, Instant},
};

use serde_json::{Value, json};

use super::{
  AgentOptions, Answer, Failure, Opening, Press, Tool, ToolSpec, Use, Why, acts, reads,
  secrecy::{Secrecy, Writes},
  signs,
};
use crate::{Opened, Pending, Reply, Settled, WebPage, tell};

const TICK: Duration = Duration::from_millis(100);
/// How often an app's cursor goes after a node that moves.
const FOLLOWS: usize = 5;
/// What a page waits for that is theirs.
const THE_PERSON: &str = "the person";
/// They were asked whether the agent may go on.
const KEPT: &str = "the person keeps this page to themselves for now. Go on in another";

/// The pages an agent works in, by numbers it is told. Its clones are the same desk.
#[derive(Clone)]
pub struct Desk(Arc<Inner>);

struct Inner {
  options: AgentOptions,
  pages: Mutex<Pages>,
}

#[derive(Default)]
struct Pages {
  last: u64,
  /// The one the agent was in last.
  at: u64,
  all: BTreeMap<u64, Held>,
}

enum Held {
  /// The app's page, which ends as it would without the desk.
  Apps(Weak<Opened>),
  /// One the agent opened, held until it closes it.
  Agents(WebPage),
}

impl Held {
  fn page(&self) -> Option<WebPage> {
    match self {
      Self::Apps(page) => page.upgrade().map(WebPage),
      Self::Agents(page) => Some(page.clone()),
    }
  }
}

impl Inner {
  fn answers(&self) -> bool {
    self.options.tools.contains(&Tool::Answer)
  }

  fn leave(&self, page: &WebPage) {
    if self.answers() {
      page.0.over.leaves_a_desk(page.0.sink.is_in_a_view());
    }
    page.give_back();
  }
}

impl Drop for Inner {
  fn drop(&mut self) {
    let pages = std::mem::take(&mut self.pages.get_mut().unwrap().all);
    for page in pages.values().filter_map(Held::page) {
      self.leave(&page);
    }
  }
}

impl Desk {
  pub fn new(options: AgentOptions) -> Self {
    Self(Arc::new(Inner {
      options,
      pages: Mutex::default(),
    }))
  }

  /// Lets the agent work in a page of the app's, which goes on being the app's: the desk does not keep it open. Says
  /// its number.
  pub fn put(&self, page: &WebPage) -> u64 {
    match self.number_of(page) {
      Some(number) => number,
      None => self.add(page, Held::Apps(Arc::downgrade(&page.0))),
    }
  }

  /// The agent works in it no more.
  pub fn take(&self, page: &WebPage) {
    if let Some(number) = self.number_of(page) {
      self.0.pages.lock().unwrap().all.remove(&number);
      self.0.leave(page);
    }
  }

  /// With their numbers.
  pub fn pages(&self) -> Vec<(u64, WebPage)> {
    let mut pages = self.0.pages.lock().unwrap();
    pages.all.retain(|_, held| held.page().is_some());
    let shown = pages.all.iter();
    shown
      .filter_map(|(number, held)| Some((*number, held.page()?)))
      .collect()
  }

  pub fn number_of(&self, page: &WebPage) -> Option<u64> {
    let is = |(number, of): (u64, WebPage)| (of == *page).then_some(number);
    self.pages().into_iter().find_map(is)
  }

  fn add(&self, page: &WebPage, held: Held) -> u64 {
    if self.0.answers() {
      page.0.over.is_at_a_desk();
    }
    let mut pages = self.0.pages.lock().unwrap();
    pages.last += 1;
    let number = pages.last;
    pages.all.insert(number, held);
    number
  }

  fn last(&self) -> u64 {
    self.0.pages.lock().unwrap().last
  }

  /// What the agent is told of.
  pub fn tools(&self) -> Vec<ToolSpec> {
    let options = &self.0.options;
    let opens = |tool: &&Tool| options.opens.is_some() || !matches!(tool, Tool::Open | Tool::Close);
    let has = |tool: &&Tool| tool.is_had() && opens(tool);
    let tools = options.tools.iter().filter(has);
    tools.map(|tool| tool.spec(&options.prefix)).collect()
  }

  /// Runs a tool by the name it has in [`tools`](Self::tools). What went wrong is said in words for the agent.
  pub async fn call(&self, name: &str, args: Value) -> Result<Answer, String> {
    self.run(name, args).await.map_err(|failure| failure.to_string())
  }

  /// The same for an app that does otherwise for one failure than for another: its kind, whether anything was done by
  /// then, and the words of [`call`](Self::call).
  pub async fn run(&self, name: &str, args: Value) -> Result<Answer, Failure> {
    let named = self.tools().into_iter().find(|spec| spec.name == name);
    let (tool, before) = (named.map(|spec| spec.tool), self.secrecy());
    let said = self.runs(name, args.clone()).await;
    let secrecy = before.and(self.secrecy());
    secrecy.agent_did(tool, &args, &said);
    secrecy.hide(tool, said)
  }

  fn secrecy(&self) -> Secrecy {
    let pages = self.pages().into_iter().map(|(_, page)| page);
    Secrecy::new(self.0.options.hides_secrets, pages)
  }

  /// Its answer is not cleaned of secrets yet.
  async fn runs(&self, name: &str, args: Value) -> Result<Answer, Failure> {
    let tool = self.tools().into_iter().find(|spec| spec.name == name);
    let tool = tool.ok_or_else(|| format!("there is no tool {name}"))?.tool;
    match tool {
      Tool::Pages => Ok(Answer::Json(self.list())),
      Tool::Open => self.open(&args).await,
      _ => {
        let (number, page) = self.page_of(&args)?;
        self.0.pages.lock().unwrap().at = number;
        let address = match (tool, args["address"].as_str()) {
          (Tool::Go, Some(address)) if !["back", "forward", "reload"].contains(&address) => address.to_owned(),
          _ => page.address().get_untracked(),
        };
        self.allowed(tool, address, Some(page.clone())).await?;
        match tool {
          Tool::Close => self.close(number),
          tool if tool.is_act() => self.act(tool, number, page, args).await,
          tool => self.read(tool, &page, args).await,
        }
      }
    }
  }

  fn list(&self) -> Value {
    json!({ "pages": self.pages().into_iter().map(|page| self.line(page)).collect::<Vec<_>>() })
  }

  /// Whether nothing of the page is to be told now, for it is a person's.
  fn is_withheld(&self, page: &WebPage) -> bool {
    self.0.options.reads_wait && page.is_persons(self.0.options.rest)
  }

  fn line(&self, (number, page): (u64, WebPage)) -> Value {
    if self.is_withheld(&page) {
      return json!({ "page": number, "waits_for": THE_PERSON });
    }
    json!({ "page": number, "address": page.address().get_untracked(), "title": page.title().get_untracked() })
  }

  fn page_of(&self, args: &Value) -> Result<(u64, WebPage), Failure> {
    let mut pages = self.pages();
    let wanted = args["page"].as_u64();
    if let Some(wanted) = wanted {
      let found = pages.iter().position(|(number, _)| *number == wanted);
      return match found {
        Some(at) => Ok(pages.swap_remove(at)),
        None => Err(format!("there is no page {wanted}: {}", self.list()).into()),
      };
    }
    match pages.len() {
      0 => Err("no page is open".into()),
      1 => Ok(pages.remove(0)),
      _ => Err(format!("say which `page`: {}", self.list()).into()),
    }
  }

  async fn allowed(&self, tool: Tool, address: String, page: Option<WebPage>) -> Result<(), Failure> {
    let (reply, answer) = Reply::later();
    (self.0.options.on_use)(Use {
      tool,
      address,
      page,
      reply,
    });
    match answer.await {
      Ok(Some(())) => Ok(()),
      _ => Err(Failure::not_allowed()),
    }
  }

  async fn open(&self, args: &Value) -> Result<Answer, Failure> {
    let address = args["address"].as_str().ok_or("`address` is needed")?.to_owned();
    let mut pages = self.pages();
    let at = self.0.pages.lock().unwrap().at;
    let at = pages.iter().position(|(number, _)| *number == at);
    let from = at.map(|at| pages.swap_remove(at).1);
    self.allowed(Tool::Open, address.clone(), from).await?;
    let opens = self.0.options.opens.as_ref().ok_or("no page may be opened")?;
    let (reply, page) = Reply::later();
    let desk = self.clone();
    opens(Opening { address, desk, reply });
    let Ok(Some(page)) = page.await else {
      return Err(Failure::new(Why::NotAllowed, "the app opened no page"));
    };
    let number = self.put(&page);
    let held = Held::Agents(page.clone());
    self.0.pages.lock().unwrap().all.insert(number, held);
    page.agent_is_in(true);
    let settled = page.watch().settled(self.0.options.settle).await;
    self.leaves(&page).await;
    let said = self.came_of(number, &page, settled, None);
    said.map(Answer::Json).map_err(Failure::begun)
  }

  fn close(&self, number: u64) -> Result<Answer, Failure> {
    let mut pages = self.0.pages.lock().unwrap();
    match pages.all.remove(&number) {
      Some(Held::Agents(page)) => {
        drop(pages);
        self.0.leave(&page);
        page.0.said.is_done.store(true, std::sync::atomic::Ordering::SeqCst);
        tell(page.close_wanted(), true);
        Ok(Answer::Json(json!({ "closed": number })))
      }
      Some(held) => {
        pages.all.insert(number, held);
        Err("the page is the app's, and not yours to close".into())
      }
      None => Err(format!("there is no page {number}").into()),
    }
  }

  /// Where reads wait, what is read as a person comes is not told, and is read again once they left.
  async fn read(&self, tool: Tool, page: &WebPage, mut args: Value) -> Result<Answer, Failure> {
    // What is asked of a person is shown to them, whoever's the page is.
    if !self.0.options.reads_wait || tool == Tool::Ask {
      return self.reads(tool, page, &args).await;
    }
    let changes = matches!(tool, Tool::Cookies | Tool::Storage);
    let (mut waited, mut is_changed) = (Duration::ZERO, false);
    loop {
      let rested = self.wait_for_the_person(page, waited, true).await;
      waited = rested.map_err(|failure| failure.begun_if(is_changed))?;
      let reads = self.reads(tool, page, &args);
      let read = match changes {
        true => Some(reads.await),
        false => first(reads, self.person_comes(page)).await,
      };
      match read {
        Some(Err(failure)) => return Err(failure.begun_if(is_changed)),
        Some(read) if !self.is_withheld(page) => return read,
        // What it changed is not to be changed again: the person may have since.
        _ if changes => {
          is_changed |= signs::changes(&args);
          ["set", "remove"].iter().for_each(|name| args[*name] = Value::Null);
        }
        _ => {}
      }
    }
  }

  async fn reads(&self, tool: Tool, page: &WebPage, args: &Value) -> Result<Answer, Failure> {
    let options = &self.0.options;
    page.agent_is_in(false);
    if matches!(tool, Tool::Read | Tool::Look | Tool::Wait) && page.stands_still().await == Ok(true) {
      return Ok(Answer::Json(json!({ "waits_for": waits_for(page) })));
    }
    let own = Secrecy::new(self.0.options.hides_secrets, [page.clone()]);
    let secrecy = own.and(self.secrecy());
    let said = match tool {
      Tool::Look => return reads::look(page, args, &secrecy).await,
      Tool::Read => reads::read(page, args, options.longest, &secrecy).await,
      Tool::Log => reads::log(page, args, options.reads_wait.then_some(options.rest), &secrecy).await,
      Tool::Frames => reads::frames(page),
      Tool::Wait => reads::wait(page, args, options.settle, &secrecy).await,
      Tool::Ask => self.ask(page, args).await,
      Tool::Cookies => signs::cookies(page, args)
        .await
        .map_err(|failure| failure.begun_if(signs::changes(args))),
      Tool::Storage => signs::storage(page, args)
        .await
        .map_err(|failure| failure.begun_if(signs::changes(args))),
      _ => Err("not a tool of a page".into()),
    };
    said.map(Answer::Json)
  }

  async fn ask(&self, page: &WebPage, args: &Value) -> Result<Value, Failure> {
    if page.0.hands.is_refused() {
      return Err(Failure::new(Why::ByPerson, KEPT));
    }
    let mut said = acts::ask_person(page, args).await?;
    if said["done"] == true {
      self.leaves(page).await;
    }
    if self.is_withheld(page)
      && let Some(said) = said.as_object_mut()
    {
      said.retain(|name, _| !["address", "title"].contains(&name.as_str()));
    }
    Ok(said)
  }

  /// What it does is done once no person is in the page, and answered once the page settled.
  async fn act(&self, tool: Tool, number: u64, page: WebPage, mut args: Value) -> Result<Answer, Failure> {
    let options = &self.0.options;
    let (mut waited, mut was_persons) = (Duration::ZERO, false);
    let (mark, last, watched) = loop {
      // A dialog holds the page, whoever is in it.
      if tool != Tool::Answer {
        waited = self.wait_for_the_person(&page, waited, true).await?;
      }
      was_persons |= page.0.hands.was_persons();
      page.agent_is_in(true);
      let from = (page.journal().mark(), self.last(), page.watch());
      if tool != Tool::Click {
        break from;
      }
      let Some((x, y)) = self.aims(&page, &args).await? else {
        break from;
      };
      // They may have come while the app's cursor was on its way.
      if !page.is_persons(options.rest) {
        (args["x"], args["y"]) = (json!(x), json!(y));
        break from;
      }
    };
    // Where a dialog comes of a press, the press is over only once it is answered.
    let held = stands_still(&page, options.settle.limit);
    let writes = Writes::begin(&page, tool, &args).await;
    let done = first(acts::does(tool, &page, &args), held).await.transpose()?;
    let settled = watched.settled(options.settle).await;
    // Before a person is waited for: what they write is not the agent's.
    drop(writes);
    self.leaves(&page).await;
    let mut said = self.came_of(number, &page, settled, done).map_err(Failure::begun)?;
    let opened: Vec<_> = self.pages().into_iter().filter(|(number, _)| *number > last).collect();
    if !opened.is_empty() {
      said["opened"] = opened.into_iter().map(|page| self.line(page)).collect();
    }
    if was_persons {
      said["person_was_here"] = json!(true);
    }
    if options.tools.contains(&Tool::Log) && page.journal().options().is_on() {
      said["log_since"] = json!(mark);
    }
    page.agent_is_in(true);
    Ok(Answer::Json(said))
  }

  /// The point a click is to press, once the app said that it may: its own cursor goes there first. `None` where the
  /// app does not ask for it, or the page holds still.
  async fn aims(&self, page: &WebPage, args: &Value) -> Result<Option<(f64, f64)>, Failure> {
    let options = &self.0.options;
    let Some(asks) = &options.before_press else {
      return Ok(None);
    };
    let pixel = |(x, y): (f64, f64)| [x, y].map(|side| (side * page.scale()).round() as i32);
    let mut told = None;
    for _ in 0..FOLLOWS {
      let held = stands_still(page, options.settle.limit);
      let Some(at) = first(acts::point(page, args), held).await.transpose()? else {
        return Ok(None);
      };
      if told == Some(pixel(at)) {
        return Ok(Some(at));
      }
      let [x, y] = pixel(at);
      let (reply, answer) = Reply::later();
      asks(Press {
        page: page.clone(),
        at: (x, y),
        reply,
      });
      if answer.await != Ok(Some(())) {
        return Err(Failure::not_allowed());
      }
      told = Some([x, y]);
    }
    Err("the node does not stand still: click where it is, by `x` and `y`".into())
  }

  /// Says how long that was. `waited` is how long it was already. With `asks` one who took the page over is asked
  /// whether the agent may go on.
  async fn wait_for_the_person(&self, page: &WebPage, waited: Duration, asks: bool) -> Result<Duration, Failure> {
    let options = &self.0.options;
    let from = Instant::now();
    let (hands, mut wanting) = (&page.0.hands, None);
    while page.is_persons(options.rest) {
      if !asks || !hands.is_taken_over() {
        wanting = None;
      } else if hands.is_refused() {
        return Err(Failure::new(Why::ByPerson, KEPT));
      } else if wanting.is_none() {
        wanting = Some(hands.want());
      }
      if waited + from.elapsed() >= options.patience {
        let says = "a person is working in this page. Go on in another, or try again later";
        return Err(Failure::new(Why::ByPerson, says));
      }
      page.after(TICK).await?;
    }
    Ok(waited + from.elapsed())
  }

  /// Before an act that is done is answered, where nothing is told of a page while it is theirs.
  async fn leaves(&self, page: &WebPage) {
    if self.0.options.reads_wait {
      let _ = self.wait_for_the_person(page, Duration::ZERO, false).await;
    }
  }

  async fn person_comes(&self, page: &WebPage) {
    while !page.is_persons(self.0.options.rest) {
      if page.after(TICK).await.is_err() {
        return pending().await;
      }
    }
  }

  /// Where the page is after an act, and what it waits for.
  fn came_of(
    &self,
    number: u64,
    page: &WebPage,
    settled: Result<Settled, crate::Error>,
    done: Option<Value>,
  ) -> Result<Value, Failure> {
    let mut said = self.line((number, page.clone()));
    let settled = settled?;
    if !said["waits_for"].is_null() {
      return Ok(said);
    }
    match settled {
      Settled::Busy => said["still_busy"] = json!(true),
      Settled::Waits => said["waits_for"] = waits_for(page),
      // What a site wants to be allowed holds nothing of the page.
      Settled::Quiet => {
        if let Some(asked) = page.0.over.dialog() {
          said["waits_for"] = asked;
        }
      }
    }
    if let Some(value) = done.filter(|done| !done.is_null()) {
      said["value"] = value;
    }
    Ok(said)
  }
}

fn waits_for(page: &WebPage) -> Value {
  page.0.over.dialog().unwrap_or_else(|| json!(THE_PERSON))
}

/// Once a page waits to be answered, or does not answer in time itself.
async fn stands_still(page: &WebPage, limit: Duration) {
  let from = Instant::now();
  while from.elapsed() < limit && page.after(TICK).await.is_ok() {
    if page.stands_still().await == Ok(true) {
      return;
    }
  }
}

/// What the work came to, or nothing where `end` came first.
pub(super) async fn first<T>(work: impl Future<Output = T>, end: impl Future) -> Option<T> {
  let (mut work, mut end) = (pin!(work), pin!(end));
  poll_fn(|context| match work.as_mut().poll(context) {
    Poll::Ready(done) => Poll::Ready(Some(done)),
    Poll::Pending => end.as_mut().poll(context).map(|_| None),
  })
  .await
}

impl WebPage {
  pub(super) fn after(&self, delay: Duration) -> Pending<()> {
    self.0.page.after(delay)
  }

  pub(super) fn stands_still(&self) -> Pending<bool> {
    self.0.page.stands_still()
  }
}
