//! The pages an agent works in, and the tools it has there. They are the app's own to run ([`Desk::call`]); with the
//! feature `mcp` an MCP server has them too ([`Desk::mcp_tools`]).

mod acts;
mod desk;
mod failure;
#[cfg(feature = "mcp")]
mod mcp;
mod outline;
mod reads;
mod secrecy;
mod signs;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod sys;
#[cfg(windows)]
#[path = "win.rs"]
mod sys;
mod tools;

use std::{sync::Arc, time::Duration};

pub use desk::Desk;
pub use failure::{Failure, Why};
use serde_json::Value;
#[cfg(target_os = "macos")]
pub(crate) use sys::Known;
pub use tools::{Tool, ToolSpec};

use crate::{Question, Reply, Right, Rules, Settle, WebPage};

/// Reading, clicking and typing.
pub const SCOPE: &str = "browser";
/// What reads the person's sign-ins: cookies, storage, and scripts and the DevTools protocol, which reach both.
pub const FULL: &str = "browser_full";

/// What a tool answers with.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
  Json(Value),
  Picture { data: Vec<u8>, mime: &'static str },
}

/// A tool the agent is about to use, for the app to allow: once, for a while or never is the app's to remember.
pub struct Use {
  pub tool: Tool,
  /// Where the page is, or where it is sent.
  pub address: String,
  /// For a page to be opened, the one the agent was in last.
  pub page: Option<WebPage>,
  pub reply: Reply<()>,
}

/// An agent wants another page.
pub struct Opening {
  pub address: String,
  /// Whose agent it is: for the windows the new page opens to be put there too.
  pub desk: Desk,
  /// Given the page, made and shown as the app likes. The desk holds it until the agent closes it, which
  /// `WebPage::close_wanted` tells of, or until it is taken ([`Desk::take`]), as where a person closed its window.
  pub reply: Reply<WebPage>,
}

/// An agent is about to press in a page, for an app that draws a cursor of its own to bring it there first
/// (`WebView::shows_agent`).
pub struct Press {
  pub page: WebPage,
  /// Where, in physical pixels of the page: `WebPage::in_window` says where that is in the window. A node is in sight
  /// by then.
  pub at: (i32, i32),
  /// The press waits for it. Refused, or let go of, nothing is pressed. Where the node went elsewhere meanwhile, or a
  /// person came, another `Press` is given before anything is pressed.
  pub reply: Reply<()>,
}

pub type OnPress = Arc<dyn Fn(Press) + Send + Sync>;
pub type OnOpening = Arc<dyn Fn(Opening) + Send + Sync>;

#[derive(Clone)]
pub struct AgentOptions {
  /// A tool is named `<prefix>_<name>`.
  pub prefix: String,
  pub tools: Vec<Tool>,
  /// Asked before each use. The agent waits for the answer.
  pub on_use: Arc<dyn Fn(Use) + Send + Sync>,
  /// Without it an agent opens no page, and has no tool to.
  pub opens: Option<OnOpening>,
  /// Told of each press of `click` before it is done, which waits for the answer. Without it nothing is waited for.
  pub before_press: Option<OnPress>,
  /// When an act is over.
  pub settle: Settle,
  /// A person is in a page for so long after they last pressed or typed there.
  pub rest: Duration,
  /// An act waits no longer for a person who is in the page, and is then refused. So long one who took the page over
  /// is asked whether the agent may go on (`WebPage::agent_wants`).
  pub patience: Duration,
  /// Reading waits for a person too, by the same `rest` and `patience`: while a page is theirs an agent is told
  /// nothing of it, not its address either, and what it logged meanwhile is not told after. Unless told, only acts
  /// wait.
  pub reads_wait: bool,
  /// The characters of a page read at once; the rest is read by its parts.
  pub longest: usize,
  /// What a person or the page wrote in a field for a password, a code, or a card's number or CVC is left out of all
  /// that an agent is told, and no picture is given while it is in sight. The tools of [`FULL`] still reach it.
  pub hides_secrets: bool,
}

impl AgentOptions {
  /// The rules say what the agent may use at a site (`Right::Agent` of the tool's name), and `ask` what they do not:
  /// `WebPage::ask` has the person decide over the page.
  pub fn by(rules: &Rules, ask: impl Fn(Question, Option<WebPage>) + Send + Sync + 'static) -> Self {
    let rules = rules.clone();
    Self {
      on_use: Arc::new(move |wanted| {
        let right = Right::Agent(wanted.tool.name().to_owned());
        if let Some(question) = rules.settle(&wanted.address, right, wanted.reply) {
          ask(question, wanted.page);
        }
      }),
      ..Default::default()
    }
  }
}

/// Every tool but those of [`FULL`], with nothing asked and no page opened.
impl Default for AgentOptions {
  fn default() -> Self {
    Self {
      prefix: "page".into(),
      tools: Tool::ALL.into_iter().filter(|tool| tool.scope() == SCOPE).collect(),
      on_use: Arc::new(|wanted| wanted.reply.allow()),
      opens: None,
      before_press: None,
      settle: Settle::default(),
      rest: Duration::from_secs(2),
      patience: Duration::from_secs(30),
      reads_wait: false,
      longest: 30_000,
      hides_secrets: true,
    }
  }
}
