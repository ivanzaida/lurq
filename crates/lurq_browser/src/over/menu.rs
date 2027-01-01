use std::sync::Arc;

use lurq::{
  app::{component::Component, ctx::Ctx},
  core::{ElementRef, Signal},
  node::Element,
  ui::{self, current_locale},
};
use lurq_browser_engine::{MenuItem, MenuKind};

use super::{Open, What};
use crate::Touch;

pub(super) struct OpenMenu {
  open: Signal<bool>,
  /// Of each submenu, in the order they are met in.
  within: Vec<(Signal<bool>, ElementRef)>,
}

/// WebKit has no words for its commands, and WebView2 says its own.
fn words_of(item: &MenuItem) -> Arc<str> {
  let locale = current_locale();
  let (web, editing) = (&locale.web, &locale.editing);
  let word = match item.name.as_str() {
    _ if !item.label.is_empty() => return item.label.as_str().into(),
    "openLinkInNewWindow" => &web.open_link,
    "saveLinkAs" => &web.save_link,
    "copyLinkLocation" => &web.copy_link,
    "saveImageAs" => &web.save_image,
    "copyImageLocation" => &web.copy_image_link,
    "undo" => &editing.undo,
    "redo" => &editing.redo,
    "cut" => &editing.cut,
    "copy" => &editing.copy,
    "paste" => &editing.paste,
    "pasteAndMatchStyle" => &web.paste_plain,
    "selectAll" => &locale.common.select_all,
    "back" => &web.back,
    "forward" => &web.forward,
    "reload" => &web.reload,
    name => return name.into(),
  };
  word.clone()
}

fn submenus(items: &[MenuItem]) -> usize {
  let of = |item: &MenuItem| match &item.kind {
    MenuKind::Submenu(items) => 1 + submenus(items),
    _ => 0,
  };
  items.iter().map(of).sum()
}

impl Component for OpenMenu {
  type Props = Open;

  fn create(ctx: &mut Ctx) -> Self {
    let count = match &ctx.props::<Open>().asked.what {
      What::Menu { items, .. } => submenus(items),
      _ => 0,
    };
    Self {
      open: Signal::new(true),
      within: (0..count).map(|_| (Signal::new(false), ElementRef::new())).collect(),
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let open = ctx.props::<Open>().clone();
    let close = open.closer();
    let menu = ui::Menu::new(self.open.clone(), open.place.anchor.clone()).on_open_change(move |open| {
      if !open {
        close();
      }
    });
    match &open.asked.what {
      What::Menu { of, items, .. } => {
        let menu = menu.at(Some(open.place.page.in_window(of.at)));
        filled(menu, items, &open, &mut self.within.iter())
      }
      _ => menu,
    }
  }
}

fn filled<'a>(
  mut menu: ui::Menu,
  items: &[MenuItem],
  of: &Open,
  within: &mut impl Iterator<Item = &'a (Signal<bool>, ElementRef)>,
) -> ui::Menu {
  for item in items {
    let mut row = ui::MenuItem::new(&words_of(item)).disabled(!item.enabled);
    if !item.shortcut.is_empty() {
      row = row.shortcut(&item.shortcut);
    }
    row = match &item.kind {
      MenuKind::Separator => {
        menu = menu.separator();
        continue;
      }
      MenuKind::Submenu(items) => match within.next() {
        Some((open, anchor)) => {
          let inner = ui::Menu::new(open.clone(), anchor.clone());
          row.submenu(filled(inner, items, of, within))
        }
        None => continue,
      },
      MenuKind::Checked(on) => row.checked(*on),
      MenuKind::Command => row,
    };
    if !matches!(item.kind, MenuKind::Submenu(_)) {
      let (page, asked, id) = (of.place.page.clone(), Arc::clone(&of.asked), item.id);
      row = row.on_select(move || {
        page.0.hands.person_is_in(Touch::Choice);
        if let What::Menu { reply, .. } = &asked.what {
          reply.give(id);
        }
      });
    }
    menu = menu.item(row);
  }
  menu
}
