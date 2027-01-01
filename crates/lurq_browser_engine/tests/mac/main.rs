//! The tests over real pages, on macOS: WebKit works on the main thread, which Rust's own runner of tests has.
#![cfg_attr(
  target_os = "macos",
  allow(clippy::duplicate_mod, reason = "each file of tests is a program elsewhere")
)]

#[cfg(target_os = "macos")]
#[path = "../data.rs"]
mod data;
#[cfg(target_os = "macos")]
#[path = "../fields.rs"]
mod fields;
#[cfg(target_os = "macos")]
#[path = "../hand.rs"]
mod hand;
#[cfg(target_os = "macos")]
mod harness;
#[cfg(target_os = "macos")]
#[path = "../journal.rs"]
mod journal;
#[cfg(target_os = "macos")]
#[path = "../life.rs"]
mod life;
#[cfg(target_os = "macos")]
#[path = "../lost.rs"]
mod lost;
#[cfg(target_os = "macos")]
mod own;
#[cfg(target_os = "macos")]
#[path = "../page.rs"]
mod page;
#[cfg(target_os = "macos")]
#[path = "../profile.rs"]
mod profile;
#[cfg(target_os = "macos")]
#[path = "../requests.rs"]
mod requests;
#[cfg(target_os = "macos")]
#[path = "../settle.rs"]
mod settle;
#[cfg(target_os = "macos")]
mod spoken;
#[cfg(target_os = "macos")]
#[path = "../wants.rs"]
mod wants;

#[cfg(target_os = "macos")]
fn main() {
  let given: Vec<String> = std::env::args().skip(1).collect();
  if let [what, of] = &given[..]
    && what == spoken::READS
  {
    return print!("{}", spoken::read_all(of.parse().unwrap(), 12));
  }
  harness::main(tests![
    own: [
      the_pointer_a_finger_and_a_pen_reach_the_page,
      a_script_gives_its_value_at_once,
      an_address_comes_to_the_page_as_it_was_given,
      an_agent_reads_every_frame_and_sees_all_of_the_page,
      a_page_that_hangs_on_a_press_is_told_of_and_gives_way_once_left,
    ],
    spoken: [a_page_is_told_in_the_window_that_shows_it],
    data: [
      cookies_are_read_set_and_removed_with_no_page_open,
      a_sites_storage_is_read_with_none_of_its_scripts,
      a_site_that_is_not_there_has_its_storage_and_is_not_asked,
      a_sign_in_is_taken_to_another_profile_and_browser,
      what_is_cleared_is_what_was_named,
      a_temporary_profile_lasts_as_long_as_the_browser,
    ],
    fields: [
      a_list_is_the_apps_to_draw,
      a_list_is_opened_as_the_browser_opens_it,
      a_picker_is_the_apps_to_draw,
      a_color_is_asked_for_by_a_button_too,
      a_field_in_a_frame_is_where_it_is_in_the_page,
      a_page_does_not_see_who_takes_its_lists,
    ],
    hand: [
      text_is_composed_and_the_page_says_where,
      a_menu_is_the_apps_and_its_commands_are_the_browsers,
      a_page_closes_with_its_menu_open,
      files_are_dropped_from_outside_and_an_element_within,
      copying_and_pasting_are_the_pages,
    ],
    journal: [
      a_page_is_written_down_from_its_first_word,
      a_frame_of_another_site_and_a_worker_are_heard,
      only_what_is_wanted_is_kept_and_a_request_that_failed_says_why,
    ],
    life: [
      a_page_that_crashed_is_loaded_again_and_answers_what_it_owed,
      a_form_is_not_sent_again_by_a_crash,
      a_form_is_not_sent_again_from_a_place_in_the_page_it_led_to,
      a_form_is_not_sent_again_by_a_crash_after_the_page_was_loaded_again,
      a_form_sent_in_a_frame_is_not_sent_again,
      a_page_that_crashes_too_often_waits_for_the_app,
      what_a_crashed_page_may_not_load_leaves_it_so,
      pages_outlive_the_browser,
      a_browser_killed_as_pages_are_made_ends_with_them_made,
      a_page_that_hangs_says_so,
      a_page_nobody_sees_any_more_is_hidden,
      a_page_sleeps_until_it_is_asked_or_seen,
      a_page_that_plays_does_not_sleep,
      no_more_pages_are_awake_unseen_than_may_be,
    ],
    lost: [
      a_page_that_just_fell_goes_where_it_is_told,
      a_slow_server_is_waited_for_and_asked_once,
      a_page_that_waits_for_its_server_goes_elsewhere_or_stops,
    ],
    page: [
      a_page_is_drawn_takes_input_and_is_driven,
      the_keys_edit_as_in_a_browser,
      a_page_follows_the_size_of_its_box,
      a_page_seen_again_is_drawn_as_it_is_now,
      a_page_that_fell_is_drawn_again,
      a_page_outlives_the_process_that_draws_it,
      a_page_has_the_background_and_the_frame_rate_it_is_given,
      the_least_change_is_seen_though_nothing_else_moves,
      an_animation_keeps_the_pace_of_the_display,
      a_press_is_seen_soon_at_every_size,
      a_frame_is_whole_and_stays_while_it_is_held,
      the_last_frame_comes_after_every_texture_was_held,
    ],
    profile: [
      what_is_kept_is_kept_apart,
      a_temporary_profile_is_shared_while_it_lasts_and_leaves_nothing,
      a_forgotten_profile_has_nothing_left_in_its_name,
      a_page_keeps_the_profile_it_is_in_after_that_was_forgotten,
      a_kept_profile_is_not_forgotten,
    ],
    requests: [
      a_navigation_is_refused_at_once_or_allowed_later,
      a_page_says_whether_a_person_sends_it_elsewhere,
      a_form_is_sent_again_only_where_the_app_says_so,
      a_permission_is_the_apps_each_time,
      a_download_goes_where_the_app_says_or_nowhere,
      a_window_a_page_asks_for_is_the_apps_to_open,
      a_page_is_as_its_options_say,
      a_page_closes_with_what_it_asked_unanswered,
      a_browser_falls_with_a_menu_open,
      a_browser_falls_with_a_dialog_open,
      a_browser_falls_as_a_site_asks_to_sign_in,
      a_browser_falls_with_a_right_a_window_and_a_file_wanted,
      a_file_no_one_answered_for_is_not_saved,
    ],
    settle: [
      a_page_settles_once_all_an_act_began_is_over,
      what_never_ends_does_not_keep_a_page_from_settling,
      a_page_that_does_not_settle_says_why,
    ],
    wants: [
      a_sign_in_in_a_window_tells_the_page_that_opened_it,
      a_window_that_comes_to_nothing_does_not_hold_the_page,
      a_dialog_is_the_apps_to_answer,
      files_are_chosen_by_the_app_in_a_frame_of_another_site_too,
      a_sign_in_of_http_is_given_or_refused,
      a_certificate_no_one_trusts_is_refused_unless_the_app_says_so,
      another_program_is_not_opened_unasked_and_a_full_screen_is_told,
    ],
    // Asked by the test and never answered, each of its pages works on until the program ends.
    life: [a_script_that_never_ends_holds_no_page],
  ]);
}

#[cfg(not(target_os = "macos"))]
fn main() {}
