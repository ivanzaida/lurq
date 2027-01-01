# The browser: `lurq_browser` and `lurq_browser_engine`

Pages of the browser engine the system has, in an app built on lurq: in its layout, in a window, or with no window,
driven by a person and an agent at once. Windows (WebView2) and macOS 14.4 and later (WebKit); elsewhere the crates are
empty. For who takes it there is a guide, `docs/src/content/docs/browser.md`, and a page of the gallery,
`/engine/web-view`. The decisions are in [decisions.md](decisions.md), 2026-12-23 and 2026-12-25.

What is said below of WebView2 is of Windows; how the same is done on macOS is under [On macOS](#on-macos).

## What it is made of

```text
  the app            asks, answers, decides
    │
  lurq_browser       Browser · WebPage (signals) · WebView and what is drawn over it · agent tools
    │
  lurq_browser_engine
    │   Page          a page: goes, is driven, tells
    │   ProfileData   cookies, storage, clearing, a snapshot
    │   Journal       what happened in a page: console, errors, network
    │   Request       what a page wants of the app
    │   Rules         what was decided for a site, and for how long
    │   Pending       every answer that comes later
    │
  win/   mac/        WebView2, WebKit, and nothing of them outside
```

1. **A page lives by itself, and a window only shows it.** It may be shown in a layout, moved to another window with no
   reload, or have no window at all. It ends with its last clone.
2. **Data is the profile's, not a page's.** Cookies and storage are read and changed with no page open
   (`Browser::data(&profile)`). A site's storage is read in an empty document of that site that asks nothing of the
   network, so neither the site's scripts nor a page of it that is open can answer in its place.
3. **What happens is written down, not only told.** A `Journal` keeps the last entries by number. "What happened since"
   is one call, which no one has to have listened for; a listener may be added beside it. What was dropped for room is
   counted.
4. **What a page wants is a `Request`.** The app answers from any thread, at once or later. Unanswered it is refused. What
   the app leaves (`on_request` gives it back) `lurq_browser` draws over the page, where a view shows it: menus, lists,
   pickers, dialogs, questions. The engine draws nothing, and does for the rest what is safe (`Request::by_default`).
5. **`Rules` remember, and the app asks.** A right (the camera, a download, an agent's tool) of a site is allowed or not
   for once, for this run, or always. They answer what is decided; what is not, they give back as one question,
   however many times the page asks meanwhile. The app keeps the lasting ones where it keeps its settings. The engine
   says nothing to a person; the words over a page are of lurq's locale (`Locale::web`).
6. **An agent has no way of its own.** Its tools are calls an app can make, each of a right the app gives, in the pages
   the app put on its `Desk`. The tools are the desk's; MCP only serves them.

### Answers and threads

- The browser has one thread (on macOS the app's main one), and every COM object of WebView2 is used there. A call from any other thread is sent to it
  and gives a `Pending`: a future of no runtime's, which may be waited for (`wait`) or given what to do (`then`).
- Waiting on the browser's own thread, in a handler, would never end: it is an error at once (`Error::OwnThread`).
- An answer always comes: a page that ends answers what it owes with `Error::Gone`, and one that crashes with
  `Error::Crashed`. WebView2 says nothing of what a dead process was asked, so each call is kept in `win/asked.rs` until
  it is answered.

### A page's life

- **`Plan` outlives the page.** It is what the page is made of and made again of (`win/plan.rs`): its options, where it
  is, the hidden window, the visual its frames are captured from. `Hosted` is the page in one browser, and falls with it.
- What is asked while a page is being made (`Opening`), or brought back (`Coming`), waits in its state. Of one that lies
  (`Down`) it is refused at once. Where a page is to go, and that it is to stop, does not wait for one that comes back.
- A page that crashed is reloaded in its own view, with its history. Where the browser fell a new view is made, and the
  history is lost, as a temporary profile's data is.
- **A page that comes back is looked after until it is there** (`win/coming.rs`), for nothing is told of a load that is
  lost. Ten seconds in which it waits for the browser alone end it, and it is tried again in a new view: a `Reload` in
  the same one goes on with the process that does not answer. A server that was asked is waited for and not asked twice.
- **What the protocol turned on goes with the view**, so a page says each view it is made in (`PageEvent::Ready`, counted
  by `WebPage::made`), before it goes anywhere there. What the app asks as it is told is done with the document, and once
  in three tries the document's first scripts were before it: they are for `start_scripts` (#532).
- A page whose process ends before it went anywhere is made anew: loaded again in its view, it was at `about:blank`.
- **A load ends with the process that loads for every page**, which WebView2 tells of (`Fall::Cut`): a page that was
  coming back is loaded again at once, in its own view, and counts as one more fall for `Revive`. Any other stays where
  it was. WebView2 never says that a load of a `data:` address ended so, until it is stopped.
- The end of a load is known by its navigation's number: that of one which was stopped or left may come after the next
  was asked for.
- WebView2 says that a page hangs only where a person's input waits for it. So whatever takes a page away first has it
  answer, and ends its script where it does not in half a second (`Hosted::free`).
- Who shows a page says whether it is seen, with its size (`FrameSink::size`). A window minimized, hidden or on another
  desktop is told by Windows (`win/shown.rs`).

### What is safe by default

A temporary profile. No permission, no download. No scripts, cookies or storage for an agent. No journal, for it holds
what a page says. No DevTools port. A cookie's value and a snapshot are never in a `Debug`.
An agent is told no password, no code and no card's number that it did not write itself (`AgentOptions::hides_secrets`).

### What a page opens

- **Lists and pickers are taken by a script in a world of its own** (`js/fields.js`), which the page's scripts do not see.
  It lets the page have the event first, for a page may draw a list itself, and then keeps the browser from opening its
  own. `showPicker()` alone is replaced in the page's world (`js/pickers.js`).
- The script is heard through a binding made for each frame. One for all to come would need `Runtime.enable`, which keeps
  what a page writes to its console and which a page can tell.
- Where a field is, the DevTools protocol says and not the script: a frame of another site is a session of its own, and
  where it stands is asked of the one around it.
- The browser shows a `<datalist>` wherever a field has one, so a field has none while it is typed in.
- A press on the field closes what it opened. It is taken over the field, for the page would open it again.
- What is drawn (`crates/lurq_browser/src/over/`) is beside the page in the tree, on top of it in a `Stack`: in a row a
  press on it went to the page too. What closes unanswered is refused there
  and then, not when its component is let go of, or the page's scripts would stand still meanwhile.
- Nobody can answer for a page in no view, so there all is refused at once. Only the dialogs of its scripts wait, where
  an agent has the page on its desk and may answer them.

### An agent at its desk

- **An act is watched, done, and answered once the page settled** (`settling.rs`): no request that began since is under
  way, nothing loads, and the document stands still for a while. The document is asked in the world of `js/fields.js`, so
  the page sees nothing of it. A page that changes all the time (a clock) counts as settled after a second and a half.
- What holds the page ends the wait: a dialog, a script that never ends. No act waits for what cannot come, and none is
  owed an answer for ever.
- **A person's hand is known by the view**, which their presses, keys and fingers go through; the agent's go through the
  DevTools protocol. So the agent needs to be told nothing, and neither do they. `WebPage::touched` and `is_persons` tell
  the app the same. A pointer that only passes over the page is no hand in it; one that holds a button is.
  `WebPage::last_touch` says what they did (`Touch`) and is set before `touched` grows: an app that gives the focus back
  after an agent's work has to know a press from the wheel, which leads the focus nowhere (#564).
- **What went wrong is a kind besides the words** (`agent/failure.rs`). Only what does something knows whether it did: it
  marks its failure as begun there, and not the call around it.
- **A press may wait for the app** (`AgentOptions::before_press`), for a cursor of its own. The node is looked for again
  after, and the person too: where either moved the app is asked anew, so nothing is pressed that the cursor is not on.
- **Reads wait only where the app says so** (`AgentOptions::reads_wait`). A read is then of a time when the page was
  nobody's from its beginning to its end: one that a person comes into is thrown away and done again. `times.rs` keeps
  when the page was theirs, for the log: an entry is theirs that was written or began then, by the system's clock as the
  browser read it (`Journal::began`), for it is heard a moment later and a request is written once it ended. On macOS the
  page's scripts tell it by `Date`, which has no parts of a millisecond: an entry is theirs if they had the page at any
  moment from 2 ms before to 2 ms after (#554). `performance.now()` of WebKit stands still while the Mac sleeps, and
  `timeOrigin` is reckoned anew at each reading and makes up for it. What `js/own.js` tells once it ended is reckoned
  by `performance.now()` alone: a request during which the Mac slept seems to have begun later by that sleep.
- `AtWork` is who works in the page. The agent never takes it from a person: it turns only what is nobody's
  (`Hands::turn`). Of one they took over it asks them (`Hands::want`), and a no holds until they give the page back or take
  it over anew: the calls after it are refused with no question.
- **What lurq draws over a page is beside it in the tree**, so its presses and keys do not go through the view: each part
  counts them itself (`Place::is_of_the_page`), a menu by what is chosen in it. What the page's own "take over" says does
  not count.
- **The desk keeps open only the pages the agent opened**, until it closes them or the app takes them. The app's own are
  held weakly.
- A page read is its accessibility tree, in the order of the page (`agent/outline.rs`), and that of its frames.

### What an agent is not told

- **A field is secret once it was one**: of the type `password`, with an `autocomplete` of a password, a one-time code or a
  card's number or CVC, or drawn as dots by the page. `js/secrets.js` sees it in each document from its start, in our own
  world, and tells what is written there as it is written. `Secrets` (`secrets.rs`) keeps it with the page and as long as
  the page: the next document, or the site a sign-in leads to, may show it still. It is in no `Debug`, no error and no log
  of ours.
- **What no event told of, the page wrote**, and so did the browser that fills a field in: the fields are looked at again
  before each answer, and as a document is left. That is a secret too.
- **Whose a value is goes by what came.** The script is told what the agent is about to write, and only that, come as
  text into an empty field, over all of it or after the agent's own, is the agent's. All else is a person's, what an
  undo or a paste by the agent's keys brings back too. A page that writes the agent's "493027" as "493-027" leaves it
  the agent's.
- **All that a desk answers is cleaned** (`agent/secrecy.rs`), but for the tools of `FULL`: the tree before it is drawn as
  text and cut, the text that `wait` looks in, each entry of the journal, and every address, title, dialog and error. It
  is found in capitals, encoded for an address (three times over) or for JSON, and with each letter in an element of its
  own. A card's number is found in one, and in its groups with spaces or dashes, however it was typed. The journal itself
  is the app's, and keeps what it heard.
- **A value of fewer than four characters is hidden in its own field alone**, and looked for nowhere: a page is full of
  them. The boxes of a code, a digit in each, are one value.
- **What a value was on its way**, letter by letter, is hidden from the fourth letter on where it stands alone, in its own
  document and in the journal of that time, and not after: dots in the word "hunting" would tell of "hunter2".
- **A picture is refused while a secret can be seen in it**: a field that holds one, dots or not, for Edge has an eye there
  that leaves no trace in the document; or a text that says it. It is asked before the picture and after it. What only
  covers a field is not known, nor that a frame is out of view, so there it is refused in vain.
- **What the agent wrote it reads as it wrote it**, wherever it stands: dots in its own list of guesses would say which is
  right.

### What reads the screen

- **The browser tells its page itself**, and better than lurq could tell it again: the text, the caret, tables, the focus.
  `win/spoken.rs` only puts that where the page is seen.
- Two windows answer UI Automation: one of a pixel in the app's window (`InWindow`, made by the view on the window's
  thread), and the page's `Seat`, which the browser hangs from. Each names the other: the place says that the seat is
  within it (`ProviderOptions_OverrideProvider`), the seat that its parent is the place. The browser's windows in the
  seat UI Automation finds by itself.
- The two must agree in both directions. Where only one said so, all the desktop was found in the app's window.
- They are never made parent and child: Windows joins the input of two threads whose windows are, so a browser that hangs
  would hang the app, and the app's window would take the page with it as it closes.
- The seat goes where the page goes, at each move of the window (`win/shown.rs`), for the browser counts from it.
- lurq's own elements over the page (its dialogs, its lists) are told by lurq's accessibility, not by this.

### On macOS

WebKit gives an app no DevTools protocol, and no picture of a page: it draws into windows alone. So the same is had by
other means (`mac/`).

- **WebKit works on the main thread, which is the browser's.** `Pending::wait` there is `Error::OwnThread`. The tests over
  pages have a runner of their own for it (`tests/mac/harness.rs`), which runs them on another thread.
- **A page is drawn in a window of its own, its `Stage`, and captured from there** by ScreenCaptureKit, which gives each
  frame as an `IOSurface`. `SCShareableContent.currentProcess` needs no right to record the screen. One point of the
  window is on a screen, in a corner, over all else, for WebKit stops a page whose window is covered or past the
  screens. It takes no press, is never the key window, and says that it stands where the page is shown, so that what
  WebKit places by it (an input method's candidates, a list of the system's) is there.
- **The page is drawn once more on that one point, almost clear** (`mac/twice.rs`, a `CAReplicatorLayer`). The system
  draws a screen anew for what changes on it, and gives a capture its frames then. Without the second drawing a change
  elsewhere in the page was seen once something else on the screen moved: of 60 frames a second 30 came beside another
  program's animation and 3 on a still desktop. With it all 60 came in each run (2026-12-25), at no cost while a page
  stands still.
- **Keys and presses are `NSEvent`s given to the view**, so the page's events are trusted, and neither the cursor nor the
  app's focus moves. WebKit gives a key the page did not take to the app again: the stage lets it go no further.
- **What the protocol tells, two scripts tell**: one in a world of our own (`js/own.js`: the focus, where things are, what
  loads, who asks) and one in the page's (`js/page.js`: `fetch`, the console, what a page asks of the browser). They are
  in every frame, and `mac/ears.rs` hears them. The page sees the second no better than it must: each function it wraps
  says that it is WebKit's.
- **What changes a page's storage is done once the process that keeps it answered** (`mac/data.rs`): told and not waited
  for, a change was read back as it was before it, once in fifteen times on a busy machine.
- **A page that hangs cannot be stopped.** A script that never ends is asked whether it answers, and where it does not in
  half a second the page is made anew, in a new view. A page that opens dialogs without end is left the same way.
- **An agent reads a page by a script** (`agent/tree.js` in `lurq_browser`), told as Chromium tells its accessibility
  tree, so the rest of the agent is one for both systems. It reads frames of other sites too.
- **What reads the screen finds WebKit's own view** among the children of the app's (`mac/spoken.rs`).
- **Only public API is used.** What private API would give (sound of `AudioContext` off, what a page takes of the memory,
  a process ended by its number, a page's `beforeunload`) is under the known gaps.

### The platform's border

Public types name nothing of WebView2 or WebKit. `Frame` is the exception: how a texture is shared is the system's.
`win/` and `mac/` are the only modules that name them, with the same functions, one for each system behind `cfg`. In
`lurq_browser` it is the same with `sink/` and with `agent/win.rs` and `agent/mac.rs`.

### To be ready for production

| Stage | What | State |
| --- | --- | --- |
| 1 | Pages, frames without a copy, input, profiles, options, requests to navigate, for a permission, a download | built |
| 2 | `Pending`, `ProfileData` (cookies, storage, clearing, snapshot), `Journal`, `Rules`, the agent's tools of them | built |
| 3 | All a page asks: a window that knows its opener, `alert` and its kin, files, a sign-in of HTTP, a bad certificate, another app | built |
| 4 | The page's place on the screen, an input method; touch, a pen, dragged files; the menu | built |
| 5 | Its life: a page's process that crashed, the browser's that did, pages nobody sees asleep, limits | built |
| 5½ | All a page opens drawn by lurq: lists, suggestions, pickers, dialogs, sign-ins, rights, a crash | built |
| 6 | An agent on many pages, a person who takes over, waiting for the page to settle | built |
| 7 | Accessibility: a page is found by what reads the screen, in the window that shows it | built |
| 8 | Release: a workflow on Windows, a page of the docs, a page of the gallery; the crates published | built |
| 9 | macOS: all of the above by the system's WebKit | built |

### Its releases

The crates have lurq's version and go out with each release of lurq, after it (`publish-crates.yml`), first with 0.87.0.
The commit that raises the version raises it in both manifests, in what `lurq_browser` needs (`lurq`,
`lurq_browser_engine`), in `docs/src/content/docs/browser.md` and in `crates/lurq_browser/README.md`.

`lurq-browser.yml` runs with that pull request, and by hand on a branch. Its job `pages` runs a real browser on a machine
with no graphics card and does not fail the run; nor does the last step of the job `macos` (macOS 26, a virtual machine):
read their logs, for the mark is green whatever fails. `pages` passed whole for the first time on 2026-12-25, and what
failed in it up to 0.88.0 is found and mended (the decision of that day on a page that comes back); `macos` did on
2026-12-26. When both have in a few runs more, take `continue-on-error` out.

## Layout

- `crates/lurq_browser_engine`: the browser with no lurq in it. What an app sees: `page.rs`, `data.rs`, `journal.rs`,
  `request.rs`, `rules.rs`, `pending.rs`, `site.rs`, `input.rs`. What both systems do alike: `settling.rs` (when an act is
  over), `kept.rs` (what the app is asked, by its number), `patience.rs`, `secrets.rs` (passwords and codes, for no agent
  to be told), and the scripts of `js/`. What does it on Windows: `win/mod.rs` (its thread),
  `win/hosted.rs` (a page there), `win/hand.rs` (the pointer, fingers, a pen, what is dragged), `win/seat.rs` (where the
  page is on the screen), `win/plan.rs` (what a page is made again of), `win/alive.rs` (it falls, hides, sleeps),
  `win/form.rs` (whether a form led to it),
  `win/coming.rs` (it comes back, or is seen not to; for how long it is waited for is in `patience.rs`), `win/asked.rs`
  (what is owed an answer), `win/capture.rs` (its frames),
  `win/wants.rs` (dialogs, files, sign-ins, the menu), `win/fields.rs` (lists and pickers),
  `win/spoken.rs` (a page for what reads the screen), `win/requests.rs` (the other requests), `win/profile.rs`,
  `win/data.rs`, `win/journal.rs`. On macOS, where the name is not the same: `mac/stage.rs` (the window it is drawn in),
  `mac/view.rs` (WebKit's view, as a class of ours), `mac/world.rs` (scripts and their answers), `mac/ears.rs` and
  `mac/heard.rs` (what the scripts tell), `mac/loads.rs` and `mac/traffic.rs` (what loads), `mac/keys.rs` and
  `mac/pressed.rs` (keys and presses as events of the system's), `mac/asks.rs` and `mac/wants.rs` (what a page wants),
  `mac/trust.rs` (sign-ins, certificates), `mac/makes.rs` (a page made for another), `mac/agent.rs` (what only an agent
  asks).
- `crates/lurq_browser`: `Browser`, `WebPage`, the `WebView` component, `over/` (what is drawn over it), `hands.rs` (who works
  in a page), `times.rs` (when it was a person's), `agent/` (`desk.rs` its pages and calls, `tools.rs` what it is told of
  them, `acts.rs`, `reads.rs`, `signs.rs`, `secrecy.rs` (what it is not told), `failure.rs`, `tree.js` and `mac.rs`,
  `win.rs` for what each system does of it, and `mcp.rs` with the feature `mcp`), `sink/` (where a
  page is shown, and its frames for lurq). `examples/browser.rs` is a small browser.

## Commands

They are outside the default members: only what names them builds them.

```powershell
cargo test -p lurq_browser_engine
cargo test -p lurq_browser_engine --test page -- --test-threads=1 --nocapture   # prints latency and frame rate
cargo test -p lurq_browser --features mcp
cargo clippy -p lurq_browser -p lurq_browser_engine --features lurq_browser/mcp --all-targets
cargo run -p lurq_browser --features mcp --example browser -- https://example.com --mcp --away
```

On macOS the same tests are one program of each crate, for WebKit needs the main thread. It takes the parts of the names
to run, and `--list`:

```sh
cargo test -p lurq_browser_engine --test mac
cargo test -p lurq_browser --features mcp --test mac -- over:: agent::a_desk
```

The tests need WebView2 or WebKit and a graphics card, and no window of theirs is seen: those that need one have it past
every monitor. The one of the system's own list is ignored, for it shows it. `--away` puts the example's
window past every monitor and gives it no focus, so that the person's own mouse and keys do not reach it: use
it in every run that is not theirs. The gallery has it too. On macOS a point of such a window stays on the screen, or its
page would not be drawn.

The tests that count frames (`page::`) are run with no other program of the kind beside them: macOS tells programs with no
bundle's identifier, as tests are, one from another no better than it must (see the known gaps).

## Rules

- **No browser is shipped or downloaded.** No CEF. The engine is what the machine has.
- **A frame is never copied**, not through the CPU and not on the card. lurq draws from the texture Windows captured the
  page into (`WebPage::frames_way` says `Card`), and holds it by its `Lease` until it is drawn. Only tests read pixels
  back.
- **COM objects of WebView2, and all of WebKit, stay on the browser's thread.** From elsewhere, go through `Page::with`. Handlers run on
  that thread and must not block it.
- **A controller is never closed in a call of its own handlers**: the program goes down with an access violation. It is
  closed on the next turn of the loop (`close_later`).
- **A profile in use has a page open**, an empty one once the app's own are closed (`anchor`): with its last page WebView2
  forgets a temporary profile, and the session's cookies of a kept one. The browser ends after every page being made is
  made and closed, or its process would live on with the data. Each test fails where the browser keeps its folder after it.
- **A forgotten profile is another than the next of its name** (`Browser::forget`, `Lives`). Of a name opened again at
  once WebView2 gave the old sign-ins each time, and 50 ms later none (#536). So the next one has a name of its own there,
  with a number. The old one ends with its last page: it is cleared, and its empty page closed. The number is taken again
  twenty seconds later, for WebView2 leaves a folder of 1.4 MB for each name it was given. A kept profile is not
  forgotten: with its empty page it would lose the session's sign-ins. On macOS WebKit's store is let go of, and there is
  no more to it.
- **A deferral is always completed** (`Later`): the page's scripts stand still until a window or a dialog is answered. What
  waits for it is let go of with the answer, with a page that was not made, and with the browser. **A page closed with its
  menu unanswered ends the whole process**, and so does one closed while the refusal is still under way: a turn of the
  loop was not enough on a busy machine, one time of ten. What a page still asks is refused, the page is asked something
  that the browser answers in order, and it is closed after (`once_told`).
- **What is unanswered is refused, never only let go of** (`kept::let_go`). WebView2 left to itself saves the file among
  the person's downloads, or opens a dialog of its own.
- **Nothing of WebView2's is let go of as the thread ends** (`turns::end`): a page held by a timer then took the whole
  process with it.
- **A browser is not started in a folder before the last one there is over** (`wait_for_the_last`): it would be the same
  one, with the temporary profiles in it. Two programs of one folder share them still.
- **Places are in physical pixels of the page**, as the frame is: `Input`, `MenuFor::at`, `Page::caret`. WebView2, WebKit
  and the DevTools protocol speak in pixels of the scale of 1, so each is converted where it is met. A test of a place is made at
  150%, where the two differ.
- **A drag is told one event at a time.** The browser looks for what is under each apart, so a drop sent at once may come
  before what it drops has entered, and nothing is dropped.
- **A form is sent again only by the app's own `reload` and the menu's, and once the app was asked** (`Request::Resend`).
  WebView2 asks nobody, so it is told nothing until then (`asks_to_send`); WebKit asks itself (`FormResubmitted`). For an
  agent (`Way::Unsent`) and after a crash the address is asked for. That a document came of a form is known on Windows by
  the `Content-Type` of the request that brought it (`win/form.rs`), and not by the browser's history: of a form
  that was sent again that says `reload`. Gone back to, WebView2 shows what it kept of it, or a page of its own that asks
  whether to send the form. Where the address names a place in the document that is there (`#there`), either browser may
  only go to the place, so without the form it is asked for without its `#` part. A page that crashed has no document,
  and keeps its place.
- **A form sent in a frame is never sent again on macOS, and nobody is asked** (#566). WebKit brings the frames of a page
  back from its history too, each with its form: after a crash, as one goes back to the page, and as one goes back or
  forward in the frame alone. That load is canceled (`FormResubmitted` of a frame, in `mac/asks.rs`) and a script in the
  frame goes to the address (`location.replace`), for WebKit has no call that loads a frame. A `reload` loads the frames
  from their `src`. On Windows nothing is done for it, and nothing has to be: WebView2 sent none of them again in the
  test that counts the forms (`a_form_sent_in_a_frame_is_not_sent_again`).
- **Whether a form outlived a redirect, WebView2 tells only as the page is loaded again.** At a redirect
  `NavigationStarting` has the load's number and the headers it set out with, the form's `Content-Type` among them, after
  a 301, 302 or 303 too, where the document is asked for by GET. The headers of a reload are right. So a page whose form
  was led on is told to reload, and where that would send the form the reload is canceled as it starts and the app is
  asked (`sends_again`). `WebResourceResponseReceived` has the right method, but one added at the redirect came too late
  for the answer.
- **`WebView` takes a key only with the focus in it** (`KeyboardEvent::focus_within`): lurq tells every element of every
  key. What is shown over the page is beside it in the tree and not in it, or its keys and presses would
  go on to the page.
- **What is not `Send` stays on the browser's thread** and is held from others by its number (`Kept`).
- **A person's press is a press.** WebView2 takes no script's word for one (`userGesture` of the DevTools protocol): a
  window by a person, the full screen. A test presses with `Page::input`, again until something comes of it: a page just
  begun takes a moment to be led the pointer.
- **What the app sends a page to, WebView2 takes for a person's doing** (`IsUserInitiated`). So where the engine sends it
  on for what the page asked itself, a way allowed later or a window let go in the page, it keeps whose doing that was
  (`Sent` in `win/requests.rs`), and the redirects have it by the navigation's number. Of back, forward and `reload`
  WebView2 repeats what it said as the page first came there, `history.back()` of a script among them. On macOS the last
  press tells (`Hand::is_pressed`).
- **The person's cursor is never moved.** `SendPointerInput` of WebView2 takes the system's cursor to where the finger is:
  the tests of touch pulled Ivan's mouse to (100, 100) while he worked (2026-12-24). Fingers and a pen go through the
  DevTools protocol, which does not, and the test of them fails where the cursor follows.
- **On Windows a page has the focus while its view has it**, or an agent types in it, or no view shows it
  (`WebPage::has_focus`). A press gives WebView2 the system's focus besides, whatever the page is told, so it is taken
  away again (`SetFocus(None)`): given to the page's `Seat` it could make that window active over the app's.
- **What a page asks takes the keys only from the page** (`over/asks.rs`), and is drawn over the page alone: a dialog over
  the window took what a person was writing in another field, and Enter sent it to the site.
- **A script of our own is run without `userGesture`.** With it the page's own scripts may open windows for five seconds.
- **A page that is told it has the focus is never hidden.** `Emulation.setFocusEmulationEnabled` keeps it drawing, so it
  is taken off before `SetIsVisible(false)`.
- **The browser is never given a folder it cannot write to.** It tells of that in a window of its own and not to the app,
  so the folder is tried first (`is_writable`).
- **No DevTools port by default.** Agents go through `WebPage::cdp`. A port opens the browser to every program on the
  machine, so only the app's own switches may ask for one.
- **This is a library: it gives the means, and the app decides.** Nothing an app may want otherwise is fixed in the code:
  it is a field of `EngineOptions`, `PageOptions` or `AgentOptions` with a default, or a `Request` the app answers. A
  default is the safe one: a temporary profile, no permission, no download, no scripts for an agent.
- **How many profiles there are and what each is for is the app's** (`Profile::kept`, `Profile::temporary`). None is the
  person's Edge or Chrome. Tests and hand runs use a temporary one.
- **What reads sign-ins is a right of its own.** The tools of cookies, storage, scripts and CDP are of `agent::FULL`,
  apart from the others (`agent::SCOPE`). A cookie's value is in no `Debug`, and the log tool gives no query.
- **No private name of WebKit is in the crates**: an app with one is not taken by the App Store. The tests alone use them,
  to crash a page.
- **`engine` does not depend on lurq.** The two meet at `FrameSink`.
- **State of a page is in `Signal::new`**, owned by no component, so only what reads it renders. Compare before `set`.
  What a document said of itself is taken back with the next one (`PageEvent::Document`): that it wants to be closed. It
  comes once for each document of the page, before its scripts, and for none of its frames or of the places in it.
- **A file is 600 lines at most.** One that outgrows it is split by what its parts do.
- **Few comments.** Only what the code cannot say: why, a quirk of WebView2 or Windows, a limit the caller must know.
  One short line. Never a comment that repeats a name.
- `crates/lurq_browser/README.md` is for who takes the library: `cargo test -p lurq_browser --features mcp --doc`
  compiles its code.

## Known gaps

- The browser still draws the tip of a `title` in a window of its own.
- What is chosen in a list is told to the page by a script, so its `input` and `change` are not trusted events
  (`isTrusted`). A color is given once its picker is closed, not as it is dragged.
- A line between the options of a `<select>` (`<hr>`) is told to the app and not drawn. A `<select>` in a closed shadow
  tree opens the browser's own list.
- A pen that hovers is told as a mouse, and its tilt is not told at all.
- An input method is tried through lurq's own events and not with one of the system's by hand.
- What is dragged out of a page to another program goes nowhere: a drag stays in the page.
- A person is not known to be in a page by what a screen reader does there for them: it does not go through the view.
- `showOpenFilePicker`, `print()` and a client's certificate still open windows of the system's: WebView2 and the DevTools
  protocol have no way to take them, or none is used yet.
- That an address of another app is opened once allowed (`ShellExecuteW`) is held by no test, for it would open one.
- lurq's own accessibility is not merged (`feat/accessibility`), so what lurq draws over a page, an `alert` among it, is
  not told yet. Neither is that the focus came to a page from the app's own controls, until it moves in the page.
- What is under the pointer or a finger is lurq's window for what reads the screen, not the page's element there
  (`ElementFromPoint`).
- A page was read by a client of UI Automation, and not yet heard with Narrator or NVDA. The browser's window is of
  another program, and NVDA leaves out what is not in the window in front: it is to be tried.
- A page asleep gives its memory back only where Windows needs it. None is closed to be loaded anew when it is wanted.
- A frame of another site that hangs is not told of: WebView2 speaks of the page's own process.
- An agent does not read a frame of another site on Windows: it has a session of its own. It presses there by the picture (`x`, `y`)
  and types where the caret is.
- An agent drags nothing, and gives a page no file.
- What an agent is not told has these holes. A field in a closed shadow tree is not seen. A code's field that says nothing
  of itself is a field as any other, a card's too, and so is each box of a code but the one that says it. A page that
  takes the keys itself and has no field tells of none. A secret that a page changes is not found: in base64, hashed,
  turned round, with
  spaces put in, in parts, or drawn on a canvas. Of what a page repeats as it is typed the first three letters are read.
  A secret is forgotten with its page, so what is typed in a window that then closes is not hidden in the page that
  opened it. An agent that writes the right guess itself, or sends a page to a list of guesses, may see that it was right.
  A value is not wiped from the memory once it is let go of.
- Windows 10 was never tried. The capture of a visual is there since its version 1903.

### On macOS

- A page believes that it has the focus always. WebKit has it go by the page's window, and gives a window that is not
  the key one no move of the pointer: told of the focus as on Windows, no page without it heard the pointer (13 tests of
  `over::`, 2026-12-27). To be tried: no first responder in a window that stays the key one.
- Tab does not leave a page, nor come into it from an end: WebKit has no public call for either. Asking for the caret is a
  user's gesture to the page there, for WebKit runs each script of an app's as one.
- `Page::cdp`, `Page::on_cdp` and `Page::memory` are refused, and an agent has no tool of the protocol: WebKit has none for
  an app.
- A script that never ends is ended only by making the page anew, without its history. A hang is found by asking the page
  after a person's press, and not told by WebKit.
- **The process of a page that hung works on until the app ends, on a whole core**, whether the page was left, made anew
  or closed: WebKit ends none that has not taken its leave. It does so at the lowest priority, and gives way to
  everything else, but for one that owes the app the answer of a script (`Page::eval`): that one goes before others. So
  whether a page answers is asked with no script (`world::once_answers`). To end it takes a private name of WebKit's.
- Why a page crashed is not told (`Cause::Unknown`), and `Part::Browser` and `Part::Frame` never are.
- `Dialog::Leave` is never asked: a page's `beforeunload` is passed over.
- A place, notifications and the other rights WebKit has no public question for are refused. The camera and the microphone
  need the words of the app's `Info.plist`, and are asked for once in a document.
- `PageOptions::muted` leaves what a script plays by `AudioContext`. `PageOptions::autofill`, `EngineOptions::switches` and
  `EngineOptions::language` do nothing. `EngineOptions::folder` names the kept profiles, and what they keep is where macOS
  has it.
- A finger is a pointer to the page and gives no `TouchEvent`; a pen is a mouse with no pressure. The way of a wheel is in
  points under a zoom too.
- The journal is of scripts in the page: it has nothing of workers, and of a picture or a style only that it was asked for
  and for how long.
- A page that plays does not sleep, nor do two that know of each other by a window. `freeze` and `resume` are not told.
- The image itself is not copied from the menu, only its address. Fields of a month and of a week are of text.
- What a form gave is asked for anew, by its address alone, as the page is gone back to, and as an agent loads it again.
- `open()` gives a page a window that then closes, where the app refuses it later and not at once.
- **Two programs with one bundle's identifier, or with none, are one to the system's capture** (`replayd`): it tells one
  the windows of the other, or gives it no frame. Of a test repeated beside another such program 4 of 33 had no frame for
  ten seconds, and 1 of 25 with one identifier for both; with an identifier of its own for each, none of 109. An app in a
  bundle has one. One that is run as a bare file (`cargo run`) is given one by an `Info.plist` in the file itself
  (`-sectcreate __TEXT __info_plist`).
- A page in a window that is wholly covered is one nobody sees, and its last picture stays meanwhile.
- A page was found by AppKit's own accessibility, and not yet heard with VoiceOver, nor read by a tool of another program.
- An input method was tried through lurq's own events, and not with one of the system's by hand.
- What a page logs is told with no time of the page's own, but for requests: a line that comes the very moment a person
  gives the page back may count as written after.
- The system's own lists and pickers (`PageOptions::system_pickers`) were not looked at.
