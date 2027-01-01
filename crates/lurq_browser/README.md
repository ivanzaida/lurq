# lurq_browser

Web pages in an app built on [lurq](https://github.com/ivanzaida/lurq): in its layout, in a window of their own, or with no
window at all, driven by a person and an agent at once.

- **No browser is shipped.** Pages are drawn by the engine the system has: Edge's on Windows (WebView2), Safari's on
  macOS (WebKit).
- **No frame is copied.** lurq draws from the texture the system drew the page into.
- **The app decides.** Profiles, permissions, downloads and what an agent may do are options, with safe defaults.

For Windows, and for macOS 14.4 and later: made and tried on Windows 11 and macOS 27, and not tried on Windows 10 yet.
Elsewhere the crate is empty, so an app for more systems takes it for these two alone:

```toml
[target.'cfg(any(windows, target_os = "macos"))'.dependencies]
lurq_browser = "0.94.0"
```

It has lurq's version, and goes with the lurq of that version. WebView2 is a part of Windows 11, and of nearly every
Windows 10; where it is missing a page says so (`Life::Failed`). The [guide](https://ivanzaida.github.io/lurq/browser/)
has the same and more, what differs on macOS among it, and [design/browser.md](https://github.com/ivanzaida/lurq/blob/master/design/browser.md) what is
still missing.

## A page

```rust,no_run
use lurq::{components::Column, node::Element};
use lurq_browser::{Browser, EngineOptions, PageOptions, Profile, WebView};

fn page(data: std::path::PathBuf) -> Result<Element, lurq_browser::Error> {
  let browser = Browser::start(EngineOptions { folder: data, ..Default::default() })?;
  let options = PageOptions {
    // Sign-ins kept between runs; `Profile::temporary` keeps none.
    profile: Profile::kept("work"),
    ..Default::default()
  };
  let page = browser.open("https://example.com", options);
  Ok(Column::new().child(WebView::new(&page)).into())
}
```

`page.address()`, `title()`, `loading()` and the others are signals: a component that reads one renders when it changes.

What comes later is a `Pending`: a future, which may also be waited for (`wait`) or given what to do (`then`).

## What a page opens

`WebView` draws it with lurq's own components, in the app's theme and language (`lurq::core::Locale`): the menu of the
right button, the list of a `<select>`, the pickers of dates, times and colors, `alert` and its kin, a site's sign-in, a bad
certificate, a question for the camera, a download, or a form that would be sent again. Nothing has to be asked for. A page
that no view shows is refused at once, for nobody could answer it.

All of it is over the page and not over the window, so the rest of the app goes on. It takes the keyboard only from the
page: while a person writes elsewhere, a dialog waits for a press or for Tab, and nothing typed goes to the site. The
first press beside a list or a picker closes it and reaches what it is on.

An app takes what it wants to answer itself, and gives the rest back, changed or as it came:

```rust,no_run
use std::sync::Arc;

use lurq_browser::{Browser, PageOptions, Permission, Request, WebPage};

fn options(browser: Browser, show: Arc<dyn Fn(WebPage) + Send + Sync>) -> PageOptions {
  PageOptions {
    on_request: Arc::new(move |request| match request {
      Request::Permission { what: Permission::Microphone, reply, .. } => {
        reply.allow();
        None
      }
      // A window is a page the app shows where it wants. The two know of each other, so a sign-in in a window works. It
      // is of the same profile, and is let go of when `page.close_wanted()` says so.
      Request::Window { reply, .. } => {
        let page = browser.blank(PageOptions::default());
        reply.give((&page).into());
        show(page);
        None
      }
      // The browser's own commands, by names that are the same in every language.
      Request::Menu { of, mut items, reply } => {
        items.retain(|item| item.name != "inspectElement");
        Some(Request::Menu { of, items, reply })
      }
      other => Some(other),
    }),
    ..Default::default()
  }
}
```

A request may be answered at once, or later from any thread. One that is let go of is refused.

`page.close_wanted()` is of the document whose script called `close()`: an app that sends the page elsewhere in place of
closing it finds the signal `false` again, and hears of the next `close()`. What an agent closed stays closed.

`Request::Navigate` is asked before the page goes elsewhere, at each redirect too. Its `by_person` tells a link and a form
that a person pressed from a page that goes by itself: by a timer, by a refresh. A redirect has what the page had as it
set out, and an agent's press counts as a person's. The app's own `go` is asked about as well, and says `true` on Windows.

## Permissions

`Rules` remember what was decided for a site: for once, for this run, or always. What they do not know is asked over the
page, once, with a box to remember the answer:

```rust,no_run
use lurq_browser::{Opens, PageOptions, Rules};

fn options(kept: &str) -> Result<PageOptions, lurq_browser::Error> {
  let rules = Rules::from_json(kept)?;
  rules.on_change(|rules| println!("to keep: {}", rules.to_json()));
  Ok(PageOptions { on_request: rules.requests(|_| Opens::Here), ..Default::default() })
}
```

An app that asks in a way of its own takes the `Request::Question` that comes of it.

## Cookies and storage

They are the profile's, and need no page open:

```rust,no_run
use lurq_browser::{Browser, Cookie, Data, Error, Profile, Site};

async fn sign_in(browser: &Browser, token: &str) -> Result<(), Error> {
  let data = browser.data(&Profile::kept("work"));
  let site = Site::of("https://example.com")?;
  data.set_cookie(Cookie::new("sid", token, "example.com")).await?;
  data.change_storage(&site, [("theme".into(), Some("dark".into()))]).await?;
  // Sign-ins taken to another profile. A snapshot is a secret, as a password is.
  let saved = data.save(&[site]).await?;
  browser.data(&Profile::temporary("agent")).restore(saved).await?;
  data.clear(&[Data::Cache], None).await
}
```

A temporary profile stays until the browser ends, with a process of its own, so that a page opened in it later finds its
sign-ins. An app that is done with one says so:

```rust,no_run
use lurq_browser::{Browser, Error, PageOptions, Profile, WebPage};

/// A page whose sign-ins are its own, and go with it.
fn apart(browser: &Browser, address: &str) -> Result<WebPage, Error> {
  let profile = Profile::temporary("agent");
  let page = browser.open(address, PageOptions { profile: profile.clone(), ..Default::default() });
  // It ends with the last page in it. The next one of the name has nothing of it.
  browser.forget(&profile)?;
  Ok(page)
}
```

`forget` refuses a kept profile and touches nothing of it: `data.clear` does that. A page of a forgotten profile gets no
window of its own by `Request::Window`, for a page opened now is of the new one: where sites sign in by a window, forget
the profile once they are done.

## What happened in a page

```rust,no_run
use lurq_browser::{JournalOptions, PageOptions, WebPage, What};

fn options() -> PageOptions {
  PageOptions { journal: JournalOptions::all(), ..Default::default() }
}

fn errors_since(page: &WebPage, mark: u64) -> Vec<String> {
  let entries = page.journal().since(mark).entries;
  entries.into_iter().filter_map(|entry| match entry.what {
    What::Error { text, .. } => Some(text),
    _ => None,
  }).collect()
}
```

The console, errors no script caught, and requests are kept from the page's first word, those of other sites' frames
and of workers too. `mark()` before an act and `since(mark)` after it give what came of it.

## A page that crashed, hangs, or is not seen

The app holds one `WebPage` through it all, and `page.life()` says how it is:

```rust,no_run
use std::time::Duration;

use lurq_browser::{EngineOptions, Life, PageOptions, Revive, Unseen, WebPage};

fn options() -> PageOptions {
  PageOptions {
    // Loaded again by itself, but no more than so often: then it waits for `reload`.
    revive: Revive { times: 2, within: Duration::from_secs(60) },
    // Asleep it takes no processor, and hears of no message. Seen or asked something, it wakes.
    unseen: Unseen::Asleep { after: Duration::from_secs(15 * 60) },
    ..Default::default()
  }
}

fn engine(folder: std::path::PathBuf) -> EngineOptions {
  // No more than eight that nobody sees are awake at once.
  EngineOptions { folder, awake: Some(8), ..Default::default() }
}

fn try_again(page: &WebPage) {
  match page.life().get_untracked() {
    // A script that never ends.
    Life::Stuck => page.stop(),
    Life::Crashed(_) | Life::Failed(_) => page.reload(),
    _ => {}
  }
}
```

Where the whole browser falls, it is started again and each page is loaded where it was. What was asked of a page that
crashed is answered with `Error::Crashed`, and what is asked after waits until the page is back. Where the browser does
nothing for ten seconds as it brings a page back, the page is made anew, without its history, as often as `revive` says;
then it is `Life::Crashed`. A server has five minutes to answer. `reload`, `go` and `stop` need not wait for any of it.

A page that came back from a crash sends no form: what a form led to is asked for by its address alone. `page.reload()` of
the app's own, and the menu's, ask the person first whether to send it again, as Edge and Chrome do, and unless they say so
the page stays as it is. An app that answers itself takes `Request::Resend`; where it does not and no view shows the page,
nothing is loaded.

After a crash a page comes back in its own view, and what `page.cdp` turned on there is on still: a domain, a binding, a
script for new documents. A page made anew has none of it. `page.made()` is a signal that counts how often the page was
made, and has grown before the new document begins, so an app knows then to ask for it again:

```rust,no_run
use lurq_browser::{Error, WebPage};
use serde_json::json;

/// Has a script of the app's in each document. `made` is what `page.made()` was as this was last done.
async fn stays(page: &WebPage, made: &mut u64) -> Result<(), Error> {
  let now = page.made().get_untracked();
  if now != *made {
    let script = json!({ "source": "globalThis.isHere = true", "runImmediately": true });
    page.cdp("Page.addScriptToEvaluateOnNewDocument", script).await?;
    *made = now;
  }
  Ok(())
}
```

What the page's own first scripts are to find belongs in `PageOptions::start_scripts`: they run before them in every view.

Unless told, a page that nobody sees is hidden, as a tab in the back is, and does not sleep. One that no view ever
showed goes on as if it were seen, for an agent to work in. On Windows `page.memory()` is what its processes take.

A hidden page draws nothing, so what waits for a frame of it does not answer: `Page.captureScreenshot` by `page.cdp`, for
one. `page.stay_awake()` holds it awake, and open, until what it gives is dropped:

```rust,no_run
use lurq_browser::{Error, WebPage};
use serde_json::{Value, json};

async fn picture(page: &WebPage) -> Result<Value, Error> {
  let _awake = page.stay_awake();
  page.cdp("Page.captureScreenshot", json!({ "format": "png" })).await
}
```

## What reads the screen

What reads the screen, as Narrator and VoiceOver do, finds a page in the window that shows it, with its headings, links,
fields and text, as it finds one in Edge or Safari: it reads the page, presses and writes in it, and is told where the
focus goes. There is nothing to turn on, and the browser makes this tree only once a tool asks. A page that no window
shows is not found.

## An agent

A `Desk` has the pages an agent works in, and the tools it has there. The app puts its pages on it, and may let the agent
open more:

```rust,no_run
# fn desk(browser: &lurq_browser::Browser, page: &lurq_browser::WebPage) -> lurq_browser::agent::Desk {
use std::sync::Arc;

use lurq_browser::{PageOptions, agent::{AgentOptions, Desk}};

let opens = browser.clone();
let desk = Desk::new(AgentOptions {
  // Asked before each use of a tool.
  on_use: Arc::new(|wanted| {
    if wanted.address.starts_with("http://localhost") {
      wanted.reply.allow();
    }
  }),
  // A page with no window. The app may as well show it.
  opens: Some(Arc::new(move |wanted| {
    wanted.reply.give(opens.open(&wanted.address, PageOptions::default()));
  })),
  ..Default::default()
});
desk.put(page);
# desk
# }
```

An agent loop of the app's own gives `desk.tools()` to its model (a name, what it does, the JSON Schema of what it takes),
and runs what the model calls with `desk.call(name, args).await`: JSON, a picture, or what went wrong in words. It needs
no runtime of any kind. With the feature `mcp` the same tools are served by the app's own MCP server, beside lurq's:

```rust,no_run
# #[cfg(feature = "mcp")]
fn serve(tree: &mut lurq::app::Tree, desk: &lurq_browser::agent::Desk) {
  use lurq::mcp::{McpConfig, Scope};
  use lurq_browser::agent;

  let mut config = McpConfig::new().scopes([Scope::Observe, Scope::custom(agent::SCOPE)]);
  for tool in desk.mcp_tools() {
    config = config.tool(tool);
  }
  tree.enable_mcp(config);
}
```

An app that drives a desk by itself calls `desk.run(name, args)`: the same, and what went wrong is a `Failure` with a kind
(`Why`), and with whether anything was done in the page by then. Its `Display` is the words of `call`. One that draws a
cursor of its own is told of each press before it is done, and the press waits for it:

```rust,no_run
use std::sync::Arc;

use lurq_browser::agent::{AgentOptions, Answer, Desk, Press, Why};
use serde_json::json;

fn options(moves: impl Fn((f32, f32), Box<dyn FnOnce() + Send>) + Send + Sync + 'static) -> AgentOptions {
  AgentOptions {
    before_press: Some(Arc::new(move |press: Press| {
      let Press { page, at, reply } = press;
      // Called once the cursor is there.
      moves(page.in_window(at), Box::new(move || reply.allow()));
    })),
    ..Default::default()
  }
}

async fn click(desk: &Desk, node: u64) -> Result<Answer, String> {
  match desk.run("page_click", json!({ "node": node })).await {
    // Nothing was done: it may be tried again once `page.is_persons(..)` is false.
    Err(failure) if failure.why == Why::ByPerson => Err("later".into()),
    // It broke off in the middle, and is not simply to be done again.
    Err(failure) if failure.is_begun => Err(format!("look at the page first: {failure}")),
    said => said.map_err(|failure| failure.to_string()),
  }
}
```

- **An act is answered once the page settled**: nothing loads, what the act asked of the network came, and the page
  stands still (`AgentOptions::settle`). The answer says where the page is now, which pages it opened, what it waits for,
  and that it is still busy where the limit came first. An app may do the same: `page.watch()`, then the act, then
  `settled(Settle::default())`.
- **A person comes first.** While they press and type in a page, the agent's acts there wait (`rest`, `patience`), and it
  is told that they were there. The page's view says that an agent works in it, with a button to take it over;
  `page.take_over()`, `page.give_back()` and the signal `page.at_work()` are the same for a button of the app's.
  `WebView::shows_agent(false)` leaves it all to the app, and `AgentOptions::before_press` tells it where a cursor of its
  own is to go.
- **A page taken over is never the agent's again by itself.** An agent that wants to go on there waits as long as `patience`
  says, and the person is asked over the page: "Allow" gives it back, and "Block" keeps it, with no more questions until it
  is given back or taken over anew. For an app that shows this elsewhere, `page.agent_wants()` is a signal that it waits,
  and `page.refuse_agent()` the second answer.
- **A person may have the page to themselves.** Reading goes on while they are in it, unless `AgentOptions::reads_wait` is
  set: then every read waits as the acts do, the answer of an act and `list` say of the page only that it waits for the
  person, and what it logged in their time is left out of `log` for good (`withheld` counts it). An agent that has scripts
  may still have one of its own look at the page meanwhile and ask it later.
- **An app asks the same.** `page.is_persons(Duration::from_secs(2))` is whether a person took the page over or was in it
  so shortly ago, and the signal `page.touched()` grows with each thing they do there: a press, a key, the wheel, a finger,
  a drag, text of an input method, in what lurq draws over the page for it too. Nothing an agent does counts.
  `page.last_touch()` says which of them it was (`Touch`), and is set first: where `touched` is watched, an app tells there
  a press, after which the focus is the page's, from the wheel, which leads it nowhere.
- **What is the person's to do, the agent asks of them**: to sign in, to decide. Its words are shown over the page with
  "Done". The dialogs of a page's scripts it answers itself; what a site wants to be allowed it does not.
- **It works in pages nobody sees**: they are kept awake while it does.
- **It is told no password, no code and no card's number that it did not write itself**: what a person types into such a
  field is `•••` in all that it reads, wherever the page shows it, and there is no picture while it can be seen.
  `AgentOptions::hides_secrets` turns it off; what it does not cover is in the
  [guide](https://ivanzaida.github.io/lurq/browser/#what-it-lacks).
- **It sends no form twice by loading a page again.** The page a form led to is asked for by its address alone, and the
  site may show another one there than it showed after the form, or none.

An agent has no scripts, cookies, storage or DevTools protocol (which Windows alone has) unless it is given them (`Tool::Script`, `Tool::Cookies`,
`Tool::Storage`, `Tool::Cdp`, of the scope `agent::FULL`): each reads the profile's sign-ins. `AgentOptions::by(&rules, ask)`
has the same `Rules` decide for it, and `page.ask(question)` puts to the person what they do not know.

## Try it

```sh
cargo run -p lurq_browser --features mcp --example browser -- https://example.com
```
