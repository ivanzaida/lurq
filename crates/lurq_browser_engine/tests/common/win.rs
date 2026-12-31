use std::{
  io::Write,
  sync::{
    Arc, Once,
    atomic::{AtomicBool, AtomicU32, Ordering},
  },
  time::Duration,
};

use lurq_browser_engine::{Cause, Error, Modifiers, Page, Part, Permission};
use serde_json::{Value, json};
use windows::{
  Win32::{
    Foundation::{CloseHandle, HANDLE, HMODULE, HWND, LPARAM, POINT, RECT},
    System::{
      Diagnostics::{
        Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS},
        ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
      },
      LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
        GetModuleHandleExW,
      },
      Threading::{OpenProcess, PROCESS_SUSPEND_RESUME, PROCESS_TERMINATE, TerminateProcess},
    },
    UI::WindowsAndMessaging::{
      EnumWindows, GetClassNameW, GetCursorPos, GetLayeredWindowAttributes, GetWindowRect, GetWindowThreadProcessId,
      IsWindowVisible,
    },
  },
  core::{BOOL, PCWSTR},
};

use super::Folder;

/// What is held with a letter for a command.
pub const COMMAND: Modifiers = Modifiers {
  shift: false,
  ctrl: true,
  alt: false,
  meta: false,
};

/// Of what falls, and why, where the whole browser is ended and where a page is.
pub const FALLS: (Part, Cause) = (Part::Browser, Cause::Crashed);

/// A right pages ask for, and how: a script that gives "granted" or "denied".
pub const RIGHT: (Permission, &str) = (Permission::Notifications, "Notification.requestPermission()");
pub const WHY_IT_FAILED: &str = "ERR_";

pub fn may_be_asked(_page: &Page) {}

/// Runs a script as if no person had a hand in it.
pub fn by_itself(page: &Page, script: &str) -> Value {
  let said = page.cdp("Runtime.evaluate", json!({ "expression": script })).wait();
  said.unwrap()["result"]["value"].clone()
}

/// The names of the cookies the page is given.
pub fn cookies(page: &Page) -> Vec<String> {
  let cookies = page.cdp("Network.getCookies", json!({})).wait().unwrap();
  let name = |cookie: &Value| cookie["name"].as_str().unwrap().to_owned();
  cookies["cookies"].as_array().unwrap().iter().map(name).collect()
}

/// Where the person's own cursor is.
pub fn cursor() -> (i32, i32) {
  let mut cursor = POINT::default();
  let _ = unsafe { GetCursorPos(&mut cursor) };
  (cursor.x, cursor.y)
}

/// Whether the machine has a program for mail.
pub fn sends_mail() -> bool {
  let query = ["query", r"HKCR\mailto\shell\open\command"];
  let has_one = std::process::Command::new("reg").args(query).output().unwrap();
  has_one.status.success()
}

/// Ends the page's process, as a crash of it would.
pub fn crash(page: &Page) {
  assert_eq!(page.cdp("Page.crash", json!({})).wait(), Err(Error::Crashed));
}

/// Has a program that dies say where.
pub fn ready() {
  static ONCE: Once = Once::new();
  ONCE.call_once(|| {
    unsafe { AddVectoredExceptionHandler(0, Some(died)) };
  });
}

/// A test program that dies says nothing of where, and there are machines nobody can look at.
unsafe extern "system" fn died(told: *mut EXCEPTION_POINTERS) -> i32 {
  static TOLD: AtomicU32 = AtomicU32::new(0);
  let record = unsafe { &*(*told).ExceptionRecord };
  // An access violation, and one that crossed a callback of the system's.
  if [0xc000_0005_u32, 0xc000_041d].contains(&(record.ExceptionCode.0 as u32))
    && TOLD.fetch_add(1, Ordering::Relaxed) < 3
  {
    let (at, mut module, mut name) = (record.ExceptionAddress as usize, HMODULE::default(), [0; 260]);
    let from = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let length = unsafe {
      let _ = GetModuleHandleExW(from, PCWSTR(at as _), &mut module);
      GetModuleFileNameW(Some(module), &mut name)
    } as usize;
    let said = format!(
      "{:x} at {}+{:x}, of {:x?}, on the thread {:?}\n{}\n",
      record.ExceptionCode.0,
      String::from_utf16_lossy(&name[..length]),
      at.wrapping_sub(module.0 as usize),
      &record.ExceptionInformation[..2],
      std::thread::current().name(),
      std::backtrace::Backtrace::force_capture(),
    );
    // Not by `eprintln`, which a test keeps to itself until it is over.
    let _ = std::io::stderr().write_all(said.as_bytes());
  }
  0
}

/// Ends the browser that has the folder, as a crash of it would.
pub fn kill_browser(folder: &Folder) {
  kill(folder, &format!("$_.ParentProcessId -eq {}", std::process::id()));
}

/// The one that draws for all its pages.
pub fn kill_gpu_process(folder: &Folder) {
  kill(folder, "$_.CommandLine -like '*--type=gpu-process*'");
}

/// All it has but itself: the pages', and what draws and loads for them.
pub fn kill_its_children(folder: &Folder) {
  kill(
    folder,
    "$_.CommandLine -like '*--type=*' -and $_.CommandLine -notlike '*crashpad*'",
  );
}

fn kill(folder: &Folder, which: &str) {
  let name = folder.0.file_name().unwrap().to_str().unwrap();
  let kill = format!(
    "$all = Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\"; \
     $all | Where-Object {{ $_.CommandLine -like '*{name}*' -and {which} }} | \
     ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force; 'ended' }}"
  );
  let said = std::process::Command::new("powershell")
    .args(["-NoProfile", "-Command", &kill])
    .output()
    .unwrap();
  let said = String::from_utf8_lossy(&said.stdout).into_owned();
  assert!(
    said.lines().count() > 0 && said.lines().all(|line| line.trim() == "ended"),
    "{said}"
  );
}

#[link(name = "ntdll")]
unsafe extern "system" {
  fn NtSuspendProcess(process: HANDLE) -> i32;
  fn NtResumeProcess(process: HANDLE) -> i32;
}

/// Has the processes a browser starts from here on stand still as they begin, until this is dropped: what is to be
/// shown in one never is.
pub struct Standstill {
  is_over: Arc<AtomicBool>,
  count: Arc<AtomicU32>,
  watch: Option<std::thread::JoinHandle<Vec<isize>>>,
  still: Vec<isize>,
}

impl Standstill {
  /// So many of them at most.
  pub fn of(folder: &Folder, most: usize) -> Self {
    let browser = browser_of(folder);
    let mut seen = children(browser);
    let is_over = Arc::new(AtomicBool::new(false));
    let count = Arc::new(AtomicU32::new(0));
    let (ends, counts) = (Arc::clone(&is_over), Arc::clone(&count));
    let watch = std::thread::spawn(move || {
      let mut still = Vec::new();
      while !ends.load(Ordering::Relaxed) && still.len() < most {
        for process in children(browser) {
          if !seen.contains(&process) && still.len() < most {
            seen.push(process);
            if let Ok(process) = unsafe { OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_TERMINATE, false, process) } {
              unsafe { NtSuspendProcess(process) };
              still.push(process.0 as isize);
              counts.fetch_add(1, Ordering::Relaxed);
            }
          }
        }
        std::thread::sleep(Duration::from_millis(1));
      }
      still
    });
    Self {
      is_over,
      count,
      watch: Some(watch),
      still: Vec::new(),
    }
  }

  /// Those that stand still go on so, and no other is stopped.
  pub fn no_more(&mut self) {
    self.is_over.store(true, Ordering::Relaxed);
    if let Some(watch) = self.watch.take() {
      self.still = watch.join().unwrap();
    }
  }

  /// Whether so many stand still by now.
  pub fn has(&self, count: u32) -> bool {
    self.count.load(Ordering::Relaxed) >= count
  }

  /// Ends those that stand still.
  pub fn end(&mut self) {
    self.no_more();
    for process in &self.still {
      let _ = unsafe { TerminateProcess(HANDLE(*process as _), 1) };
    }
  }
}

impl Drop for Standstill {
  fn drop(&mut self) {
    self.no_more();
    for process in self.still.drain(..) {
      let process = HANDLE(process as _);
      unsafe {
        NtResumeProcess(process);
        let _ = CloseHandle(process);
      }
    }
  }
}

/// The process that loads for all pages of a browser.
pub struct Loader(HANDLE);

impl Loader {
  pub fn of(folder: &Folder) -> Self {
    let process = one_of(folder, "$_.CommandLine -like '*network.mojom.NetworkService*'");
    Self(unsafe { OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_TERMINATE, false, process) }.unwrap())
  }

  /// What is loaded from here on waits for it.
  pub fn stands_still(&self) {
    unsafe { NtSuspendProcess(self.0) };
  }

  pub fn ends(self) {
    unsafe { TerminateProcess(self.0, 1) }.unwrap();
  }
}

impl Drop for Loader {
  fn drop(&mut self) {
    let _ = unsafe { CloseHandle(self.0) };
  }
}

/// The kinds of all the processes the browser that has the folder began.
pub fn processes(folder: &Folder) -> Vec<String> {
  let name = folder.0.file_name().unwrap().to_str().unwrap();
  let find = format!(
    "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | \
     Where-Object {{ $_.CommandLine -like '*{name}*' -and $_.CommandLine -match '--type=(\\S+)' }} | \
     ForEach-Object {{ $matches[1] }}"
  );
  let said = std::process::Command::new("powershell")
    .args(["-NoProfile", "-Command", &find])
    .output()
    .unwrap();
  let said = String::from_utf8_lossy(&said.stdout).into_owned();
  said.lines().map(|line| line.trim().to_owned()).collect()
}

fn browser_of(folder: &Folder) -> u32 {
  one_of(folder, &format!("$_.ParentProcessId -eq {}", std::process::id()))
}

fn one_of(folder: &Folder, which: &str) -> u32 {
  let name = folder.0.file_name().unwrap().to_str().unwrap();
  let find = format!(
    "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | \
     Where-Object {{ $_.CommandLine -like '*{name}*' -and {which} }} | ForEach-Object {{ $_.ProcessId }}"
  );
  let said = std::process::Command::new("powershell")
    .args(["-NoProfile", "-Command", &find])
    .output()
    .unwrap();
  let said = String::from_utf8_lossy(&said.stdout).into_owned();
  said.trim().parse().unwrap_or_else(|_| panic!("no one process: {said}"))
}

fn children(of: u32) -> Vec<u32> {
  let mut found = Vec::new();
  each_process(|one| {
    if one.th32ParentProcessID == of {
      found.push(one.th32ProcessID);
    }
  });
  found
}

fn each_process(mut told: impl FnMut(&PROCESSENTRY32W)) {
  unsafe {
    let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
    let mut one = PROCESSENTRY32W {
      dwSize: size_of::<PROCESSENTRY32W>() as u32,
      ..Default::default()
    };
    let mut more = Process32FirstW(all, &mut one);
    while more.is_ok() {
      told(&one);
      more = Process32NextW(all, &mut one);
    }
    let _ = CloseHandle(all);
  }
}

/// Whether a browser this program started has the window.
fn is_ours(window: HWND) -> bool {
  let mut process = 0;
  unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
  let mut is = false;
  each_process(|one| is |= one.th32ProcessID == process && one.th32ParentProcessID == std::process::id());
  is
}

/// The windows this program's browsers have on the screen, by where each is. Every page has one besides that is wholly
/// transparent.
pub fn drawn_by_the_system() -> Vec<(isize, RECT)> {
  unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
    unsafe {
      let mut class = [0; 64];
      let length = GetClassNameW(window, &mut class) as usize;
      let (mut at, mut alpha) = (RECT::default(), 255);
      let of = String::from_utf16_lossy(&class[..length]);
      if of.starts_with("Chrome_WidgetWin")
        && IsWindowVisible(window).as_bool()
        && !(GetLayeredWindowAttributes(window, None, Some(&mut alpha), None).is_ok() && alpha == 0)
        && GetWindowRect(window, &mut at).is_ok()
        && is_ours(window)
      {
        (*(found.0 as *mut Vec<(isize, RECT)>)).push((window.0 as isize, at));
      }
    }
    true.into()
  }
  let mut found = Vec::new();
  let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut found as isize)) };
  found
}
