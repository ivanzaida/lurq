# Accessibility

How lurq's windows become something a screen reader, a magnifier and other assistive tools can read and drive. The
decisions behind it are in [decisions.md](decisions.md#2026-12-17) (2026-12-17); this is the work they lead to.

## 1. Where it stands (2026-12-17)

- **The semantics are there, for tooling alone.** Components say what they are on their nodes as strings:
  `describe("a11y_role", ..)` and `describe("a11y_name", ..)` about 300 times each, about 60 roles in ARIA's words
  (`button`, `dialog`, `listbox`, `slider`, `tab`, `grid` and the rest), and states and values (`a11y_expanded`,
  `a11y_selected`, `a11y_checked`, `a11y_valuenow`/`min`/`max`/`text`, `a11y_disabled`, `a11y_invalid`,
  `a11y_busy`), relations (`a11y_controls`, `a11y_activedescendant`) and live regions (`a11y_live`). The playbook
  asks every component for `label(&str)`. This is the hook of the design system's plan (its section 9).
- **Only the DevTools and the MCP server read them.** What a node is, where nothing was said (a button, a text
  input, a checkbox), and its state are worked out in `mcp/tools/semantics.rs` and `inspect.rs`, behind `mcp`.
- **Focus is there**: Tab and Shift+Tab, `focus_visible`, `inert`, `a11y_hidden`.
- **Some of the system's settings are followed**: reduced motion, a high contrast theme. The theme has a
  `text_scale`; whether it follows the system's text size is to be checked.
- **Nothing reaches the system.** No UI Automation, NSAccessibility, UIAccessibility or DOM: Narrator, NVDA and
  VoiceOver find an empty window. The one bridge is the hidden system caret of #402 on Windows.

## 2. Phases

### Phase 0. The semantic tree, in the engine

Everything after it stands on it.

- A node's semantics, typed: `Role` (an enum), name, description, states, value and range, relations, live. Worked
  out in one place, from the node's kind and what its component said, always built, not behind `mcp`.
- Components say it typed (`.role(Role::Button)`, `.expanded(true)`, ...), in place of `describe("a11y_*", ..)`.
  The DevTools and the MCP server read the same semantics and show them in the words they show today, so their
  tests and the agents that read them see no change.
- A node keeps one id across renders, for as long as it is the same element: an adapter of the system names
  nodes by it between updates. MCP's refs live only until the next snapshot, so this is to be checked first, and
  is the phase's largest risk.
- Updates are of what changed in a pass, not the whole tree.
- What an assistive tool asks for (focus, the default action, set a value, increment and decrement, scroll into
  view, expand and collapse) reaches the element the way MCP's `invoke` and `set_value` do now.
- Tests: snapshots of the semantic tree, headless.

**Built (2026-12-17, on `feat/accessibility`).**

- `lurq::a11y`: `Role` (WAI-ARIA 1.2's roles, with `Text` and `Canvas` of lurq's own), `Semantics` and its enums
  (`Toggled`, `HasPopup`, `Current`, `Live`, `Orientation`, `Sort`, `AutoComplete`). An element's
  `.semantics(..)` and `NodeUpdate::semantics` keep them on the node in every build; `describe("a11y_*", ..)` is
  read into the same semantics, and the DevTools and the MCP server show them in the words they did.
- A node's id holds across renders already: ids are a counter never reused, and a render carries each one over
  to the element that goes on (`Node::preserve_ids_from`, by place and by key). The semantic tree takes them as
  they are.
- `a11y::resolve` works out what a node does not say (role by kind, a button's name from its texts, a check
  box's state, a slider's range, a select's being open); MCP reads it from there.
- `Tree::accessibility_tree()` → `A11yTree` (boxes left out, hidden left out with what it holds, the children
  of a button, a tab or a check box read as its name), `A11yTree::update_to` → `A11yUpdate` (the nodes that
  changed, those gone, root and focus), and `Tree::perform_accessibility_action(id, A11yAction)` (focus, click,
  set a value or a number, step, expand and collapse, scroll into view).
- `ElementRefMut::semantics` says them again after a build, with nothing rendered again. An adapter has to learn
  of such a change without a pass: for phase 1.
- Every component of `ui` and `components`, and the gallery, says its semantics typed: about a thousand
  `describe("a11y_*", ..)` moved to `.semantics(..)` (the same words to tooling; the suites pass as they did).
  The roles and popups components passed as ARIA's words are typed too (`Alert::role`, `Banner::role`,
  `Callout::role`, a text box's role, a select trigger's popup); a number input now says it is a spin button,
  which its text box had always said over it. `NodeUpdate::semantics_over` says semantics over what a part said
  of itself; `NodeUpdate::undescribe` is gone.

### Phase 1. Windows and macOS, through AccessKit

- `accesskit_windows` (UI Automation) and `accesskit_macos` (NSAccessibility), driven from lurq's own shell.
- The tree is built only once a tool asks for it (AccessKit's activation), so an app with no screen reader pays
  nothing.
- An adapter for each window, secondary windows too; bounds in the window's pixels, through scrolls and
  transforms.
- Checked with Narrator, NVDA, VoiceOver and Accessibility Insights, and by a UI Automation client in another
  process, as the caret of #402 was.

**Built (2026-12-17, on `feat/accessibility`).**

- `accesskit_winit` 0.34 (AccessKit 0.25, winit 0.30), for Windows and macOS only: a window's adapter is made in
  `winit_shell/accessibility.rs` before the window is shown, with handlers of lurq's own: a tool's request for the
  tree and its actions are left for the window's loop and wake it, and the loop gives the whole tree at once
  (`Tree::accessibility_tree`, `A11yTree::as_update`), then after each pass what changed (`A11yTree::update_to`),
  and does what was asked (`Tree::perform_accessibility_action`). A semantics said again through an element's ref,
  with no pass, is seen by a count (`a11y::said_again`).
- `a11y/accesskit.rs` maps lurq's roles, states and actions to AccessKit's; bounds are the window's physical
  pixels; the window's node is a `Window` named by its title; ARIA's rows and columns from 1 are AccessKit's from 0.
- While a modal is open the tree holds the topmost modal and the layers over it, and an inert subtree is left
  out. What is clicked is a button only where it holds no control of its own (a dialog's panel is not).
- Checked on Windows by a UI Automation client in another process (PowerShell's .NET client) on the gallery's
  `/input`: the window `lurq gallery` of framework `lurq`, 1102 elements (texts, links, buttons, 46 edits, combo
  boxes, spin buttons, tabs) with their names and values, bounds where MCP has them; `ValuePattern.SetValue` on
  a text box reached the app's value and its focus. `cargo check` for `aarch64-apple-darwin` passes; nothing has
  run on a Mac, and no screen reader has been heard yet (Narrator, NVDA, VoiceOver).
- `controls` and `active_descendant` are given as elements (2026-12-23): an id, or what an item is called, is
  looked for once the tree is built, and what is not in the tree is not said. The element with the focus has the
  item the keys are on, so a screen reader says each option of a select, a combobox, a command palette, mentions
  and a rich text editor's links as the keys come to it. Of two items of one name, the one the component marks is
  meant. A combobox is one element, its input, with the select's name and state.
- On Windows a window opened without the focus has its adapter too (2026-12-23): it is made hidden, and shown
  without being activated. On a Mac it has none yet: showing a hidden window there gives it the focus.
- Not yet: on macOS a web page of `lurq_browser` is not found in the window. AccessKit's `accessibilityChildren` of the
  view leaves out what the view was given by others (`mac/spoken.rs`). To be tried on a Mac.

### Phase 2. Text

- Text inputs, text areas, the rich text editor and the code editor, and static text, as AccessKit's text runs:
  where each character is, from the glyph layout, with the caret and the selection.
- That is UI Automation's `TextPattern` and `TextPattern2::GetCaretRange` (the rest of #402) and NSAccessibility's
  text. The largest phase.

**Built (2026-12-18, on `feat/accessibility`).**

- `a11y::A11yText` (`a11y/text.rs`): a text input's text as runs, one a line (a line longer than 255 characters,
  AccessKit's most, goes on in the next run), built from the layout's caret positions (`TextInputState::
  caret_table`): each character as the editor selects it (a grapheme), where it starts and how wide, the line's
  break as its last character of no width, words starting after a space as the editor's Ctrl+arrows go, and the
  run where it is drawn, from where the input's text starts in its box (`LayoutEngine::text_input_text_origin`,
  the origin the input method's caret area is placed from). A password's runs are its mask's characters.
- Its caret and selection are places among the runs (`A11yTextPosition`), from the input's bytes and back.
- AccessKit's `TextRun` nodes under the input, with its `TextSelection`; `SetTextSelection` selects,
  `ReplaceSelectedText` types in place of the selection, and a value set by a tool is typed in place of all there
  was: the app hears all three through `on_input`, as it hears a person (phase 1 set the value with no
  `on_input`).
- Checked on Windows by UI Automation's `TextPattern` from another process, on the gallery's `/input`: the
  document's text, the second word `big ` by word navigation, its rectangle and the document's inside the box
  (12 logical pixels in: the padding), the selection set by `Select()` read back.
- The caret, read over UI Automation's COM client (`comtypes`): the text pattern's selection where nothing is
  selected is the caret, after `Hello `, its rectangle of no width the line's height inside the box. AccessKit's
  Windows adapter gives `TextPattern` and not `TextPattern2`, so `GetCaretRange` finds nothing: a tool that asks
  it falls back to the selection, or to the hidden system caret of #402 (`GetGUIThreadInfo`).
- A line that runs right to left is a run of that direction (2026-12-23).
- Not yet: a line of both directions is one run, of the direction most of it has, so the place of some of its
  characters is not exact; a text's runs outside text inputs (static text is read by its name).

### Phase 3. What is announced

Live regions, toasts and notifications, a search's count. The words lurq says by itself here (a role's
description and the like) are the locale's, as every word of lurq's is.

**Built (2026-12-18, on `feat/accessibility`).**

- An alert is live and cuts in, a status and a log are live and wait their turn, as ARIA's roles are, where an
  element says no `live` of its own. A box that says it is live is an element of the tree (its content would
  otherwise be lifted out of it and said by nothing). A control in a live region is not live itself: a toast says
  its words, not "Close" after them.
- `WindowHandle::announce(text, Live)` (and `Window::announce`): what is not shown is said, as a status of no size
  at the window's corner; two of them in turn, so the same words said again are a status that has just come and
  are said again.
- A toast of a warning or of what could not be done is an alert (`ToastVariant::role`); a field's error under
  it is a live region, its description is not; a copied block of code says the locale's `copied` (or
  `copy_failed`, cutting in), mounted or not; a row a sortable list's keyboard moves says where it stands now
  (`common.place_of`, "3 of 4"). The words of roles lurq names itself (a carousel's, a slide's, a chart's) were
  the locale's already.
- Checked on Windows by UI Automation's COM client listening for `LiveRegionChanged` in the gallery's window: a
  toast shown by "Show toast" raises one, `Settings saved`, polite, and its close button none. Narrator said
  "Close, button" after the words all the same (heard 2026-12-23): it reads all a live region holds. A toast's text
  is the live region now, and the toast a group around it and its controls. The copy's
  announcement is checked headless (a clipboard of the test's own).

### Phase 4. iOS

The shell is lurq's own, so its view gives UIAccessibility its elements (`accessibilityElements`) from the same
semantic tree; VoiceOver's gestures become the same actions, its escape (two fingers, a Z) closes a dialog.
AccessKit has an iOS adapter now (`accesskit_ios` 0.3, which `accesskit_winit` 0.34 uses on iOS): the phase
starts by trying it with lurq's own text view, before writing one.

### Phase 5. Web

A canvas says nothing to a screen reader. A hidden DOM of ARIA elements mirrors the semantic tree and its focus, as
Flutter's web engine does. AccessKit has no web adapter.

### Phase 6. Keeping it

- A pass over the gallery's pages, as the narrow test is: every element that can be used has a role and a name and
  is reached by the keyboard, the focus ring shows, the tokens' colours meet WCAG AA's contrast.
  Of these, roles and names are built (2026-12-23, below); the keyboard's reach, the ring and the contrast are not.
- The playbook counts accessibility in what makes a component done.
- The system's settings: its text size (Dynamic Type on iOS), high contrast as a theme, reduced transparency for
  Liquid Glass.

**Built of it (2026-12-23, on `feat/accessibility`).** `cargo test -p gallery spoken` reads the semantic tree of
every page of the gallery and fails for a control with no role or no name. A field, a slider or a cell with no name
is let by: the gallery shows them bare for their look, and the app that uses one names it. What it found first:

- a select never said what is chosen in it; it is its value now, and its placeholder is its name where it has none;
- only a button was named by its texts: an option, a tab, a link, a menu item, a heading and a cell are too;
- what takes the focus and says no role was nothing: it is a group;
- a video's picture was a button with no name beside the play button; the edges of a floating panel were two more
  beside its grip; a splitter's divider and an audio player's line had no name.

## 3. Order

| Phase | Depends on | Size |
| --- | --- | --- |
| 0. Semantic tree | — | large: the core, and every component's `describe("a11y_*")` |
| 1. Windows, macOS | 0 | medium |
| 2. Text | 1 | large |
| 3. Announcements | 1 | small |
| 4. iOS | 0 (and 2 for its text) | medium to large |
| 5. Web | 0 | medium to large |
| 6. Keeping it | 1 | medium, then in every component's work |
