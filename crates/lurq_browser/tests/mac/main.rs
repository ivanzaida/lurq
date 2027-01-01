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
#[path = "../loads.rs"]
mod loads;
#[cfg(target_os = "macos")]
#[path = "../made.rs"]
mod made;
#[cfg(target_os = "macos")]
#[path = "../over.rs"]
mod over;
#[cfg(target_os = "macos")]
#[path = "../person.rs"]
mod person;
#[cfg(target_os = "macos")]
#[path = "../secrets.rs"]
mod secrets;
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
      a_page_whose_clock_is_behind_tells_an_agent_no_more,
      an_agent_asks_to_go_on_in_a_page_that_was_taken_over,
      what_is_done_in_what_lurq_draws_over_a_page_is_done_there,
      a_cards_number_is_told_nowhere,
    ],
    driven: [
      why_a_tool_failed_is_told_apart,
      a_page_that_does_not_answer_is_told_apart,
      a_press_waits_for_the_apps_cursor,
    ],
    secrets: [
      what_a_person_writes_in_a_field_for_a_password_is_told_nowhere,
      a_code_is_as_secret_as_a_password_and_one_of_two_is_too,
      a_field_in_a_shadow_tree_and_one_in_a_frame_are_secret,
      no_picture_is_given_while_it_is_in_sight,
      what_the_agent_wrote_itself_it_reads,
      it_is_secret_in_the_next_document_and_at_another_site,
      a_page_that_tells_each_letter_does_not_tell_the_word,
      a_short_value_is_hidden_in_its_field_and_takes_nothing_from_the_page,
      a_code_in_boxes_is_one_secret,
      a_field_in_a_frame_of_another_site_is_secret,
      it_is_secret_where_a_page_runs_no_scripts_and_has_the_systems_pickers,
      a_document_written_anew_has_secrets_too,
      an_app_may_hide_nothing,
      a_value_the_page_brought_is_secret_too,
    ],
    loads: [
      an_agent_that_loads_a_page_again_sends_no_form,
      a_person_is_asked_whether_a_form_is_sent_again,
      an_agent_sends_no_form_again_before_its_answer_came,
      another_document_has_not_asked_to_be_closed,
      a_page_an_agent_closed_stays_so,
      an_agents_press_counts_as_a_persons,
    ],
    // The page that was left works on until the program ends.
    made: [a_page_left_for_a_script_that_never_ends_is_made_anew],
  ]);
}

#[cfg(not(target_os = "macos"))]
fn main() {}
