//! Where Windows leaves the corners of a window square though the window asked for round ones: on every Windows
//! before 11, and in a window arranged beside another one (snapped). A maximized window's are square too, which the
//! tree knows by itself.

use std::sync::OnceLock;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
  Win32::{
    Foundation::HWND,
    System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
  },
  core::{BOOL, PCSTR, PCWSTR, s, w},
};
use winit::window::Window;

/// The first build of Windows 11, which rounds windows.
const FIRST_ROUNDED_BUILD: u32 = 22000;

/// Whether Windows draws the corners of `window` square now, whatever it asked for.
pub(super) fn square(window: &Window) -> bool {
  static ROUNDS: OnceLock<bool> = OnceLock::new();
  !ROUNDS.get_or_init(|| build().is_none_or(|build| build >= FIRST_ROUNDED_BUILD)) || arranged(window)
}

/// A function of a library the process has loaded: these two are in no import library of every Windows lurq runs on.
fn function(library: PCWSTR, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
  // Safety: the names are strings of the program that end in a nul.
  unsafe { GetProcAddress(GetModuleHandleW(library).ok()?, name) }
}

/// Whether Windows arranged the window beside another one, or in a zone of the screen.
fn arranged(window: &Window) -> bool {
  type IsWindowArranged = unsafe extern "system" fn(HWND) -> BOOL;
  static IS_ARRANGED: OnceLock<Option<IsWindowArranged>> = OnceLock::new();
  let Some(is_arranged) = IS_ARRANGED.get_or_init(|| {
    let function = function(w!("user32.dll"), s!("IsWindowArranged"))?;
    // Safety: the type is the function's, as Windows documents it.
    Some(unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, IsWindowArranged>(function) })
  }) else {
    return false;
  };
  let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw()) else {
    return false;
  };
  // Safety: the window is winit's, alive.
  unsafe { is_arranged(HWND(handle.hwnd.get() as *mut _)) }.as_bool()
}

/// The build of the Windows the process runs on, as it is and not as the process's manifest has it told.
fn build() -> Option<u32> {
  #[repr(C)]
  struct Version {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
  }
  type RtlGetVersion = unsafe extern "system" fn(*mut Version) -> i32;
  let function = function(w!("ntdll.dll"), s!("RtlGetVersion"))?;
  // Safety: the type is the function's, as Windows documents it.
  let get = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, RtlGetVersion>(function) };
  let mut version = Version {
    size: size_of::<Version>() as u32,
    major: 0,
    minor: 0,
    build: 0,
    platform: 0,
    service_pack: [0; 128],
  };
  // Safety: `version` is a version block that says its size.
  (unsafe { get(&mut version) } == 0).then_some(version.build)
}

#[cfg(test)]
mod tests {
  #[test]
  fn the_build_of_windows_is_known() {
    // Windows 10 is the first lurq runs on.
    assert!(super::build().is_some_and(|build| build >= 10240));
  }

  #[test]
  fn what_tells_an_arranged_window_is_found() {
    assert!(super::function(windows::core::w!("user32.dll"), windows::core::s!("IsWindowArranged")).is_some());
  }
}
