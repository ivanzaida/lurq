//! Runs tests where a system wants its main thread: the system has it, and the tests have another.

use std::{
  io::Write,
  panic::{AssertUnwindSafe, catch_unwind},
  sync::Mutex,
  time::{Duration, Instant},
};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSProcessInfo, NSString};

pub type Test = (&'static str, fn());

/// None is to take so long.
const LIMIT: Duration = Duration::from_secs(150);

#[macro_export]
macro_rules! tests {
  ($($of:ident: [$($name:ident),* $(,)?]),* $(,)?) => {
    &[$($((concat!(stringify!($of), "::", stringify!($name)), $of::$name as fn()),)*)*]
  };
}

/// By the names given, or all.
pub fn main(tests: &'static [Test]) {
  let given: Vec<String> = std::env::args().skip(1).collect();
  if given.iter().any(|given| given == "--list") {
    tests.iter().for_each(|(name, _)| println!("{name}: test"));
    return;
  }
  let is_exact = given.iter().any(|given| given == "--exact");
  let names: Vec<_> = given.into_iter().filter(|given| !given.starts_with('-')).collect();
  let is_wanted = move |of: &str| {
    let is = |name: &String| {
      if is_exact {
        of == name
      } else {
        of.contains(name.as_str())
      }
    };
    names.is_empty() || names.iter().any(is)
  };
  // By this name the system keeps what the pages do, and it goes with the program.
  let name = format!("lurq-tests-{}", std::process::id());
  NSProcessInfo::processInfo().setProcessName(&NSString::from_str(&name));
  std::thread::spawn(move || {
    let wanted: Vec<_> = tests.iter().filter(|(name, _)| is_wanted(name)).collect();
    let code = run(&wanted);
    let library = std::path::Path::new(&std::env::var("HOME").unwrap()).join("Library");
    for of in ["WebKit", "Caches", "HTTPStorages"] {
      let _ = std::fs::remove_dir_all(library.join(of).join(&name));
    }
    std::process::exit(code);
  });
  let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
  app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
  app.run();
}

fn run(tests: &[&Test]) -> i32 {
  static NOW: Mutex<Option<(&str, Instant)>> = Mutex::new(None);
  std::thread::spawn(|| {
    loop {
      std::thread::sleep(Duration::from_secs(1));
      if let Some((name, _)) = NOW.lock().unwrap().filter(|(_, from)| from.elapsed() > LIMIT) {
        println!("test {name} ... never ended");
        std::process::exit(101);
      }
    }
  });
  println!("running {} tests", tests.len());
  let (from, mut failed) = (Instant::now(), Vec::new());
  for (name, test) in tests {
    let from = Instant::now();
    *NOW.lock().unwrap() = Some((name, from));
    let is_done = catch_unwind(AssertUnwindSafe(test)).is_ok();
    let said = if is_done { "ok" } else { "FAILED" };
    println!("test {name} ... {said} ({:.2?})", from.elapsed());
    let _ = std::io::stdout().flush();
    if !is_done {
      failed.push(*name);
    }
  }
  NOW.lock().unwrap().take();
  let (passed, took) = (tests.len() - failed.len(), from.elapsed());
  println!("\n{passed} passed; {} failed; in {took:.2?}", failed.len());
  failed.iter().for_each(|name| println!("  {name}"));
  if failed.is_empty() { 0 } else { 101 }
}
