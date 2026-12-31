//! The tests over real pages, on macOS: WebKit works on the main thread, which Rust's own runner of tests has.
#![cfg_attr(
  target_os = "macos",
  allow(clippy::duplicate_mod, reason = "each file of tests is a program elsewhere")
)]

#[cfg(target_os = "macos")]
#[path = "../agent.rs"]
mod agent;
#[cfg(target_os = "macos")]
#[path = "../driven.rs"]
mod driven;
#[cfg(target_os = "macos")]
#[path = "../../../lurq_browser_engine/tests/mac/harness.rs"]
mod harness;
#[cfg(target_os = "macos")]
#[path = "../over.rs"]
mod over;
#[cfg(target_os = "macos")]
#[path = "../person.rs"]
mod person;
#[cfg(target_os = "macos")]
#[path = "../seen.rs"]
mod seen;
#[cfg(target_os = "macos")]
mod spoken;
#[cfg(target_os = "macos")]
#[path = "../view.rs"]
mod view;

#[cfg(target_os = "macos")]
fn main() {
  harness::main(tests![
    view: [
      text_is_composed_into_the_page_that_has_the_focus,
      the_menu_files_and_fingers_reach_the_page,
    ],
    seen: [
      a_page_knows_whether_it_is_seen,
      a_page_nobody_sees_is_held_awake,
    ],
    spoken: [
      a_page_is_told_of_in_the_window_that_shows_it,
    ],
    over: [
      a_list_is_lurqs,
      suggestions_are_lurqs_and_the_field_is_typed_in,
      a_date_a_time_and_a_color_are_lurqs,
      a_press_on_its_field_closes_what_is_open,
      a_dialog_is_lurqs_and_in_the_apps_language,
      a_page_that_waits_can_be_left,
      a_site_signs_a_person_in,
      a_right_is_asked_for_and_remembered,
      a_page_that_crashed_says_so_and_is_loaded_again,
      what_a_page_asks_leaves_the_keys_to_the_field_beside_it,
      a_list_nobody_pressed_leaves_the_keys_and_the_first_press,
      the_zoom_is_the_apps_to_read_and_change,
      that_a_page_does_not_answer_may_be_the_apps_to_say,
    ],
    agent: [
      an_act_is_answered_once_what_it_began_is_over,
      a_frame_of_another_site_is_reached_by_what_is_seen,
      a_page_is_read_by_its_parts_and_looked_at,
      a_desk_has_many_pages,
      a_dialog_is_told_of_and_answered,
      a_page_that_hangs_can_be_left,
      the_app_says_what_an_agent_may,
      a_person_comes_first,
      an_agent_works_in_a_page_nobody_sees,
    ],
    person: [
      an_app_knows_that_a_person_is_in_a_page,
      a_page_taken_over_is_read_by_nobody,
      what_a_page_logged_while_it_was_a_persons_is_kept_from_an_agent,
    ],
    driven: [
      why_a_tool_failed_is_told_apart,
      a_page_that_does_not_answer_is_told_apart,
      a_press_waits_for_the_apps_cursor,
    ],
  ]);
}

#[cfg(not(target_os = "macos"))]
fn main() {}
