//! FLTK widget tests that must run on the process **main thread** (T0089).
//!
//! On macOS, FLTK's first `Fl::lock()` opens the display through AppKit,
//! which aborts the whole process when that happens off the main thread
//! (`nextEventMatchingMask should only be called from the Main Thread!`).
//! libtest runs every test on a worker thread, so these checks live in the
//! library (`main_thread_checks` modules) and this `harness = false` binary
//! runs them one after another from `main()`.
//!
//! It mimics libtest's command line where it matters, so `cargo test` keeps
//! working across all binaries: positional filters (substring, or exact with
//! `--exact`), `--skip <pattern>`, `--list`, and libtest-style output. Other
//! flags are accepted and ignored.
//!
//! Display: macOS and Windows always have one. On Linux the checks need
//! `DISPLAY`/`WAYLAND_DISPLAY` (CI runs them under `xvfb-run`); without one
//! they are skipped with a note, unless `FERRISPAD_REQUIRE_UI_TESTS=1`, which
//! turns a missing display into a failure.

mod support;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::ExitCode;

use ferris_pad::app::controllers::file::main_thread_checks as file;
use ferris_pad::app::controllers::highlight::main_thread_checks as highlight;
use ferris_pad::app::controllers::session::main_thread_checks as session;
use ferris_pad::app::controllers::tabs::main_thread_checks as tabs;
use ferris_pad::app::domain::document::main_thread_checks as document;
use ferris_pad::ui::dialogs::main_thread_checks as dialogs;
use ferris_pad::ui::dialogs::plugin_config::main_thread_checks as plugin_config;
use ferris_pad::ui::main_window::main_thread_checks as main_window;
use ferris_pad::ui::menu::main_thread_checks as menu;
use ferris_pad::ui::scrollbar::main_thread_checks as scrollbar;
use ferris_pad::ui::split_panel::main_thread_checks as split_panel;
use ferris_pad::ui::status_bar::main_thread_checks as status_bar;
use ferris_pad::ui::tab_bar::main_thread_checks as tab_bar;
use ferris_pad::ui::tree_panel::main_thread_checks as tree_panel;
use support::{replace_all, undo_redo};

const CHECKS: &[(&str, fn())] = &[
    (
        "undo_goes_back_over_replace_all",
        replace_all::undo_goes_back_over_replace_all,
    ),
    (
        "replace_all_joins_no_other_step",
        replace_all::replace_all_joins_no_other_step,
    ),
    (
        "a_whole_new_text_is_one_undo_step",
        replace_all::a_whole_new_text_is_one_undo_step,
    ),
    (
        "a_text_over_the_limit_is_refused",
        replace_all::a_text_over_the_limit_is_refused,
    ),
    (
        "a_change_over_the_undo_limit_is_not_kept",
        replace_all::a_change_over_the_undo_limit_is_not_kept,
    ),
    (
        "a_plugin_message_does_not_hide_the_notice",
        replace_all::a_plugin_message_does_not_hide_the_notice,
    ),
    ("popup_is_top_level", dialogs::popup_is_top_level),
    (
        "popup_wraps_a_word_longer_than_its_width",
        dialogs::popup_wraps_a_word_longer_than_its_width,
    ),
    (
        "tree_node_labels_are_literal",
        tree_panel::tree_node_labels_are_literal,
    ),
    (
        "tree_context_menu_items_are_literal",
        tree_panel::tree_context_menu_items_are_literal,
    ),
    (
        "choice_options_are_literal",
        plugin_config::choice_options_are_literal,
    ),
    (
        "live_resize_relayouts_without_the_main_loop",
        main_window::live_resize_relayouts_without_the_main_loop,
    ),
    (
        "live_resize_start_page_switches_columns",
        main_window::live_resize_start_page_switches_columns,
    ),
    (
        "min_window_editor_size_fits_the_bars",
        main_window::min_window_editor_size_fits_the_bars,
    ),
    (
        "startup_keeps_the_saved_size",
        main_window::startup_keeps_the_saved_size,
    ),
    (
        "startup_does_not_creep_launch_after_launch",
        main_window::startup_does_not_creep_launch_after_launch,
    ),
    (
        "diff_tab_keeps_the_window_height",
        main_window::diff_tab_keeps_the_window_height,
    ),
    (
        "parked_diff_tab_leaves_the_editor_minimum",
        main_window::parked_diff_tab_leaves_the_editor_minimum,
    ),
    (
        "min_window_fits_the_menu_bar",
        main_window::min_window_fits_the_menu_bar,
    ),
    (
        "tabs_off_dirty_file_new_keeps_the_text",
        file::tabs_off_dirty_file_new_keeps_the_text,
    ),
    (
        "tabs_off_dirty_open_keeps_the_text",
        file::tabs_off_dirty_open_keeps_the_text,
    ),
    (
        "tabs_off_dirty_cli_new_file_keeps_the_text",
        file::tabs_off_dirty_cli_new_file_keeps_the_text,
    ),
    (
        "tabs_off_clean_document_is_replaced_at_once",
        file::tabs_off_clean_document_is_replaced_at_once,
    ),
    (
        "tabs_off_dirty_file_open_asks_before_the_dialog",
        file::tabs_off_dirty_file_open_asks_before_the_dialog,
    ),
    (
        "tabs_off_dirty_new_after_consent_empties_it",
        file::tabs_off_dirty_new_after_consent_empties_it,
    ),
    (
        "tabs_on_dirty_file_new_adds_a_tab",
        file::tabs_on_dirty_file_new_adds_a_tab,
    ),
    (
        "a_file_with_a_nul_byte_loads_whole",
        file::a_file_with_a_nul_byte_loads_whole,
    ),
    (
        "reloading_a_nul_file_loads_whole",
        file::reloading_a_nul_file_loads_whole,
    ),
    (
        "a_nul_tail_or_chunk_saves_its_nul_bytes",
        file::a_nul_tail_or_chunk_saves_its_nul_bytes,
    ),
    (
        "tabs_off_new_after_a_nul_file_can_be_saved",
        file::tabs_off_new_after_a_nul_file_can_be_saved,
    ),
    (
        "editing_a_nul_file_saves_its_nul_bytes",
        file::editing_a_nul_file_saves_its_nul_bytes,
    ),
    (
        "a_nul_file_with_a_real_replacement_character_round_trips",
        file::a_nul_file_with_a_real_replacement_character_round_trips,
    ),
    (
        "a_nul_file_with_both_placeholders_is_never_saved",
        file::a_nul_file_with_both_placeholders_is_never_saved,
    ),
    (
        "save_as_writes_the_nul_bytes_back",
        file::save_as_writes_the_nul_bytes_back,
    ),
    (
        "save_as_never_asks_for_a_path_without_a_safe_placeholder",
        file::save_as_never_asks_for_a_path_without_a_safe_placeholder,
    ),
    (
        "a_large_nul_file_streams_whole_and_saves_its_nul_bytes",
        file::a_large_nul_file_streams_whole_and_saves_its_nul_bytes,
    ),
    (
        "restoring_a_nul_file_loads_whole",
        session::restoring_a_nul_file_loads_whole,
    ),
    (
        "restoring_unsaved_nul_edits_keeps_the_nul_bytes",
        session::restoring_unsaved_nul_edits_keeps_the_nul_bytes,
    ),
    (
        "restoring_unsaved_edits_of_an_unsafe_nul_file_stays_refused",
        session::restoring_unsaved_edits_of_an_unsafe_nul_file_stays_refused,
    ),
    (
        "a_bom_file_opens_without_the_bom_in_the_buffer",
        file::a_bom_file_opens_without_the_bom_in_the_buffer,
    ),
    (
        "typing_at_the_start_of_a_bom_file_saves_after_the_bom",
        file::typing_at_the_start_of_a_bom_file_saves_after_the_bom,
    ),
    ("save_as_keeps_the_bom", file::save_as_keeps_the_bom),
    (
        "the_preview_and_lint_after_a_save_get_no_bom",
        file::the_preview_and_lint_after_a_save_get_no_bom,
    ),
    ("a_new_document_has_no_bom", file::a_new_document_has_no_bom),
    ("bom_edge_files_round_trip", file::bom_edge_files_round_trip),
    (
        "reloading_a_bom_file_follows_the_disk",
        file::reloading_a_bom_file_follows_the_disk,
    ),
    (
        "the_reporters_bom_nul_file_round_trips",
        file::the_reporters_bom_nul_file_round_trips,
    ),
    (
        "a_bom_tail_or_chunk_saves_with_the_bom_in_place",
        file::a_bom_tail_or_chunk_saves_with_the_bom_in_place,
    ),
    (
        "a_large_bom_file_streams_without_the_bom",
        file::a_large_bom_file_streams_without_the_bom,
    ),
    (
        "a_utf16_bom_file_is_not_taken_for_utf8",
        file::a_utf16_bom_file_is_not_taken_for_utf8,
    ),
    (
        "a_character_split_by_a_block_boundary_loads_whole",
        file::a_character_split_by_a_block_boundary_loads_whole,
    ),
    (
        "an_unedited_streamed_file_saves_byte_identical",
        file::an_unedited_streamed_file_saves_byte_identical,
    ),
    (
        "invalid_bytes_at_a_block_boundary_load_as_today",
        file::invalid_bytes_at_a_block_boundary_load_as_today,
    ),
    (
        "not_utf8_a_streamed_file_is_not_saved_silently",
        file::not_utf8_a_streamed_file_is_not_saved_silently,
    ),
    (
        "not_utf8_a_streamed_file_with_nul_bytes_keeps_them",
        file::not_utf8_a_streamed_file_with_nul_bytes_keeps_them,
    ),
    (
        "not_utf8_a_streamed_file_with_a_bom_keeps_it",
        file::not_utf8_a_streamed_file_with_a_bom_keeps_it,
    ),
    (
        "not_utf8_a_sequence_cut_by_a_block_counts",
        file::not_utf8_a_sequence_cut_by_a_block_counts,
    ),
    (
        "not_utf8_a_real_replacement_character_is_not_asked_about",
        file::not_utf8_a_real_replacement_character_is_not_asked_about,
    ),
    (
        "not_utf8_save_as_asks_first",
        file::not_utf8_save_as_asks_first,
    ),
    (
        "not_utf8_a_failed_save_keeps_the_mark",
        file::not_utf8_a_failed_save_keeps_the_mark,
    ),
    (
        "not_utf8_nothing_left_to_replace_is_not_asked_about",
        file::not_utf8_nothing_left_to_replace_is_not_asked_about,
    ),
    (
        "a_crlf_tail_or_chunk_keeps_its_line_endings",
        file::a_crlf_tail_or_chunk_keeps_its_line_endings,
    ),
    (
        "line_ending_conversion_round_trips_on_disk",
        file::line_ending_conversion_round_trips_on_disk,
    ),
    (
        "encoding_a_small_file_not_utf8_opens_marked",
        file::encoding_a_small_file_not_utf8_opens_marked,
    ),
    (
        "encoding_a_windows_1252_file_reopened_saves_back_byte_for_byte",
        file::encoding_a_windows_1252_file_reopened_saves_back_byte_for_byte,
    ),
    (
        "encoding_a_utf16_file_opens_as_text_and_saves_back",
        file::encoding_a_utf16_file_opens_as_text_and_saves_back,
    ),
    (
        "encoding_a_streamed_utf16_file_opens_as_text",
        file::encoding_a_streamed_utf16_file_opens_as_text,
    ),
    (
        "encoding_utf8_saved_with_a_bom_gains_three_bytes",
        file::encoding_utf8_saved_with_a_bom_gains_three_bytes,
    ),
    (
        "encoding_each_save_encoding_round_trips_on_disk",
        file::encoding_each_save_encoding_round_trips_on_disk,
    ),
    (
        "encoding_a_character_the_target_cannot_hold_refuses_the_save",
        file::encoding_a_character_the_target_cannot_hold_refuses_the_save,
    ),
    (
        "encoding_reopen_asks_first_and_refuses_a_part",
        file::encoding_reopen_asks_first_and_refuses_a_part,
    ),
    (
        "encoding_more_text_than_the_editable_limit_is_refused",
        file::encoding_more_text_than_the_editable_limit_is_refused,
    ),
    (
        "encoding_a_reload_over_the_limit_is_told_once_per_change",
        file::encoding_a_reload_over_the_limit_is_told_once_per_change,
    ),
    (
        "reload_of_a_whole_file_over_the_limit_keeps_the_tab",
        file::reload_of_a_whole_file_over_the_limit_keeps_the_tab,
    ),
    (
        "reload_of_a_whole_large_file_reads_it_as_open_does",
        file::reload_of_a_whole_large_file_reads_it_as_open_does,
    ),
    (
        "a_failed_reload_of_a_whole_file_is_reported_once",
        file::a_failed_reload_of_a_whole_file_is_reported_once,
    ),
    (
        "a_save_after_a_failed_reload_asks",
        file::a_save_after_a_failed_reload_asks,
    ),
    (
        "a_save_asks_before_it_replaces_an_unseen_change",
        file::a_save_asks_before_it_replaces_an_unseen_change,
    ),
    (
        "a_cancelled_save_is_not_asked_about_again_at_the_focus",
        file::a_cancelled_save_is_not_asked_about_again_at_the_focus,
    ),
    (
        "a_save_as_onto_a_file_that_exists_asks_once",
        file::a_save_as_onto_a_file_that_exists_asks_once,
    ),
    (
        "a_save_as_in_ferrispads_own_chooser_asks",
        file::a_save_as_in_ferrispads_own_chooser_asks,
    ),
    (
        "a_save_as_onto_its_own_changed_file_asks",
        file::a_save_as_onto_its_own_changed_file_asks,
    ),
    #[cfg(unix)]
    (
        "a_save_as_through_a_link_to_its_own_changed_file_asks",
        file::a_save_as_through_a_link_to_its_own_changed_file_asks,
    ),
    #[cfg(unix)]
    (
        "a_save_cut_short_keeps_the_text_and_asks_nothing",
        file::a_save_cut_short_keeps_the_text_and_asks_nothing,
    ),
    #[cfg(unix)]
    (
        "a_part_save_cut_short_keeps_the_text",
        file::a_part_save_cut_short_keeps_the_text,
    ),
    #[cfg(unix)]
    (
        "a_save_anyway_that_wrote_nothing_asks_again",
        file::a_save_anyway_that_wrote_nothing_asks_again,
    ),
    (
        "a_new_document_knows_no_file",
        file::a_new_document_knows_no_file,
    ),
    (
        "restored_tabs_notice_a_change",
        session::restored_tabs_notice_a_change,
    ),
    (
        "an_ordinary_save_asks_nothing",
        file::an_ordinary_save_asks_nothing,
    ),
    (
        "restored_edits_ask_before_they_replace_a_change",
        session::restored_edits_ask_before_they_replace_a_change,
    ),
    #[cfg(unix)]
    (
        "a_folder_unreadable_for_a_moment_does_not_lose_the_file",
        file::a_folder_unreadable_for_a_moment_does_not_lose_the_file,
    ),
    #[cfg(unix)]
    ("a_save_never_opens_a_fifo", file::a_save_never_opens_a_fifo),
    (
        "a_save_after_a_failed_reload_asks_only_when_it_would_replace",
        file::a_save_after_a_failed_reload_asks_only_when_it_would_replace,
    ),
    (
        "closing_a_tab_with_unread_edits_can_discard_them",
        session::closing_a_tab_with_unread_edits_can_discard_them,
    ),
    (
        "closed_files_leave_the_session_when_an_empty_tab_is_left",
        session::closed_files_leave_the_session_when_an_empty_tab_is_left,
    ),
    (
        "unread_edits_are_discarded_only_while_they_are_unreadable",
        session::unread_edits_are_discarded_only_while_they_are_unreadable,
    ),
    (
        "an_opened_file_does_not_replace_the_tab_of_unread_edits",
        file::an_opened_file_does_not_replace_the_tab_of_unread_edits,
    ),
    (
        "an_entry_whose_temp_file_is_gone_restores_once",
        session::an_entry_whose_temp_file_is_gone_restores_once,
    ),
    (
        "unreadable_unsaved_edits_are_kept_and_announced",
        session::unreadable_unsaved_edits_are_kept_and_announced,
    ),
    (
        "session_identity_a_closed_part_stays_closed",
        session::session_identity_a_closed_part_stays_closed,
    ),
    (
        "session_identity_an_undone_edit_does_not_multiply_its_tab",
        session::session_identity_an_undone_edit_does_not_multiply_its_tab,
    ),
    (
        "session_identity_a_renamed_part_replaces_its_entry",
        session::session_identity_a_renamed_part_replaces_its_entry,
    ),
    (
        "session_identity_an_unread_long_range_opens_once",
        session::session_identity_an_unread_long_range_opens_once,
    ),
    (
        "session_identity_two_started_together_keep_both_edits",
        session::session_identity_two_started_together_keep_both_edits,
    ),
    (
        "session_identity_a_failed_save_keeps_the_restored_edits",
        session::session_identity_a_failed_save_keeps_the_restored_edits,
    ),
    #[cfg(unix)]
    (
        "session_identity_a_save_cut_short_keeps_the_session",
        session::session_identity_a_save_cut_short_keeps_the_session,
    ),
    #[cfg(unix)]
    (
        "session_identity_a_running_instances_part_is_not_taken",
        session::session_identity_a_running_instances_part_is_not_taken,
    ),
    (
        "session_identity_edits_not_restored_are_not_taken",
        session::session_identity_edits_not_restored_are_not_taken,
    ),
    (
        "session_identity_an_unread_part_opens_next_to_the_whole_file",
        session::session_identity_an_unread_part_opens_next_to_the_whole_file,
    ),
    (
        "session_identity_a_part_whose_edits_are_gone_keeps_its_tab",
        session::session_identity_a_part_whose_edits_are_gone_keeps_its_tab,
    ),
    (
        "session_identity_discarding_a_parts_edits_keeps_the_whole_file",
        session::session_identity_discarding_a_parts_edits_keeps_the_whole_file,
    ),
    (
        "encoding_a_restored_windows_1252_tab_saves_in_windows_1252",
        session::encoding_a_restored_windows_1252_tab_saves_in_windows_1252,
    ),
    (
        "reading_order_comes_back_with_each_tab",
        session::reading_order_comes_back_with_each_tab,
    ),
    (
        "reading_order_does_not_pass_to_a_new_document",
        file::reading_order_does_not_pass_to_a_new_document,
    ),
    (
        "encoding_a_restore_over_the_limit_keeps_the_edits_apart",
        session::encoding_a_restore_over_the_limit_keeps_the_edits_apart,
    ),
    (
        "open_lines_past_the_end_is_refused_with_the_line_count",
        file::open_lines_past_the_end_is_refused_with_the_line_count,
    ),
    (
        "open_lines_of_no_range_is_refused",
        file::open_lines_of_no_range_is_refused,
    ),
    (
        "open_lines_partly_past_the_end_names_the_last_line",
        file::open_lines_partly_past_the_end_names_the_last_line,
    ),
    (
        "reload_of_lines_past_the_end_names_only_lines_that_exist",
        file::reload_of_lines_past_the_end_names_only_lines_that_exist,
    ),
    #[cfg(unix)]
    (
        "save_as_of_a_part_over_a_file_it_cannot_compare_says_so",
        file::save_as_of_a_part_over_a_file_it_cannot_compare_says_so,
    ),
    (
        "a_chunk_after_a_byte_that_is_not_utf8_opens",
        file::a_chunk_after_a_byte_that_is_not_utf8_opens,
    ),
    (
        "a_chunk_with_a_byte_that_is_not_utf8_is_refused",
        file::a_chunk_with_a_byte_that_is_not_utf8_is_refused,
    ),
    (
        "partial_save_a_tail_keeps_lines_appended_after_the_open",
        file::partial_save_a_tail_keeps_lines_appended_after_the_open,
    ),
    (
        "partial_save_a_tail_of_a_rotated_file_writes_nothing",
        file::partial_save_a_tail_of_a_rotated_file_writes_nothing,
    ),
    (
        "partial_save_a_tail_of_a_truncated_file_writes_nothing",
        file::partial_save_a_tail_of_a_truncated_file_writes_nothing,
    ),
    (
        "partial_save_a_chunk_after_a_line_inserted_before_it_writes_nothing",
        file::partial_save_a_chunk_after_a_line_inserted_before_it_writes_nothing,
    ),
    (
        "partial_save_a_chunk_whose_own_bytes_changed_writes_nothing",
        file::partial_save_a_chunk_whose_own_bytes_changed_writes_nothing,
    ),
    (
        "partial_save_a_chunk_with_bytes_changed_after_it_saves_the_edit",
        file::partial_save_a_chunk_with_bytes_changed_after_it_saves_the_edit,
    ),
    (
        "partial_save_a_viewer_page_after_a_line_inserted_before_it_writes_nothing",
        file::partial_save_a_viewer_page_after_a_line_inserted_before_it_writes_nothing,
    ),
    (
        "partial_save_a_part_saved_twice_keeps_its_range",
        file::partial_save_a_part_saved_twice_keeps_its_range,
    ),
    (
        "partial_save_a_part_saved_as_another_file_is_that_whole_file",
        file::partial_save_a_part_saved_as_another_file_is_that_whole_file,
    ),
    (
        "partial_save_after_the_file_was_deleted_writes_nothing",
        file::partial_save_after_the_file_was_deleted_writes_nothing,
    ),
    (
        "partial_save_a_changed_part_is_noticed_on_focus",
        file::partial_save_a_changed_part_is_noticed_on_focus,
    ),
    (
        "whole_file_opens_next_to_its_part",
        file::whole_file_opens_next_to_its_part,
    ),
    (
        "whole_file_save_asks_after_its_part_was_saved",
        file::whole_file_save_asks_after_its_part_was_saved,
    ),
    (
        "a_part_opened_twice_is_one_tab",
        file::a_part_opened_twice_is_one_tab,
    ),
    (
        "partial_save_save_as_of_a_part_suggests_a_name_of_its_own",
        file::partial_save_save_as_of_a_part_suggests_a_name_of_its_own,
    ),
    (
        "partial_save_save_as_of_a_part_over_its_own_file_writes_nothing",
        file::partial_save_save_as_of_a_part_over_its_own_file_writes_nothing,
    ),
    (
        "partial_save_a_failed_reload_is_reported_once",
        file::partial_save_a_failed_reload_is_reported_once,
    ),
    (
        "partial_save_an_edited_part_is_asked_about_only_when_its_bytes_changed",
        file::partial_save_an_edited_part_is_asked_about_only_when_its_bytes_changed,
    ),
    (
        "partial_save_a_reloaded_part_keeps_a_bom_only_at_byte_0",
        file::partial_save_a_reloaded_part_keeps_a_bom_only_at_byte_0,
    ),
    (
        "partial_save_an_unedited_part_of_a_grown_file_is_reported",
        file::partial_save_an_unedited_part_of_a_grown_file_is_reported,
    ),
    (
        "partial_save_reload_reopens_the_same_part",
        file::partial_save_reload_reopens_the_same_part,
    ),
    (
        "restored_part_with_edits_saves_in_place",
        file::restored_part_with_edits_saves_in_place,
    ),
    (
        "restored_part_with_its_edit_undone_is_unedited",
        file::restored_part_with_its_edit_undone_is_unedited,
    ),
    (
        "restored_part_after_lines_appended_keeps_them",
        file::restored_part_after_lines_appended_keeps_them,
    ),
    (
        "restored_part_after_a_line_inserted_before_it_writes_nothing",
        file::restored_part_after_a_line_inserted_before_it_writes_nothing,
    ),
    (
        "restored_part_of_a_deleted_file_keeps_its_edits",
        file::restored_part_of_a_deleted_file_keeps_its_edits,
    ),
    (
        "restored_part_from_an_old_session_is_never_bound_to_the_file",
        file::restored_part_from_an_old_session_is_never_bound_to_the_file,
    ),
    (
        "restored_part_from_an_old_session_clean_opens_whole",
        file::restored_part_from_an_old_session_clean_opens_whole,
    ),
    (
        "restored_part_clean_reopens_as_reload_does",
        file::restored_part_clean_reopens_as_reload_does,
    ),
    (
        "restored_part_saved_as_another_file_is_that_file",
        file::restored_part_saved_as_another_file_is_that_file,
    ),
    (
        "restored_file_with_edits_it_cannot_be_bound_to_comes_back_untitled",
        file::restored_file_with_edits_it_cannot_be_bound_to_comes_back_untitled,
    ),
    (
        "restored_file_without_edits_it_cannot_be_bound_to_is_skipped",
        file::restored_file_without_edits_it_cannot_be_bound_to_is_skipped,
    ),
    (
        "restored_part_clean_over_the_limit_is_skipped",
        file::restored_part_clean_over_the_limit_is_skipped,
    ),
    (
        "restored_part_reload_over_the_limit_keeps_the_tab",
        file::restored_part_reload_over_the_limit_keeps_the_tab,
    ),
    (
        "restored_part_recorded_over_the_limit_is_never_bound_to_the_file",
        file::restored_part_recorded_over_the_limit_is_never_bound_to_the_file,
    ),
    (
        "restored_part_recorded_at_exactly_the_limit_stays_the_part",
        file::restored_part_recorded_at_exactly_the_limit_stays_the_part,
    ),
    (
        "a_restored_bom_file_saves_its_bom_once",
        session::a_restored_bom_file_saves_its_bom_once,
    ),
    (
        "a_bom_file_restored_without_a_copy_takes_the_bom_from_the_file",
        session::a_bom_file_restored_without_a_copy_takes_the_bom_from_the_file,
    ),
    (
        "an_old_bom_temp_copy_restores_as_a_bom",
        session::an_old_bom_temp_copy_restores_as_a_bom,
    ),
    (
        "the_bom_travels_with_the_copy_when_the_file_changed",
        session::the_bom_travels_with_the_copy_when_the_file_changed,
    ),
    (
        "an_unsafe_bom_file_keeps_its_bom_across_a_restart",
        session::an_unsafe_bom_file_keeps_its_bom_across_a_restart,
    ),
    (
        "a_streamed_file_not_utf8_comes_back_with_its_mark",
        session::a_streamed_file_not_utf8_comes_back_with_its_mark,
    ),
    (
        "child_index_invariant_matches_bundled_fltk",
        scrollbar::child_index_invariant_matches_bundled_fltk,
    ),
    (
        "long_line_clear_annotations_follows_the_plan",
        highlight::long_line_clear_annotations_follows_the_plan,
    ),
    (
        "dirty_flip_is_reported_once",
        document::dirty_flip_is_reported_once,
    ),
    (
        "load_text_keeps_nothing_of_the_old_text",
        document::load_text_keeps_nothing_of_the_old_text,
    ),
    (
        "line_ending_follows_every_edit",
        document::line_ending_follows_every_edit,
    ),
    (
        "line_ending_conversion_is_one_undo_step",
        document::line_ending_conversion_is_one_undo_step,
    ),
    (
        "untitled_first_new_after_startup_is_untitled",
        tabs::untitled_first_new_after_startup_is_untitled,
    ),
    (
        "untitled_reuses_lowest_free_number",
        tabs::untitled_reuses_lowest_free_number,
    ),
    (
        "untitled_saved_doc_frees_its_number",
        tabs::untitled_saved_doc_frees_its_number,
    ),
    (
        "tab_label_follows_paths_and_closes",
        tabs::tab_label_follows_paths_and_closes,
    ),
    (
        "untitled_full_restore_numbers_from_one",
        session::untitled_full_restore_numbers_from_one,
    ),
    (
        "restore_keeps_the_active_document",
        session::restore_keeps_the_active_document,
    ),
    (
        "a_restored_cursor_fits_the_text",
        session::a_restored_cursor_fits_the_text,
    ),
    (
        "save_keeps_the_active_document",
        session::save_keeps_the_active_document,
    ),
    (
        "menu_width_cache_measures_only_on_change",
        menu::menu_width_cache_measures_only_on_change,
    ),
    (
        "start_page_minimum_fits_the_work_area",
        main_window::start_page_minimum_fits_the_work_area,
    ),
    (
        "recent_files_open_recent_sits_under_open",
        menu::recent_files_open_recent_sits_under_open,
    ),
    (
        "recent_files_open_recent_labels_are_whole",
        menu::recent_files_open_recent_labels_are_whole,
    ),
    (
        "plugin_named_general_keeps_builtin_menu",
        menu::plugin_named_general_keeps_builtin_menu,
    ),
    (
        "tree_expanders_read_on_every_theme",
        tree_panel::tree_expanders_read_on_every_theme,
    ),
    (
        "split_view_selection_reads_on_every_theme",
        split_panel::split_view_selection_reads_on_every_theme,
    ),
    (
        "tab_bar_accepts_the_pointer",
        tab_bar::tab_bar_accepts_the_pointer,
    ),
    (
        "move_to_group_has_one_item_per_group",
        tab_bar::move_to_group_has_one_item_per_group,
    ),
    (
        "status_bar_position_column_counts_characters",
        status_bar::status_bar_position_column_counts_characters,
    ),
    (
        "status_bar_position_selection_counts_characters",
        status_bar::status_bar_position_selection_counts_characters,
    ),
    (
        "status_bar_position_huge_selection_is_capped_and_the_column_is_exact",
        status_bar::status_bar_position_huge_selection_is_capped_and_the_column_is_exact,
    ),
    (
        "status_bar_position_follows_the_text",
        status_bar::status_bar_position_follows_the_text,
    ),
    (
        "status_bar_position_is_not_counted_again",
        status_bar::status_bar_position_is_not_counted_again,
    ),
    (
        "redo_after_undo_and_typing_does_nothing",
        undo_redo::redo_after_undo_and_typing_does_nothing,
    ),
    (
        "typing_after_undo_or_redo_is_a_step_of_its_own",
        undo_redo::typing_after_undo_or_redo_is_a_step_of_its_own,
    ),
    (
        "undo_and_redo_give_back_every_text",
        undo_redo::undo_and_redo_give_back_every_text,
    ),
];

/// libtest flags that take a value (so the value is not read as a filter).
const FLAGS_WITH_VALUE: &[&str] = &[
    "--skip",
    "--test-threads",
    "--format",
    "--color",
    "--logfile",
    "--shuffle-seed",
    "-Z",
];

#[derive(Default)]
struct Args {
    filters: Vec<String>,
    skips: Vec<String>,
    exact: bool,
    list: bool,
    /// libtest's `--ignored`: run only `#[ignore]`d tests. None of these
    /// checks is ignored, so it selects nothing.
    ignored_only: bool,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Args {
    let mut parsed = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--exact" => parsed.exact = true,
            "--list" => parsed.list = true,
            "--ignored" => parsed.ignored_only = true,
            "--skip" => parsed.skips.extend(args.next()),
            flag if flag.starts_with("--skip=") => {
                parsed.skips.push(flag["--skip=".len()..].to_string());
            }
            flag if FLAGS_WITH_VALUE.contains(&flag) => {
                args.next();
            }
            // Everything else is ignored, including the other `--flag=value`
            // forms and `--include-ignored` (which runs everything, as here).
            flag if flag.starts_with('-') => {}
            filter => parsed.filters.push(filter.to_string()),
        }
    }
    parsed
}

fn matches(name: &str, pattern: &str, exact: bool) -> bool {
    if exact {
        name == pattern
    } else {
        name.contains(pattern)
    }
}

fn selected(name: &str, args: &Args) -> bool {
    !args.ignored_only
        && (args.filters.is_empty() || args.filters.iter().any(|f| matches(name, f, args.exact)))
        && !args.skips.iter().any(|s| matches(name, s, args.exact))
}

fn display_available() -> bool {
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        return true;
    }
    let has_display = ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|var| std::env::var_os(var).is_some_and(|v| !v.is_empty()));
    if !has_display {
        assert!(
            std::env::var("FERRISPAD_REQUIRE_UI_TESTS").as_deref() != Ok("1"),
            "UI tests required but no display (set DISPLAY, e.g. run under xvfb-run)"
        );
        eprintln!("skipping FLTK main-thread checks: no DISPLAY or WAYLAND_DISPLAY");
    } else if std::env::var("FERRISPAD_REQUIRE_UI_TESTS").as_deref() == Ok("1") {
        // T0122: under the gates and CI, the checks run on the private X
        // display they were given, never on the user's screen.
        let _ = fltk::app::screen_size();
        support::ui_layout::assert_private_display_when_required("FLTK main-thread checks");
    }
    has_display
}

fn main() -> ExitCode {
    let args = parse_args(std::env::args().skip(1));
    let chosen: Vec<_> = CHECKS
        .iter()
        .filter(|(name, _)| selected(name, &args))
        .collect();

    if args.list {
        for (name, _) in &chosen {
            println!("{name}: test");
        }
        return ExitCode::SUCCESS;
    }

    let filtered_out = CHECKS.len() - chosen.len();
    if !chosen.is_empty() && !display_available() {
        println!(
            "\nrunning {n} tests\n\ntest result: ok. 0 passed; 0 failed; {n} ignored; 0 measured; {filtered_out} filtered out\n",
            n = chosen.len()
        );
        return ExitCode::SUCCESS;
    }

    println!("\nrunning {} tests", chosen.len());
    let mut failed = Vec::new();
    for (name, check) in &chosen {
        let ok = catch_unwind(AssertUnwindSafe(check)).is_ok();
        println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
        if !ok {
            failed.push(*name);
        }
    }
    if !failed.is_empty() {
        println!("\nfailures:");
        for name in &failed {
            println!("    {name}");
        }
    }
    println!(
        "\ntest result: {}. {} passed; {} failed; 0 ignored; 0 measured; {filtered_out} filtered out\n",
        if failed.is_empty() { "ok" } else { "FAILED" },
        chosen.len() - failed.len(),
        failed.len(),
    );
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
