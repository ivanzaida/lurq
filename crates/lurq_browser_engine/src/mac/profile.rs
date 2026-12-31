//! Where a profile's cookies, storage and cache are.

use std::{cell::RefCell, collections::HashMap, os::unix::ffi::OsStrExt, path::Path};

use objc2::{AllocAnyThread, rc::Retained};
use objc2_foundation::{NSString, NSUUID};
use objc2_web_kit::WKWebsiteDataStore;

use super::{ASKED, HOSTS, Host, Result, data, mtm};
use crate::Profile;

const LONGEST: usize = 60;

fn is_name(name: &str) -> bool {
  let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte);
  !name.is_empty() && name.len() <= LONGEST && name.bytes().all(is_plain)
}

/// macOS keeps the stores of a program itself and knows them by a number. The same folder and name are the same one, in
/// every version of the program: so the hash (FNV-1a) is written here.
fn number(folder: &Path, name: &str) -> String {
  let text = [folder.as_os_str().as_bytes(), b"\0", name.as_bytes()].concat();
  let half = |from: u64| {
    let hash = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    text.iter().fold(from, hash).to_be_bytes()
  };
  let [a, b, c, d, e, f, g, h] = half(0xcbf2_9ce4_8422_2325).map(|byte| format!("{byte:02X}"));
  let [i, j, rest @ ..] = half(0x6c75_7271_7765_6231).map(|byte| format!("{byte:02X}"));
  format!("{a}{b}{c}{d}-{e}{f}-{g}{h}-{i}{j}-{}", rest.concat())
}

thread_local! {
  /// WebKit writes cookies down late, and not those of a store that is let go of before: so none is.
  static KEPT: RefCell<HashMap<String, Retained<WKWebsiteDataStore>>> = RefCell::default();
}

fn kept(number: String) -> Retained<WKWebsiteDataStore> {
  let make = |number: &String| {
    let number = NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(number));
    // SAFETY: the number is not zero.
    unsafe { WKWebsiteDataStore::dataStoreForIdentifier(&number.expect("it is written as one"), mtm()) }
  };
  KEPT.with_borrow_mut(|kept| kept.entry(number).or_insert_with_key(make).clone())
}

/// The engine ended, and with it what lasts as long, where no other has the same profiles.
pub(super) fn leave(host: Host) {
  for (_, store) in host.stores.iter().filter(|(profile, _)| profile.is_kept()) {
    if !Host::has(store) {
      data::end_session(store);
    }
  }
}

impl Host {
  fn has_ended(engine: u64, profile: &Profile) -> bool {
    HOSTS.with_borrow(|all| {
      let mut plans = all.plans.values();
      let has = plans.any(|plan| plan.of.engine == engine && plan.of.options.profile == *profile);
      !has && all.hosts.get(&engine).is_some_and(|host| host.lives.is_over(profile))
    })
  }

  /// Whether the profile was forgotten, and no page has it.
  pub(crate) fn is_over(profile: &Profile) -> bool {
    Self::has_ended(ASKED.get(), profile)
  }

  /// Ends a profile that was forgotten, unless a page has it still.
  pub(crate) fn let_go(profile: Profile) {
    Self::ends(ASKED.get(), &profile);
  }

  /// What a temporary store holds is gone with it.
  pub(super) fn ends(engine: u64, profile: &Profile) {
    if Self::has_ended(engine, profile) {
      drop(Self::with(engine, |host| host.stores.remove(profile)));
    }
  }
}

pub(super) fn store(engine: u64, profile: &Profile) -> Result<Retained<WKWebsiteDataStore>> {
  if !is_name(profile.name()) {
    return Err(format!("no profile can be named {:?}", profile.name()));
  }
  let made = Host::with(engine, |host| {
    let folder = &host.options.folder;
    let make = || {
      if profile.is_kept() {
        kept(number(folder, profile.name()))
      } else {
        // SAFETY: called on the main thread.
        unsafe { WKWebsiteDataStore::nonPersistentDataStore(mtm()) }
      }
    };
    host.stores.entry(profile.clone()).or_insert_with(make).clone()
  });
  made.ok_or_else(|| "the browser ended".into())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_kept_profile_is_found_again_by_its_folder_and_name() {
    let (one, other) = (Path::new("/a"), Path::new("/b"));
    assert_eq!(number(one, "work"), number(one, "work"));
    assert_ne!(number(one, "work"), number(other, "work"));
    assert_ne!(number(one, "work"), number(one, "home"));
    let uuid = NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(&number(one, "work")));
    assert_eq!(
      uuid.map(|uuid| uuid.UUIDString().to_string()),
      Some(number(one, "work"))
    );
    assert!(is_name("a-b_c.1") && !is_name("") && !is_name("я") && !is_name(&"a".repeat(61)));
  }
}
