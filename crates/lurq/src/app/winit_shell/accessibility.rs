//! A window's semantic tree given to the system's assistive tools through AccessKit: UI Automation on Windows,
//! NSAccessibility on macOS. Nothing is built until a tool asks for the tree (a screen reader, an automation
//! client); from then on, what changed is given after each pass, and what a tool asks is done on the window's
//! loop.

use std::sync::{
  Arc, Mutex,
  atomic::{AtomicBool, Ordering},
};

use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use winit::{event::WindowEvent, event_loop::ActiveEventLoop, window::Window};

use crate::{
  a11y::{
    A11yTree,
    accesskit::{action_of, tree_update},
  },
  app::{Tree, window::WindowWaker},
};

/// What the adapter's handlers, called on the system's threads, leave for the window's loop.
struct Asked {
  /// A tool asked for the whole tree.
  tree: AtomicBool,
  /// No tool reads the tree any more: what it was given is dropped.
  gone: AtomicBool,
  actions: Mutex<Vec<ActionRequest>>,
  wake: WindowWaker,
}

struct Handlers(Arc<Asked>);

impl ActivationHandler for Handlers {
  fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
    // The tree is the loop's: it is given from there, at once.
    self.0.tree.store(true, Ordering::Release);
    (self.0.wake)();
    None
  }
}

impl ActionHandler for Handlers {
  fn do_action(&mut self, request: ActionRequest) {
    self.0.actions.lock().unwrap().push(request);
    (self.0.wake)();
  }
}

impl DeactivationHandler for Handlers {
  fn deactivate_accessibility(&mut self) {
    self.0.gone.store(true, Ordering::Release);
  }
}

/// A window's AccessKit adapter and the tree it was last given.
pub(super) struct Accessibility {
  adapter: accesskit_winit::Adapter,
  asked: Arc<Asked>,
  /// The tree the adapter was last given; `None` before a tool asked, and after it stopped reading.
  given: Option<A11yTree>,
  /// A pass ran since the tree was last given.
  passed: bool,
  /// What elements' refs said of their semantics when the tree was last given (`a11y::said_again`).
  said: u64,
}

impl Accessibility {
  /// An adapter for `window`, which must not have been shown yet: AccessKit takes a window before it is. `None`
  /// for one shown already (on a Mac, a window opened without the focus is shown at once).
  pub(super) fn attach(event_loop: &ActiveEventLoop, window: &Window, wake: WindowWaker) -> Option<Self> {
    if window.is_visible() == Some(true) {
      return None;
    }
    let asked = Arc::new(Asked {
      tree: AtomicBool::new(false),
      gone: AtomicBool::new(false),
      actions: Mutex::new(Vec::new()),
      wake,
    });
    let adapter = accesskit_winit::Adapter::with_direct_handlers(
      event_loop,
      window,
      Handlers(asked.clone()),
      Handlers(asked.clone()),
      Handlers(asked.clone()),
    );
    Some(Self {
      adapter,
      asked,
      given: None,
      passed: false,
      said: crate::a11y::said(),
    })
  }

  /// Lets the adapter see the window's event: its focus, its size.
  pub(super) fn process_event(&mut self, window: &Window, event: &WindowEvent) {
    self.adapter.process_event(window, event);
  }

  /// Does what tools asked of `tree`, and gives the adapter what changed of it: the whole tree where a tool asked
  /// for it, what changed since it was last given after a pass. Whether anything was done that is to be drawn.
  pub(super) fn sync(&mut self, window: &Window, tree: &mut Tree, passed: bool) -> bool {
    self.passed |= passed;
    if self.asked.gone.swap(false, Ordering::AcqRel) {
      self.given = None;
    }
    let actions = std::mem::take(&mut *self.asked.actions.lock().unwrap());
    let mut acted = false;
    for request in &actions {
      if let Some((target, action)) = action_of(request) {
        acted |= tree.perform_accessibility_action(target, action);
      }
    }
    if acted {
      tree.request_redraw();
    }
    let wanted = self.asked.tree.swap(false, Ordering::AcqRel);
    let said = crate::a11y::said();
    if !(wanted || self.passed || said != self.said) {
      return acted;
    }
    self.passed = false;
    self.said = said;
    let scale = window.scale_factor();
    let title = window.title();
    let given = &mut self.given;
    self.adapter.update_if_active(|| {
      let mut now = tree.accessibility_tree();
      // The window is called by its title, where its root says nothing.
      if let Some(root) = now.root.and_then(|root| now.nodes.get_mut(&root))
        && root.name.is_none()
        && !title.is_empty()
      {
        root.name = Some(title);
      }
      let full = wanted || given.is_none();
      let update = match given.as_ref() {
        Some(before) if !full => before.update_to(&now),
        _ => now.as_update(),
      };
      *given = Some(now);
      tree_update(&update, scale, full)
    });
    acted
  }
}
