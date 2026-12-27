---
title: Accessibility
description: What screen readers and other assistive tools are given of a window, how an element says what it is, announcements, and testing.
---

# Accessibility

A window gives the system's assistive tools (Narrator and NVDA on Windows, VoiceOver on macOS, magnifiers, automation clients) a tree of its elements: what each is, what it is called, its state and value, where it is, and what can be done with it. The tree is given through [AccessKit](https://accesskit.dev). Nothing is built until a tool asks for it; from then on it is told what changed after each pass, and what it asks (press, take the focus, set a value, select text) is done in the window as a person does it.

Windows and macOS are covered. iOS, Android, Linux and the browser are not yet.

The components of `lurq::ui` say all of this themselves. What the app adds is names: a control with no words of its own takes them by `label(..)`.

```rust
use lurq::ui::{Button, Select, icons};

Button::new("Close").icon(icons::CLOSE).icon_only(true);
Select::new(theme, [("light", "Light"), ("dark", "Dark")]).label("Theme");
```

## Saying What An Element Is

An element built from the engine's boxes says what it is with `Semantics`:

```rust
use lurq::{
  a11y::{Role, Semantics},
  components::Row,
};

Row::new()
  .tab_index(0)
  .semantics(Semantics::new(Role::Switch).name("Notifications").checked(on))
  .on_click(move |_| toggle());
```

- `Role` has ARIA's roles. `Semantics::none()` says the rest and leaves the role to be worked out.
- What an earlier `.semantics(..)` said stands, and a later one adds what was not said: what the app says of a component stands over what the component says of itself.
- Names are words of the app's language, as every word on the screen is.
- `hidden(true)` leaves out an element with all it holds: a decoration, a chart's axis that is said elsewhere.

What is not said is worked out:

| Element | Said by itself |
| --- | --- |
| A button, link, tab, option, menu item, heading, cell | Its name, from the texts in it |
| A text input | Its name from its placeholder, its text, its caret and its selection |
| A select | Its placeholder as its name, the chosen options as its value, whether it is open |
| A combobox | Its input is the combobox: one element, with the select's name and state |
| A check box, a slider | Its state; its value and range |
| A box that takes the focus and says no role | A group |
| A row, a column, a stack | Nothing: what it holds is in what holds it |

A placeholder is a poor name, since it says an example more often than a purpose. Give a field a [`Field`](../design-system/#field) or a `label`.

## Relations

`controls("panel-id")` names, by their ids, the elements that an element opens or changes.

A list may be moved through while the focus stays in the text over it, as a command palette's is. The element with the focus then says which item the keys are on, by the item's id or its name, and a screen reader says each item as the keys come to it:

```rust
input.semantics(Semantics::new(Role::ComboBox).expanded(true).active_descendant("result-3"));
```

`Select`, `Combobox`, `MultiSelect`, `CommandPalette`, `Mentions` and the links of `RichTextEditor` do this.

## Announcements

What changes on the screen is said where it is in a live region: `Role::Alert` cuts into what is being said, `Role::Status` and `Role::Log` wait for it to end, and `.live(Live::Polite)` makes one of any box. Toasts, alerts and a field's error are live already.

What is not shown is announced by the window:

```rust
use lurq::a11y::Live;

ctx.window().announce("3 results", Live::Polite);
```

## Testing

`Tree::accessibility_tree()` gives the tree with no window. `outline()` writes it a line for each element:

```text
- root
  - heading "Settings" level=1
  - button "Save"
  - textbox "Name" value=
```

A test that goes over it finds the controls that nothing names:

```rust
for node in tree.accessibility_tree().walk() {
  assert!(!node.actions.click || node.name.is_some(), "{:?} has no name", node.role());
}
```

`Tree::perform_accessibility_action(id, A11yAction::Click)` does what a tool asks.
