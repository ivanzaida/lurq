//! The lock a theme's values are in.

use parking_lot::{RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Its reads nest: what holds a [`ThemeRef`](super::ThemeRef) may read the theme again, and what it calls may, though
/// another thread waits to write. With a lock that lets a waiting writer go first the two wait for each other.
pub(super) struct ThemeLock<T>(RwLock<T>);

impl<T> ThemeLock<T> {
  pub(super) fn new(value: T) -> Self {
    Self(RwLock::new(value))
  }

  pub(super) fn read(&self) -> RwLockReadGuard<'_, T> {
    self.0.read_recursive()
  }

  pub(super) fn write(&self) -> RwLockWriteGuard<'_, T> {
    self.0.write()
  }
}
