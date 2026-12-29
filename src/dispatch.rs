//! Dispatch handler functions for the main event loop.
//!
//! Each function handles a group of related `Message` variants,
//! keeping `main.rs` as a thin dispatcher.

use fltk::prelude::*;

use ferris_pad::split_parent;

use crate::app::controllers::highlight::ClearAnnotations;
use crate::app::controllers::plugin::PluginController;
use crate::app::controllers::update::BannerWidgets;
use crate::app::domain::messages::Message;
use crate::app::domain::settings::TreePanelPosition;
use crate::app::infrastructure::buffer::selection_text_no_leak;
use crate::app::infrastructure::defer::defer_send;
use crate::app::mcp;
use crate::app::plugins::widgets::SplitDisplayMode;
use crate::app::services::session;
use crate::app::services::updater::current_timestamp;
use crate::app::state::AppState;
use crate::ui::dialogs::about::show_about_dialog;
use crate::ui::dialogs::find::{show_find_dialog, show_replace_dialog};
use crate::ui::dialogs::goto_line::show_goto_line_dialog;
use crate::ui::dialogs::session_picker::{
    SessionPickerResult, show_new_session_dialog, show_session_picker,
};
use crate::ui::dialogs::update::check_for_updates_ui;
use crate::ui::divider::{DockEdge, dragged_size};
use crate::ui::main_window::LayoutWidgets;
use crate::ui::split_panel::SplitPanel;
use crate::ui::tab_bar::bar_height;
use crate::ui::theme::{DIVIDER_WIDTH, Themeable};

/// Result from a dispatch handler that may request quit.
pub enum DispatchResult {
    Continue,
    Quit,
}

// ---------------------------------------------------------------------------
// File
// ---------------------------------------------------------------------------

pub fn handle_file(msg: Message, state: &mut AppState) -> DispatchResult {
    match msg {
        Message::FileNew => {
            let actions = state
                .file
                .file_new(&mut state.tab_manager, state.tabs_enabled);
            state.dispatch_file_actions(actions);
            state.session.mark_dirty();
        }
        Message::FileReload => {
            state.file_reload_active();
            state.session.mark_dirty();
        }
        Message::FileReloadAll => {
            state.file_reload_all();
            state.session.mark_dirty();
        }
        Message::ReopenWithEncoding(encoding) => {
            state.reopen_with_encoding(encoding);
            state.session.mark_dirty();
        }
        Message::SaveWithEncoding(target) => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let actions = state.file.save_with_encoding(
                target,
                &mut state.tab_manager,
                &state.plugins,
                theme_bg,
            );
            state.dispatch_file_actions(actions);
            state.session.mark_dirty();
        }
        Message::FileOpen => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let actions = state.file.file_open(
                &mut state.tab_manager,
                &state.settings,
                theme_bg,
                state.tabs_enabled,
            );
            state.dispatch_file_actions(actions);
            state.session.mark_dirty();
        }
        Message::FileSave => {
            state.file_save();
            state.session.mark_dirty();
        }
        Message::FileSaveAs => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let actions = state.file.file_save_as(
                &mut state.tab_manager,
                &state.plugins,
                theme_bg,
                state.tabs_enabled,
            );
            state.dispatch_file_actions(actions);
            state.session.mark_dirty();
        }
        Message::OpenRecentFile(path) => {
            state.open_recent(path);
            state.session.mark_dirty();
        }
        Message::ClearRecentFiles => state.clear_recent(),
        Message::FileQuit | Message::WindowClose => {
            // Snapshot the window before the prompt; saved only on a confirmed
            // quit. A title-bar close arrives here as WindowClose with the
            // window still shown (T0082), or minimized from the taskbar.
            crate::ui::main_window::capture_close_geometry(&state.window, &state.window_geometry);
            if state.file_quit() {
                state.save_window_geometry();
                return DispatchResult::Quit;
            }
            // User cancelled — reset the flag
            fltk::app::program_should_quit(false);
            if let Ok(mut geometry) = state.window_geometry.try_borrow_mut() {
                geometry.discard_close();
            }
        }
        _ => {}
    }
    DispatchResult::Continue
}

// ---------------------------------------------------------------------------
// Tabs
// ---------------------------------------------------------------------------

pub fn handle_tab(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) -> DispatchResult {
    match msg {
        Message::TabSwitch(id) => {
            // If diff tab is active in tab mode, collapse the split panel first
            if let Some(ref mut tb) = state.tab_bar
                && tb.is_diff_tab_active()
                && lw.split_panel.is_tab_mode()
            {
                lw.split_panel.container.hide();
                let parent = split_parent!(lw);
                parent.fixed(lw.split_panel.widget(), 0);
                if let Some(ref mut div) = lw.split_panel.divider {
                    div.hide();
                    parent.fixed(div, 0);
                }
                parent.recalc();
                if let Some(sid) = tb.diff_tab_session_id() {
                    tb.set_diff_tab(sid, lw.split_panel.diff_title(), false);
                }
            }
            state.switch_to_document(id);
            state.rebuild_tab_bar();
            if let Some(ref mut tab_bar) = state.tab_bar {
                tab_bar.ensure_active_visible(Some(id));
            }
        }
        Message::TabClose(id) => {
            // close_tab returns true when no tabs remain.
            // Don't quit — sync_start_page will show the start page.
            state.close_tab(id);
            state.session.mark_dirty();
        }
        Message::TabCloseActive => {
            if let Some(id) = state.tab_manager.active_id() {
                state.close_tab(id);
                state.session.mark_dirty();
            }
        }
        Message::TabMove(from, to) => {
            state.tab_manager.move_tab(from, to);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabNext => state.switch_to_next_tab(),
        Message::TabPrevious => state.switch_to_previous_tab(),

        // Tab Groups
        Message::TabGroupCreate(doc_id) => {
            state.tab_manager.create_group(&[doc_id]);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupDelete(group_id) => {
            state.tab_manager.delete_group(group_id);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupClose(group_id) => {
            state.handle_group_close(group_id);
            state.session.mark_dirty();
        }
        Message::TabGroupRename(group_id) => {
            let current_name = state
                .tab_manager
                .group_by_id(group_id)
                .map(|g| g.name.clone())
                .unwrap_or_default();
            let theme_bg = state.highlight.highlighter().theme_background();
            if let Some(new_name) = crate::ui::dialogs::show_themed_input(
                theme_bg,
                "Rename Group",
                "Group name:",
                &current_name,
            ) {
                state.tab_manager.rename_group(group_id, new_name);
                state.rebuild_tab_bar();
            }
            state.session.mark_dirty();
        }
        Message::TabGroupRecolor(group_id, color) => {
            state.tab_manager.recolor_group(group_id, color);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupAddTab(doc_id, group_id) => {
            state.tab_manager.set_tab_group(doc_id, Some(group_id));
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupRemoveTab(doc_id) => {
            state.tab_manager.set_tab_group(doc_id, None);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupToggle(group_id) => {
            state.tab_manager.toggle_group_collapsed(group_id);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupByDrag(source_id, target_id) => {
            let target_group = state
                .tab_manager
                .documents()
                .iter()
                .find(|d| d.id == target_id)
                .and_then(|d| d.group_id);
            if let Some(gid) = target_group {
                state.tab_manager.set_tab_group(source_id, Some(gid));
            } else {
                state.tab_manager.create_group(&[target_id, source_id]);
            }
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabGroupMove(group_id, to) => {
            state.tab_manager.move_group(group_id, to);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        Message::TabMoveToGroup(doc_id, to, group_id) => {
            state.tab_manager.move_tab_to_group(doc_id, to, group_id);
            state.rebuild_tab_bar();
            state.session.mark_dirty();
        }
        _ => {}
    }
    DispatchResult::Continue
}

// ---------------------------------------------------------------------------
// Edit
// ---------------------------------------------------------------------------

/// The menu's six commands on text, for the text that has the focus (T0250):
/// a pane of the split view or, from anywhere else, the document's editor.
/// By now the menu is closed: it does not take the focus.
pub fn handle_edit(msg: Message, state: &AppState, split: &SplitPanel) {
    let document = || {
        let buffer = state.tab_manager.active_buffer()?;
        Some((buffer, Some(state.editor.clone())))
    };
    let Some((mut buffer, editor)) = split.focused_text().or_else(document) else {
        return;
    };
    match (msg, editor) {
        (Message::SelectAll, _) => buffer.select(0, buffer.length()),
        (Message::EditUndo, Some(editor)) => editor.undo(),
        (Message::EditRedo, Some(editor)) => editor.redo(),
        (Message::EditCut, Some(editor)) => editor.cut(),
        (Message::EditCopy, Some(editor)) => editor.copy(),
        (Message::EditPaste, Some(editor)) => editor.paste(),
        (Message::EditCopy, None) if buffer.selected() => {
            fltk::app::copy(&selection_text_no_leak(&buffer));
        }
        _ => {} // read-only text
    }
}

/// The dialogs that search and move in the active document.
pub fn handle_find(msg: Message, state: &mut AppState) {
    match msg {
        Message::ShowFind => {
            let theme_bg = state.highlight.highlighter().theme_background();
            show_find_dialog(&state.active_buffer(), &mut state.editor, theme_bg);
        }
        Message::ShowReplace => {
            let theme_bg = state.highlight.highlighter().theme_background();
            show_replace_dialog(&state.active_buffer(), &mut state.editor, theme_bg);
        }
        Message::ShowGoToLine => {
            let theme_bg = state.highlight.highlighter().theme_background();
            show_goto_line_dialog(&state.active_buffer(), &mut state.editor, theme_bg);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

pub fn handle_view(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    match msg {
        Message::ToggleLineNumbers => state.view.toggle_line_numbers(&state.tab_manager),
        Message::ToggleWordWrap => state.view.toggle_word_wrap(),
        Message::ToggleCurrentLineHighlight => state.toggle_current_line_highlight(),
        Message::ToggleDarkMode => {
            state.toggle_dark_mode();
            retheme_panels(state, lw);
        }
        Message::ToggleHighlighting => state.toggle_highlighting(),
        Message::TogglePreview => state.preview_in_browser(),
        // The editor and the split view only (`AppState::zoom`).
        Message::Zoom(step) => {
            state.zoom(step, &mut lw.split_panel);
        }
        Message::SetReadingOrder(order) => state.set_reading_order(order, &lw.split_panel),
        Message::SetFont(name) => {
            state.set_font(&name);
            propagate_font_to_panels(state, lw);
        }
        Message::SetFontSize(size) => {
            state.set_font_size(size);
            propagate_font_to_panels(state, lw);
        }
        Message::OpenFontPicker => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let (current_name, current_size) = {
                let s = state.settings.borrow();
                (s.font.clone(), s.font_size)
            };
            if let Some((name, size)) = crate::ui::dialogs::font_picker::show_font_picker(
                &state.window,
                &current_name,
                current_size,
                theme_bg,
            ) {
                state.set_font(&name);
                state.set_font_size(size as i32);
                propagate_font_to_panels(state, lw);
            }
        }
        _ => {}
    }
}

/// The tab bar's text size from the saved settings, applied at once
/// (T0147): the bar, the file tree's header beside it, and a split view in
/// tab mode (it follows its column's recalc) take the new height. The
/// minimum window size follows on the next loop turn (T0143).
pub fn apply_tab_text_size(state: &mut AppState, lw: &mut LayoutWidgets) {
    let size = state.settings.borrow().tab_font_size;
    if crate::ui::tab_bar::metrics_for_setting(size) == crate::ui::tab_bar::current_metrics() {
        return;
    }
    crate::ui::tab_bar::set_text_size(size);
    if let Some(tb) = state.tab_bar.as_mut() {
        tb.apply_text_size();
    }
    lw.tree_panel.follow_bar_height();
    let parent = split_parent!(lw);
    parent.recalc();
    lw.wind.redraw();
}

/// The single re-theme entry point for the panels in `LayoutWidgets`: every
/// theme change (dark-mode toggle, Settings, startup) calls this after
/// `AppState` has re-themed the widgets it owns, so no panel can be left with
/// the previous theme's colors.
pub fn retheme_panels(state: &AppState, lw: &mut LayoutWidgets) {
    let theme = state.panel_theme();
    for panel in lw.themeable_panels() {
        if panel.wants_retheme() {
            panel.apply_theme(theme);
        }
    }
    // FLTK foreground for menu text
    let (r, g, b) = crate::ui::theme::menu_foreground(theme);
    fltk::app::foreground(r, g, b);
}

/// Push the current editor font/size to non-editor code-display surfaces
/// (terminal panel, diagnostic panel, split panel) so they stay in sync.
/// The split view's panes are editor panes and follow the zoom (T0219);
/// the terminal and the diagnostics take the saved size.
fn propagate_font_to_panels(state: &AppState, lw: &mut LayoutWidgets) {
    let font = state.highlight.font();
    let saved = state.settings.borrow().font_size_clamped();
    lw.terminal_panel.set_code_font(font, saved);
    lw.diagnostic_panel.set_code_font(font, saved);
    lw.split_panel.set_code_font(font, state.zoomed_font_size());
}

// ---------------------------------------------------------------------------
// Settings & Help
// ---------------------------------------------------------------------------

pub fn handle_settings(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    match msg {
        Message::OpenSettings => {
            // The dialog is modal and blocks this loop, so its live previews
            // (and the revert on Cancel) are dispatched from inside it rather
            // than sent over the channel.
            state.open_settings(|state, theme| {
                handle_settings(Message::PreviewSyntaxTheme(theme), state, lw)
            });
            // Settings may have changed the dark mode or the syntax theme.
            retheme_panels(state, lw);
            // Settings dialog may have changed the editor font/size — propagate.
            propagate_font_to_panels(state, lw);
            // And the tab bar's text size (T0147).
            apply_tab_text_size(state, lw);
        }
        Message::CheckForUpdates => {
            let theme_bg = state.highlight.highlighter().theme_background();
            check_for_updates_ui(&state.window, &state.settings, theme_bg);
        }
        Message::OpenStarPage => {
            // On the click only: nothing is fetched before (T0160).
            let _ = open::that(crate::ui::start_page::FERRISPAD_REPO);
        }
        Message::ShowAbout => {
            let theme_bg = state.highlight.highlighter().theme_background();
            show_about_dialog(theme_bg);
        }
        Message::ShowKeyShortcuts => state.show_key_shortcuts(),
        Message::RunShortcut(shortcut) => state.run_shortcut(&shortcut),
        Message::PreviewSyntaxTheme(theme) => {
            state.preview_syntax_theme(&theme);
            retheme_panels(state, lw);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Syntax Highlighting
// ---------------------------------------------------------------------------

/// `DirtyChanged`: refresh the window title and the tab bar (T0093). One
/// message stands for every flip since the last one was dequeued.
pub fn refresh_dirty_markers(state: &mut AppState) {
    state.update_window_title();
    state.rebuild_tab_bar();
}

pub fn handle_highlight(msg: Message, state: &mut AppState) {
    match msg {
        Message::BufferModified {
            id,
            pos,
            inserted,
            deleted,
        } => {
            state.on_buffer_modified(id);
            state.schedule_rehighlight(id, pos);
            state.schedule_text_change_hook(id, pos, inserted, deleted);
            state.session.mark_dirty();
        }
        Message::DoRehighlight => {
            state.do_pending_rehighlight();
        }
        Message::ContinueHighlight => {
            state.continue_chunked_highlight();
        }
        Message::DoTextChangeHook => {
            state.do_pending_text_change_hook();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Background Updates
// ---------------------------------------------------------------------------

pub fn handle_update(msg: Message, state: &mut AppState) {
    match msg {
        Message::BackgroundUpdateResult(Some(release)) => {
            state.update.receive_update(
                release,
                &mut BannerWidgets {
                    banner_frame: &mut state.update_banner_frame,
                    flex: &mut state.flex,
                    window: &mut state.window,
                },
            );
            let mut s = state.settings.borrow_mut();
            s.last_update_check = current_timestamp();
            let _ = s.save_automatic();
        }
        Message::BackgroundUpdateResult(None) => {
            let mut s = state.settings.borrow_mut();
            s.last_update_check = current_timestamp();
            let _ = s.save_automatic();
        }
        Message::ShowBannerUpdate => {
            let theme_bg = state.highlight.highlighter().theme_background();
            state.update.show_update_dialog(
                &state.settings,
                &mut BannerWidgets {
                    banner_frame: &mut state.update_banner_frame,
                    flex: &mut state.flex,
                    window: &mut state.window,
                },
                theme_bg,
            );
        }
        Message::DismissBanner => {
            state.update.dismiss_banner(&mut BannerWidgets {
                banner_frame: &mut state.update_banner_frame,
                flex: &mut state.flex,
                window: &mut state.window,
            });
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Plugins
// ---------------------------------------------------------------------------

pub fn handle_plugin(msg: Message, state: &mut AppState) {
    match msg {
        Message::PluginsToggleGlobal => {
            let theme_bg = state.highlight.highlighter().theme_background();
            state.plugin_coord.handle_toggle_global(
                &mut state.plugins,
                &state.settings,
                &state.shortcut_registry,
                &mut state.widget.widget_manager,
                theme_bg,
            );
        }
        Message::PluginToggle(name) => {
            state.plugin_coord.handle_toggle(
                &mut state.plugins,
                &state.settings,
                &state.shortcut_registry,
                name,
                &mut state.widget.widget_manager,
            );
        }
        Message::PluginsReloadAll => {
            let theme_bg = state.highlight.highlighter().theme_background();
            state.plugin_coord.handle_reload(
                &mut state.plugins,
                &state.settings,
                &state.shortcut_registry,
                &mut state.widget.widget_manager,
                theme_bg,
            );
        }
        Message::CheckPluginPermissions => {
            let theme_bg = state.highlight.highlighter().theme_background();
            PluginController::check_permissions_deferred(
                &mut state.plugins,
                &state.settings,
                theme_bg,
            );
        }
        Message::PluginMenuAction {
            plugin_name,
            action,
        } => {
            // The plugin's hook runs synchronously and can take seconds on Windows
            // (git status spawn + recursive dir walk). Show a "Loading..." state
            // first if the tree panel is already visible, then defer the heavy
            // work so FLTK can flush paint events before the GUI thread blocks.
            state.sender.send(Message::TreeViewLoading);
            defer_send(
                state.sender,
                0.0,
                Message::DeferredPluginMenuAction {
                    plugin_name,
                    action,
                },
            );
        }
        Message::ShowPluginManager => {
            let theme_bg = state.highlight.highlighter().theme_background();
            state.plugin_coord.show_manager(
                &mut state.plugins,
                &state.settings,
                &state.shortcut_registry,
                theme_bg,
            );
        }
        Message::ShowPluginSettings => {
            let theme_bg = state.highlight.highlighter().theme_background();
            state.plugin_coord.show_settings(
                &state.plugins,
                &state.settings,
                &state.shortcut_registry,
                theme_bg,
            );
        }
        Message::ShowPluginConfig(name) => {
            let theme_bg = state.highlight.highlighter().theme_background();
            state.plugin_coord.show_config(
                &mut state.plugins,
                &state.settings,
                &state.shortcut_registry,
                &name,
                theme_bg,
            );
        }
        Message::CheckPluginUpdates => {
            PluginController::check_updates(&state.sender);
        }
        Message::PluginUpdatesChecked(updates) => {
            PluginController::handle_updates_checked(&state.settings, &updates);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

pub fn handle_diagnostic(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    let sender = state.sender;
    match msg {
        Message::DiagnosticsUpdate(diagnostics) => {
            let is_success = diagnostics.is_empty();
            state.store_diagnostics(diagnostics.clone());
            lw.diagnostic_panel.update_diagnostics(diagnostics);
            let height = lw.diagnostic_panel.current_height();
            lw.flex.fixed(lw.diagnostic_panel.widget(), height);
            lw.flex.recalc();
            lw.wind.redraw();
            if is_success {
                defer_send(sender, 5.0, Message::DiagnosticsAutoDismiss);
            }
        }
        Message::DiagnosticsClear => {
            lw.diagnostic_panel.clear();
            let height = lw.diagnostic_panel.current_height();
            lw.flex.fixed(lw.diagnostic_panel.widget(), height);
            lw.flex.recalc();
            lw.wind.redraw();
        }
        Message::DiagnosticsAutoDismiss => {
            if lw.diagnostic_panel.is_showing_success() {
                lw.diagnostic_panel.clear();
                let height = lw.diagnostic_panel.current_height();
                lw.flex.fixed(lw.diagnostic_panel.widget(), height);
                lw.flex.recalc();
                lw.wind.redraw();
            }
        }
        Message::DiagnosticGoto(_idx) => {
            if let Some(line) = lw.diagnostic_panel.selected_line() {
                state.goto_line(line);
            }
        }
        Message::DiagnosticOpenDocs(_idx) => {
            // A diagnostic's docs URL comes from a plugin: it opens only as a
            // web link, shown whole, after the user's OK (T0172).
            if let Some(url) = lw.diagnostic_panel.selected_url() {
                let theme_bg = state.highlight.highlighter().theme_background();
                if crate::ui::dialogs::browser_confirm::confirm_open_in_browser(theme_bg, &url)
                    && let Err(e) = open::that(&url)
                {
                    eprintln!("[diagnostic] Failed to open URL: {}", e);
                }
            }
        }
        Message::ToggleDiagnosticsPanel => {
            if lw.diagnostic_panel.visible() {
                lw.diagnostic_panel.hide();
            } else {
                lw.diagnostic_panel.show();
            }
            let height = lw.diagnostic_panel.current_height();
            lw.flex.fixed(lw.diagnostic_panel.widget(), height);
            lw.flex.recalc();
            lw.wind.redraw();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Annotations
// ---------------------------------------------------------------------------

pub fn handle_annotation(msg: Message, state: &mut AppState) {
    match msg {
        Message::AnnotationsUpdate(annotations) => {
            state
                .highlight
                .update_annotations(annotations, &state.tab_manager, &mut state.editor);
        }
        Message::AnnotationsClear => {
            match state.highlight.clear_annotations(&mut state.tab_manager) {
                ClearAnnotations::Nothing | ClearAnnotations::Restarted => {}
                ClearAnnotations::Restyled => state
                    .highlight
                    .bind_active_styles(&state.tab_manager, &mut state.editor),
                ClearAnnotations::Chunked(id) => state.highlight.queue_chunked(id, &state.sender),
            }
        }
        Message::ManualHighlight => {
            state.request_manual_highlight();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Deferred actions
// ---------------------------------------------------------------------------

pub fn handle_deferred(
    msg: Message,
    state: &mut AppState,
    lw: &mut LayoutWidgets,
    tabs_enabled: bool,
) {
    match msg {
        Message::DeferredPluginHooks { path, content } => {
            state.run_open_hooks(path, content);
        }
        Message::DeferredPluginMenuAction {
            plugin_name,
            action,
        } => {
            fltk::app::flush();
            state.widget.handle_plugin_menu_action(
                &plugin_name,
                &action,
                &mut state.plugins,
                &mut state.tab_manager,
                &mut state.view,
            );
        }
        Message::DeferredTreeRefresh { path, content } => {
            fltk::app::flush();
            let content = if content.is_empty() {
                state
                    .tab_manager
                    .active_doc()
                    .map(|d| crate::app::infrastructure::buffer::buffer_text_no_leak(&d.buffer))
                    .unwrap_or_default()
            } else {
                content
            };
            state.run_tree_refresh(path, content);
        }
        Message::DeferredSessionRestore => {
            lw.toast
                .show(crate::ui::toast::ToastLevel::Info, "Restoring session...");
            let height = lw.toast.current_height();
            lw.flex.fixed(lw.toast.widget(), height);
            lw.flex.recalc();
            fltk::app::flush();

            state.restore_session();

            lw.toast.hide();
            lw.flex.fixed(lw.toast.widget(), 0);
            lw.flex.recalc();

            // If session restore left only the default empty untitled doc,
            // remove it so sync_start_page shows the start page instead.
            if tabs_enabled && let Some(id) = state.tab_manager.lone_empty_untitled() {
                state.tab_manager.remove(id);
                // No document now: the title drops "Untitled" (T0093).
                state.update_window_title();
            }

            if tabs_enabled {
                state.rebuild_tab_bar();
            }
            state.start_queued_highlights();
        }
        Message::DeferredOpenFile(path) => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let actions = state.file.open_file(
                path,
                &mut state.tab_manager,
                &state.settings,
                theme_bg,
                state.tabs_enabled,
            );
            state.dispatch_file_actions(actions);
        }
        Message::DeferredOpenCliFile(path) => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let actions = state.file.open_cli_path(
                path,
                &mut state.tab_manager,
                &state.settings,
                theme_bg,
                state.tabs_enabled,
            );
            state.dispatch_file_actions(actions);
        }
        Message::DeferredGotoLine(line) => {
            if let Some(doc) = state.tab_manager.active_doc() {
                let text = crate::app::infrastructure::buffer::buffer_text_no_leak(&doc.buffer);
                if let Some(pos) =
                    crate::app::services::text_ops::line_number_to_byte_position(&text, line)
                {
                    state.editor.set_insert_position(pos as i32);
                    state.editor.show_insert_position();
                }
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Toast
// ---------------------------------------------------------------------------

pub fn handle_toast(msg: Message, lw: &mut LayoutWidgets) {
    match msg {
        Message::ToastShow(level, text) => {
            lw.toast.show(level, &text);
            let height = lw.toast.current_height();
            lw.flex.fixed(lw.toast.widget(), height);
            lw.flex.recalc();
            lw.wind.redraw();
        }
        Message::ToastHide => {
            lw.toast.hide();
            lw.flex.fixed(lw.toast.widget(), 0);
            lw.flex.recalc();
            lw.wind.redraw();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Split View
// ---------------------------------------------------------------------------

pub fn handle_split_view(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    match msg {
        Message::SplitViewShow {
            session_id,
            plugin_name,
            request,
        } => {
            let is_tab_mode = request.display_mode == SplitDisplayMode::Tab;
            let settings = state.settings.borrow().clone();
            // Whose text it shows (T0231): a review names its file, a
            // plugin's split view is about the active document.
            let document = match state.pending_diff_reviews.get(&session_id) {
                Some((path, _)) => state.tab_manager.find_by_path(path),
                None => state.tab_manager.active_id(),
            };
            lw.split_panel
                .set_document(document, state.reading_order_of(document));
            state.widget.show_split_view(
                session_id,
                &plugin_name,
                &request,
                &mut lw.split_panel,
                &mut state.highlight,
                &mut state.view,
                &state.tab_manager,
                &settings,
            );

            let parent = split_parent!(lw);
            if is_tab_mode {
                let full_height = parent.h() - bar_height();
                parent.fixed(lw.split_panel.widget(), full_height);
                if let Some(ref mut div) = lw.split_panel.divider {
                    div.hide();
                    parent.fixed(div, 0);
                }
                if let Some(ref mut tb) = state.tab_bar {
                    tb.set_diff_tab(session_id, lw.split_panel.diff_title(), true);
                }
            } else {
                let height = lw.split_panel.current_height();
                parent.fixed(lw.split_panel.widget(), height);
                if let Some(ref mut div) = lw.split_panel.divider {
                    div.show();
                    parent.fixed(div, DIVIDER_WIDTH);
                }
            }
            parent.recalc();
            lw.wind.redraw();
        }
        Message::SplitViewAccept(session_id) => {
            if let Some((path, fifo)) = state.pending_diff_reviews.remove(&session_id) {
                if let Some(ref fifo_path) = fifo {
                    // preview_edit: signal acceptance via FIFO and auto-approve in terminal
                    let _ = std::fs::write(fifo_path, "accept\n");
                    lw.terminal_panel.send_input(b"1\n");
                } else {
                    // show_diff: reload file from disk (edit already happened)
                    if let Some(doc_id) = state.tab_manager.find_by_path(&path) {
                        let actions = {
                            let max_bytes = state.max_editable_bytes();
                            state
                                .file
                                .reload_file(doc_id, &mut state.tab_manager, max_bytes)
                        };
                        state.dispatch_file_actions(actions);
                    }
                }
                state
                    .widget
                    .handle_split_view_reject(session_id, &mut lw.split_panel);
            } else {
                // Plugin-based split view: existing flow
                state.widget.handle_split_view_accept(
                    session_id,
                    &mut lw.split_panel,
                    &mut state.plugins,
                    &state.tab_manager,
                    &mut state.editor,
                );
            }
            let parent = split_parent!(lw);
            parent.fixed(lw.split_panel.widget(), 0);
            if let Some(ref mut div) = lw.split_panel.divider {
                div.hide();
                parent.fixed(div, 0);
            }
            if let Some(ref mut tb) = state.tab_bar {
                tb.clear_diff_tab();
            }
            parent.recalc();
            lw.wind.redraw();
        }
        Message::SplitViewReject(session_id) => {
            if let Some((path, fifo)) = state.pending_diff_reviews.remove(&session_id) {
                if let Some(ref fifo_path) = fifo {
                    // preview_edit: signal rejection via FIFO and decline in terminal
                    let _ = std::fs::write(fifo_path, "reject\n");
                    lw.terminal_panel.send_input(b"3\n");
                } else {
                    // show_diff: update disk_mtime to suppress re-prompt
                    if let Some(doc_id) = state.tab_manager.find_by_path(&path)
                        && let Some(doc) = state.tab_manager.doc_by_id_mut(doc_id)
                    {
                        doc.disk_mtime = std::fs::metadata(&path)
                            .ok()
                            .and_then(|m| m.modified().ok());
                    }
                }
            }
            state
                .widget
                .handle_split_view_reject(session_id, &mut lw.split_panel);
            let parent = split_parent!(lw);
            parent.fixed(lw.split_panel.widget(), 0);
            if let Some(ref mut div) = lw.split_panel.divider {
                div.hide();
                parent.fixed(div, 0);
            }
            if let Some(ref mut tb) = state.tab_bar {
                tb.clear_diff_tab();
            }
            parent.recalc();
            lw.wind.redraw();
        }
        Message::SplitViewResize(mouse_y) => {
            if !lw.split_panel.is_tab_mode() {
                let parent = split_parent!(lw);
                let col_y = parent.y();
                let col_h = parent.h();
                let new_height = lw.split_panel.drag_docked_height(mouse_y, col_y, col_h);
                parent.fixed(lw.split_panel.widget(), new_height);
                parent.recalc();
                lw.wind.redraw();
            }
        }
        Message::DiffTabActivate(session_id) => {
            if lw.split_panel.session_id() == Some(session_id) {
                lw.split_panel.show_existing();
                let parent = split_parent!(lw);
                let full_height = parent.h() - bar_height();
                parent.fixed(lw.split_panel.widget(), full_height);
                if let Some(ref mut div) = lw.split_panel.divider {
                    div.hide();
                    parent.fixed(div, 0);
                }
                if let Some(ref mut tb) = state.tab_bar {
                    tb.set_diff_tab(session_id, lw.split_panel.diff_title(), true);
                }
                parent.recalc();
                lw.wind.redraw();
            }
        }
        Message::SplitViewToggleMode(session_id)
            if lw.split_panel.session_id() == Some(session_id) =>
        {
            let parent = split_parent!(lw);
            if lw.split_panel.is_tab_mode() {
                lw.split_panel.set_tab_mode(false);
                let height = lw.split_panel.current_height();
                parent.fixed(lw.split_panel.widget(), height);
                if let Some(ref mut div) = lw.split_panel.divider {
                    div.show();
                    parent.fixed(div, DIVIDER_WIDTH);
                }
                if let Some(ref mut tb) = state.tab_bar {
                    tb.clear_diff_tab();
                }
            } else {
                lw.split_panel.set_tab_mode(true);
                let full_height = parent.h() - bar_height();
                parent.fixed(lw.split_panel.widget(), full_height);
                if let Some(ref mut div) = lw.split_panel.divider {
                    div.hide();
                    parent.fixed(div, 0);
                }
                if let Some(ref mut tb) = state.tab_bar {
                    tb.set_diff_tab(session_id, lw.split_panel.diff_title(), true);
                }
            }
            lw.split_panel.refresh_action_buttons();
            parent.recalc();
            lw.wind.redraw();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Tree View
// ---------------------------------------------------------------------------

pub fn handle_tree_view(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    match msg {
        Message::TreeViewShow {
            session_id,
            plugin_name,
            request,
        } => {
            state.widget.show_tree_view(
                session_id,
                &plugin_name,
                &request,
                &mut lw.tree_panel,
                &state.highlight,
                &mut state.view,
                &mut state.tab_manager,
            );
            match lw.tree_position {
                TreePanelPosition::Bottom => {
                    let height = lw.tree_panel.current_height();
                    lw.flex.fixed(lw.tree_panel.widget(), height);
                    lw.flex.recalc();
                }
                TreePanelPosition::Left | TreePanelPosition::Right => {
                    let width = lw.tree_panel.current_width();
                    lw.content_row.fixed(lw.tree_panel.widget(), width);
                    if let Some(ref mut div) = lw.tree_panel.divider {
                        div.show();
                        lw.content_row.fixed(div, DIVIDER_WIDTH);
                    }
                    lw.content_row.recalc();
                }
            }
            if let Some(ref mut tb) = state.tab_bar {
                tb.handle_resize();
            }
            lw.wind.redraw();
        }
        Message::TreeViewHide(session_id) => {
            state.widget.hide_tree_view(session_id, &mut lw.tree_panel);
            match lw.tree_position {
                TreePanelPosition::Bottom => {
                    lw.flex.fixed(lw.tree_panel.widget(), 0);
                    lw.flex.recalc();
                }
                TreePanelPosition::Left | TreePanelPosition::Right => {
                    lw.content_row.fixed(lw.tree_panel.widget(), 0);
                    if let Some(ref mut div) = lw.tree_panel.divider {
                        div.hide();
                        lw.content_row.fixed(div, 0);
                    }
                    lw.content_row.recalc();
                }
            }
            if let Some(ref mut tb) = state.tab_bar {
                tb.handle_resize();
            }
            lw.wind.redraw();
        }
        Message::TreeViewLoading => {
            lw.tree_panel.show_loading();
        }
        Message::TreeViewNodeClicked {
            session_id,
            node_path,
        } => {
            state.widget.handle_tree_view_node_click(
                session_id,
                node_path,
                &mut state.plugins,
                &mut state.tab_manager,
                &mut state.view,
            );
        }
        Message::TreeViewNodeExpanded {
            session_id,
            node_path,
        } => {
            state.widget.handle_tree_view_node_expanded(
                session_id,
                node_path,
                &mut state.plugins,
                &mut state.tab_manager,
                &mut state.view,
            );
        }
        Message::TreeViewContextAction {
            session_id,
            action,
            node_path,
            input_text,
            target_path,
        } => {
            state.widget.handle_tree_view_context_action(
                session_id,
                action,
                node_path,
                input_text,
                target_path,
                &mut state.plugins,
                &mut state.tab_manager,
                &mut state.view,
            );
        }
        Message::TreeViewSearch { query } => {
            lw.tree_panel.apply_search(&query);
        }
        Message::TreeViewResize(mouse_x) => {
            if matches!(
                lw.tree_position,
                TreePanelPosition::Left | TreePanelPosition::Right
            ) {
                let content_x = lw.content_row.x();
                let content_w = lw.content_row.w();
                let edge = if lw.tree_position == TreePanelPosition::Left {
                    DockEdge::Start
                } else {
                    DockEdge::End
                };
                let new_width =
                    dragged_size(mouse_x, content_x, content_w, edge, 100, content_w / 2);
                lw.content_row.fixed(lw.tree_panel.widget(), new_width);
                lw.content_row.recalc();
                if let Some(ref mut tb) = state.tab_bar {
                    tb.handle_resize();
                }
                lw.wind.redraw();
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Window events
// ---------------------------------------------------------------------------

/// `MallocTrim`: hand freed heap pages back to the OS (Linux, glibc). A
/// window resize needs no Message any more: the panels follow it in FLTK's
/// resize itself (T0142).
pub fn handle_malloc_trim() {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: malloc_trim is a glibc function that releases free memory
        // back to the OS. Passing 0 trims all reclaimable heap pages.
        // This is a no-op on non-glibc systems (guarded by cfg).
        unsafe {
            unsafe extern "C" {
                fn malloc_trim(pad: std::ffi::c_int) -> std::ffi::c_int;
            }
            malloc_trim(0);
        }
    }
}

// ---------------------------------------------------------------------------
// Terminal View
// ---------------------------------------------------------------------------

pub fn handle_terminal_view(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    match msg {
        Message::TerminalViewShow {
            session_id,
            plugin_name: _,
            mut request,
        } => {
            // Default working_dir to the project root from the active document
            if request.working_dir.is_none()
                && let Some(path) = state
                    .tab_manager
                    .active_doc()
                    .and_then(|d| d.file_path.as_ref())
            {
                let project_root =
                    crate::app::plugins::security::find_project_root(std::path::Path::new(path));
                if let Some(root) = project_root {
                    request.working_dir = Some(root.to_string_lossy().to_string());
                } else if let Some(parent) = std::path::Path::new(path).parent() {
                    request.working_dir = Some(parent.to_string_lossy().to_string());
                }
            }

            lw.terminal_panel.apply_theme(state.panel_theme());
            lw.terminal_panel.show_request(session_id, &request);

            // Expand window to accommodate terminal panel
            let term_width = lw.terminal_panel.current_width() + DIVIDER_WIDTH;
            let (scr_x, _scr_y, scr_w, _scr_h) = fltk::app::screen_work_area(0);
            let max_right = scr_x + scr_w;
            let current_right = lw.wind.x() + lw.wind.w();
            let available = (max_right - current_right).max(0);
            let grow = term_width.min(available);
            if grow > 0 {
                lw.wind.set_size(lw.wind.w() + grow, lw.wind.h());
                lw.flex.resize(0, 0, lw.wind.w(), lw.wind.h());
            }

            let width = lw.terminal_panel.current_width();
            lw.content_row.fixed(lw.terminal_panel.widget(), width);
            if let Some(ref mut div) = lw.terminal_panel.divider {
                div.show();
                lw.content_row.fixed(div, DIVIDER_WIDTH);
            }
            lw.content_row.recalc();
            if let Some(ref mut tb) = state.tab_bar {
                tb.handle_resize();
            }
            lw.wind.redraw();
        }
        Message::TerminalViewHide(_session_id) => {
            // Shrink window back after closing terminal panel
            let term_width = lw.terminal_panel.current_width() + DIVIDER_WIDTH;
            let (scr_x, _scr_y, _scr_w, _scr_h) = fltk::app::screen_work_area(0);
            let min_w = 400;
            let new_w = (lw.wind.w() - term_width).max(min_w);
            let new_x = lw.wind.x().max(scr_x);
            lw.wind.resize(new_x, lw.wind.y(), new_w, lw.wind.h());
            lw.flex.resize(0, 0, new_w, lw.wind.h());

            lw.terminal_panel.close();
            lw.content_row.fixed(lw.terminal_panel.widget(), 0);
            if let Some(ref mut div) = lw.terminal_panel.divider {
                div.hide();
                lw.content_row.fixed(div, 0);
            }
            lw.content_row.recalc();
            if let Some(ref mut tb) = state.tab_bar {
                tb.handle_resize();
            }
            lw.wind.redraw();
        }
        Message::TerminalOutput(_) => {
            lw.terminal_panel.process_output();
        }
        Message::TerminalExited => {
            eprintln!("[terminal] Child process exited");
        }
        Message::TerminalViewResize(mouse_x) => {
            let content_x = lw.content_row.x();
            let content_w = lw.content_row.w();
            let new_width = dragged_size(
                mouse_x,
                content_x,
                content_w,
                DockEdge::End,
                200,
                content_w * 4 / 5,
            );
            lw.content_row.fixed(lw.terminal_panel.widget(), new_width);
            lw.content_row.recalc();
            lw.terminal_panel.handle_resize();
            if let Some(ref mut tb) = state.tab_bar {
                tb.handle_resize();
            }
            lw.wind.redraw();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// MCP
// ---------------------------------------------------------------------------

pub fn handle_mcp(msg: Message, state: &mut AppState) {
    if let Message::McpRequest {
        request_id,
        json_rpc_id,
        method,
        params,
    } = msg
    {
        let response = match method.as_str() {
            "initialize" => mcp::protocol::handle_initialize(&json_rpc_id),
            "tools/list" => mcp::tools::handle_list(&json_rpc_id),
            "tools/call" => mcp::tools::handle_call(&json_rpc_id, &params, state),
            _ => mcp::protocol::json_rpc_error(&json_rpc_id, -32601, "Method not found"),
        };

        if let Some(tx) = state.mcp_responses.lock().unwrap().remove(&request_id) {
            let _ = tx.send(response);
        }
    }
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

pub fn handle_session(msg: Message, state: &mut AppState, lw: &mut LayoutWidgets) {
    match msg {
        Message::SessionShowPicker => {
            let theme_bg = state.highlight.highlighter().theme_background();
            let current = state.session.current_session_name().to_string();
            let result = show_session_picker(&lw.wind, &current, theme_bg);
            match result {
                SessionPickerResult::Switch(name) => {
                    state.switch_session(&name);
                    lw.wind.redraw();
                }
                SessionPickerResult::NewWindow(name) => {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe)
                            .arg("--session")
                            .arg(&name)
                            .spawn();
                    }
                }
                SessionPickerResult::Delete(name) => {
                    if let Err(e) = session::delete_session(&name) {
                        eprintln!("Failed to delete session '{}': {}", name, e);
                    }
                }
                SessionPickerResult::Cancelled => {}
            }
        }
        Message::SessionSwitchTo(name) => {
            state.switch_session(&name);
            lw.wind.redraw();
        }
        Message::SessionOpenInNewWindow(name) => {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe)
                    .arg("--session")
                    .arg(&name)
                    .spawn();
            }
        }
        Message::SessionSaveAs(name) => {
            if let Some(sanitized) = session::sanitize_session_name(&name) {
                // Force-save current state under the new name
                state.session.set_session_name(sanitized);
                state.session.force_save(
                    &state.tab_manager,
                    &state.settings,
                    state.file.last_open_directory.as_deref(),
                );
                state.update_window_title();
            }
        }
        Message::SessionDelete(name) => {
            if let Err(e) = session::delete_session(&name) {
                eprintln!("Failed to delete session '{}': {}", name, e);
            }
        }
        Message::SessionNewWindow => {
            let theme_bg = state.highlight.highlighter().theme_background();
            if let Some(name) = show_new_session_dialog(&lw.wind, theme_bg)
                && let Ok(exe) = std::env::current_exe()
            {
                let _ = std::process::Command::new(exe)
                    .arg("--session")
                    .arg(&name)
                    .spawn();
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Start Page sync
// ---------------------------------------------------------------------------

/// Keep the window at least the editor's minimum size while the editor
/// shows (T0143): the tab bar, one tab, the status bar and a few lines, plus
/// the side panels. The start page sets its own, larger minimum while it
/// shows. Cheap: recomputes from the layout, and calls `size_range` only when
/// the minimum changed.
pub fn sync_min_window_size(state: &mut AppState, lw: &mut LayoutWidgets) {
    // The menus can change while either page shows (a plugin adds one):
    // the cache re-measures only then (T0147). Not before the window is
    // shown: measuring needs the display open.
    let menu_changed = lw.wind.shown() && lw.menu_width.refresh(&state.menu);
    if lw.start_page.visible() {
        lw.editor_min_size = None;
        if menu_changed {
            lw.start_page.enforce_min_window_size(lw.menu_width.width());
        }
        return;
    }
    // Not before the window exists. A collapsed editor (width <= 0) is
    // exactly when the minimum is needed, so it does not stop this; the
    // work-area clamp in `apply_min_size` keeps a stale reading on screen.
    if !lw.wind.shown() || !state.editor.visible() {
        return;
    }
    let min = crate::ui::main_window::editor_min_size(
        &lw.wind,
        crate::ui::main_window::editor_slot(&state.editor, &lw.split_panel),
        state.tab_bar.as_ref(),
        state.min_window_text_size(),
        lw.menu_width.width(),
    );
    crate::ui::main_window::apply_min_size(&mut lw.wind, &mut lw.editor_min_size, min);
}

/// Show or hide the start page based on whether any tabs are open.
/// Called after every dispatched message in the main loop.
///
/// The start page is a child of `editor_col` (or `content_row` for Bottom tree position).
/// FLTK Flex skips hidden children in layout, so show/hide + layout() is sufficient.
pub fn sync_start_page(state: &mut AppState, lw: &mut LayoutWidgets) {
    let has_tabs = state.tab_manager.count() > 0;
    let start_visible = lw.start_page.visible();

    if has_tabs && start_visible {
        // Tabs opened — hide start page, show editor + tab bar
        lw.start_page.hide();
        state.editor.show();
        if let Some(ref mut tab_bar) = state.tab_bar {
            tab_bar.widget.show();
        }
        let parent = lw.editor_col.as_mut().unwrap_or(&mut lw.content_row);
        parent.layout();
    } else if !has_tabs && start_visible {
        // Start page visible — check if theme changed and re-render
        let theme_bg = state.highlight.highlighter().theme_background();
        // Re-render on a theme change, or when the recent-files list changed
        // (Clear Recent, or an entry dropped) while the page is shown (T0116).
        if lw.start_page.last_theme_bg() != Some(theme_bg)
            || lw.start_page.last_recent() != state.recent_files.as_slice()
        {
            let session_name = state.session.current_session_name().to_string();
            lw.start_page
                .show(state.sender, theme_bg, &session_name, &state.recent_files);
            let parent = lw.editor_col.as_mut().unwrap_or(&mut lw.content_row);
            parent.layout();
            lw.menu_width.refresh(&state.menu);
            lw.start_page.enforce_min_window_size(lw.menu_width.width());
            lw.wind.redraw();
        }
    } else if !has_tabs && !start_visible {
        // No tabs — hide editor + tab bar, show start page
        // Set empty buffer so the hidden editor doesn't paint stale text
        state.editor.set_buffer(fltk::text::TextBuffer::default());
        state.editor.hide();
        if let Some(ref mut tab_bar) = state.tab_bar {
            tab_bar.widget.hide();
        }
        let theme_bg = state.highlight.highlighter().theme_background();
        let session_name = state.session.current_session_name().to_string();
        lw.start_page
            .show(state.sender, theme_bg, &session_name, &state.recent_files);
        let parent = lw.editor_col.as_mut().unwrap_or(&mut lw.content_row);
        parent.layout();
        lw.menu_width.refresh(&state.menu);
        lw.start_page.enforce_min_window_size(lw.menu_width.width());
        state.update_window_title();
        fltk::app::flush();
        lw.wind.redraw();
    }
}

#[cfg(test)]
mod tests {
    //! Theme-path coverage (T0019). The panels live in `LayoutWidgets`, which
    //! needs a live FLTK display to build, so this checks the dispatch source
    //! itself: every Message arm that changes the theme must reach every
    //! themed panel.

    /// Dispatch source without this test module, so the needles below do not
    /// match themselves.
    fn dispatch_src() -> &'static str {
        let src = include_str!("dispatch.rs");
        let end = src.find("#[cfg(test)]\nmod tests").unwrap_or(src.len());
        &src[..end]
    }

    /// Every `LayoutWidgets` panel whose colors follow the theme.
    const THEMED_PANELS: [&str; 6] = [
        "tree_panel",
        "split_panel",
        "terminal_panel",
        "diagnostic_panel",
        "status_bar",
        "toast",
    ];

    /// The Message arms that change the app theme.
    const THEME_CHANGE_ARMS: [&str; 3] = [
        "Message::ToggleDarkMode",
        "Message::OpenSettings",
        "Message::PreviewSyntaxTheme",
    ];

    fn without_whitespace(s: &str) -> String {
        s.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// Body of the match arm starting at `arm` (a unit variant, or a tuple
    /// variant with its bindings), up to the next sibling arm.
    fn arm_body<'a>(src: &'a str, arm: &str) -> &'a str {
        let start = src
            .match_indices(arm)
            .map(|(i, _)| i)
            .find(|&i| {
                let after = &src[i + arm.len()..];
                let after = after
                    .strip_prefix('(')
                    .map_or(after, |a| a.find(')').map_or("", |close| &a[close + 1..]));
                after.starts_with(" =>")
            })
            .unwrap_or_else(|| panic!("arm {arm} not found in dispatch.rs"));
        let rest = &src[start + arm.len()..];
        let end = ["\n        Message::", "\n        _ =>"]
            .iter()
            .filter_map(|n| rest.find(n))
            .min()
            .unwrap_or(rest.len());
        &rest[..end]
    }

    /// Body of `fn name` in `src`, up to the closing brace at the fn's indent.
    fn fn_body<'a>(src: &'a str, name: &str) -> Option<&'a str> {
        let start = src.find(&format!("fn {name}("))?;
        let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
        let indent = &src[line_start..start];
        let indent = &indent[..indent.len() - indent.trim_start().len()];
        let rest = &src[start..];
        let end = rest.find(&format!("\n{indent}}}")).unwrap_or(rest.len());
        Some(&rest[..end])
    }

    /// Panels a code fragment re-themes: direct `lw.<panel>.apply_theme(`
    /// calls, plus every panel the shared `retheme_panels` entry point reaches
    /// through `LayoutWidgets::themeable_panels`.
    fn panels_reached(body: &str) -> Vec<&'static str> {
        let flat = without_whitespace(body);
        let entry_point = fn_body(dispatch_src(), "retheme_panels").map(without_whitespace);
        let via_entry_point = flat.contains("retheme_panels(")
            && entry_point.is_some_and(|f| f.contains("lw.themeable_panels()"));
        let iterated = fn_body(include_str!("ui/main_window.rs"), "themeable_panels")
            .map(without_whitespace)
            .unwrap_or_default();
        THEMED_PANELS
            .into_iter()
            .filter(|p| {
                flat.contains(&format!("lw.{p}.apply_theme("))
                    || (via_entry_point && iterated.contains(&format!("{p},")))
            })
            .collect()
    }

    #[test]
    fn every_theme_change_path_rethemes_every_panel() {
        let src = dispatch_src();
        for arm in THEME_CHANGE_ARMS {
            let reached = panels_reached(arm_body(src, arm));
            let missing: Vec<_> = THEMED_PANELS
                .into_iter()
                .filter(|p| !reached.contains(p))
                .collect();
            assert!(
                missing.is_empty(),
                "{arm} changes the theme but does not re-theme {missing:?}"
            );
        }
    }

    /// The Settings dialog's live previews and its revert on Cancel/close run
    /// while the modal blocks the main loop, so they must be dispatched from
    /// the `open_settings` hook through the `PreviewSyntaxTheme` arm (checked
    /// above) rather than sent over the channel.
    #[test]
    fn settings_preview_and_cancel_go_through_the_preview_arm() {
        let open = without_whitespace(arm_body(dispatch_src(), "Message::OpenSettings"));
        assert!(
            open.contains("open_settings(|state,theme|{handle_settings(Message::PreviewSyntaxTheme(theme),state,lw)"),
            "Message::OpenSettings must route the dialog's previews through Message::PreviewSyntaxTheme"
        );
        let dialog = without_whitespace(include_str!("ui/dialogs/settings_dialog.rs"));
        assert!(
            !dialog.contains(".send(Message::PreviewSyntaxTheme"),
            "the modal Settings dialog must not queue previews on the channel"
        );
    }

    /// Every quit path (File > Quit, and the title-bar close once it is
    /// routed to `WindowClose`, T0082) must capture the window geometry while
    /// the window is still shown, before the unsaved-changes prompt, and save
    /// it only when the quit is confirmed (T0077).
    #[test]
    fn quit_captures_window_geometry_and_saves_on_confirm() {
        let arm = without_whitespace(arm_body(dispatch_src(), "Message::WindowClose"));
        let capture = arm.find("capture_close_geometry(");
        let prompt = arm.find("state.file_quit()");
        let save = arm.find("state.save_window_geometry()");
        assert!(
            capture.is_some() && prompt.is_some() && capture < prompt,
            "the quit arm must capture the geometry before file_quit()"
        );
        assert!(
            arm.contains("ifstate.file_quit(){state.save_window_geometry();"),
            "the geometry must be saved only on a confirmed quit"
        );
        assert!(save > prompt);
    }

    /// The menu text colour has one rule (`ui::theme::menu_foreground`),
    /// applied by `retheme_panels`; startup must reach it through
    /// `retheme_panels` rather than set `app::foreground` with a rule of its own.
    #[test]
    fn startup_picks_menu_foreground_through_retheme_panels() {
        let retheme = fn_body(dispatch_src(), "retheme_panels").map(without_whitespace);
        assert!(
            retheme.is_some_and(|f| f.contains("menu_foreground(theme)")),
            "retheme_panels must pick the menu text colour with menu_foreground"
        );
        let main = without_whitespace(include_str!("main.rs"));
        assert!(
            main.contains("dispatch::retheme_panels(&state,&mutlw)"),
            "startup must apply the initial theme through retheme_panels"
        );
        assert!(
            !main.contains("app::foreground("),
            "startup must not choose the menu text colour with a rule of its own"
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/support/mod.rs"]
mod support;

#[cfg(all(test, target_os = "linux"))]
mod edit_menu_tests {
    //! The Edit menu's commands. Here and not in `tests/`, which cannot see
    //! this module. Real X events, on a private display.

    use fltk::group::Flex;
    use fltk::prelude::*;
    use fltk::text::{TextBuffer, TextDisplay, TextEditor};

    use super::handle_edit;
    use super::support::draw_timing::{Rig, rig};
    use super::support::ui_layout::display_available;
    use super::support::x11::{self, CONTROL_MASK, SHIFT_MASK, XK_RIGHT};
    use crate::app::domain::messages::Message;
    use crate::app::plugins::widgets::{SplitPane, SplitViewRequest};
    use crate::ui::menu::menu_bar_label_widths;

    /// The text, the cursor's position, its place on screen ((0, 0) when out
    /// of view) and the first line shown.
    type Shown = (String, i32, (i32, i32), i32);

    fn shown(rig: &mut Rig) -> Shown {
        rig.wait();
        let editor = &rig.state.editor;
        let pos = editor.insert_position();
        (
            editor.buffer().unwrap().text(),
            pos,
            editor.position_to_xy(pos),
            editor.scroll_row(),
        )
    }

    fn key(rig: &mut Rig, key: char, state: u32) {
        x11::key(rig.state.window.raw_handle() as u64, key.into(), state);
        rig.wait();
    }

    /// Types "q" after the character before `at`, then undoes and redoes it
    /// from the start of the text, and once more with nothing left to redo.
    fn undo_and_redo(rig: &mut Rig, text: &str, at: i32, from_menu: bool) -> [Shown; 3] {
        rig.load("undo.txt", text);
        rig.state.editor.set_insert_position(at - 1);
        x11::key(rig.state.window.raw_handle() as u64, XK_RIGHT, 0);
        rig.wait();
        key(rig, 'q', 0);
        let typed = shown(rig);
        assert_eq!((typed.0.len(), typed.1), (text.len() + 1, at + 1), "typed");
        [
            (Message::EditUndo, CONTROL_MASK),
            (Message::EditRedo, CONTROL_MASK | SHIFT_MASK),
            (Message::EditRedo, CONTROL_MASK | SHIFT_MASK),
        ]
        .map(|(message, state)| {
            rig.state.editor.set_insert_position(0);
            rig.state.editor.show_insert_position();
            rig.wait();
            if from_menu {
                handle_edit(message, &rig.state, &rig.split_panel);
            } else {
                key(rig, 'z', state);
            }
            shown(rig)
        })
    }

    /// One test function: FLTK stays on one thread.
    #[test]
    fn edit_menu_commands() {
        let root = tempfile::tempdir().unwrap();
        // SAFETY: the other tests of this binary only read source text: no
        // other thread reads the environment. Keeps AppState away from the
        // user's real folders.
        unsafe {
            std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
            std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
        }
        if !display_available() {
            return;
        }
        let mut rig = rig();
        menu_undo_and_redo_go_to_the_change(&mut rig);
        menu_acts_on_the_text_with_the_focus(&mut rig);
    }

    /// T0242: Undo and Redo of the menu leave the text, the cursor and the
    /// view that Ctrl+Z and Ctrl+Shift+Z leave.
    fn menu_undo_and_redo_go_to_the_change(rig: &mut Rig) {
        let _ = rig.state.editor.take_focus();
        let long: String = (1..=400).map(|n| format!("line {n}\n")).collect();
        let end = long.len() as i32 - 1;
        // The end of the Latin word: one position, two places (T0229).
        for (text, at) in [(long.as_str(), end), ("هذا FerrisPad الإصدار", 16)] {
            let [undo, redo, nothing] = undo_and_redo(rig, text, at, true);
            assert!(undo.0 == text, "undo: the text is as before");
            assert_eq!(undo.1, at, "undo: the cursor is at the change");
            assert_ne!(undo.2, (0, 0), "undo: the change is in view");
            assert_eq!(redo.1, at + 1, "redo: the cursor is at the change");
            assert_ne!(redo.2, (0, 0), "redo: the change is in view");
            assert_eq!(nothing.1, 0, "nothing to redo");
            let keys = undo_and_redo(rig, text, at, false);
            assert!([undo, redo, nothing] == keys, "the menu is as the keys");
        }
    }

    const XK_DOWN: u64 = 0xff54;
    const XK_RETURN: u64 = 0xff0d;

    /// Edit's first six items, in the menu's order, and what each leaves of
    /// [`prepare`]'s text where it may change it: the text, the selection.
    const COMMANDS: [(&str, &str, &str); 6] = [
        ("Undo", "one", ""),
        ("Redo", "zero one two", ""),
        ("Cut", " two", ""),
        ("Copy", "one two", "one"),
        ("Paste", "clip two", ""),
        ("Select All", "one two", "one two"),
    ];

    /// "one two", a step to undo and a step to redo.
    fn prepare(buffer: &mut TextBuffer) {
        buffer.set_text("one");
        buffer.insert(3, " two");
        buffer.insert(0, "zero ");
        buffer.undo().unwrap();
    }

    fn text_and_selection(buffer: &TextBuffer) -> (String, String) {
        (buffer.text(), buffer.selection_text())
    }

    /// The text after one undo, and after two redos: the whole undo list.
    fn undo_list(buffer: &mut TextBuffer) -> [String; 2] {
        let _ = buffer.undo();
        let undone = buffer.text();
        let _ = buffer.redo();
        let _ = buffer.redo();
        [undone, buffer.text()]
    }

    /// Handles the events sent so far, and the Edit messages they bring, as
    /// the main loop does: after the menu has closed. Their number.
    fn main_loop(rig: &mut Rig) -> usize {
        let (_, receiver) = fltk::app::channel::<Message>();
        let mut handled = 0;
        x11::sync();
        for _ in 0..3 {
            fltk::app::check();
            while let Some(message) = receiver.recv() {
                if matches!(
                    message,
                    Message::EditUndo
                        | Message::EditRedo
                        | Message::EditCut
                        | Message::EditCopy
                        | Message::EditPaste
                        | Message::SelectAll
                ) {
                    assert!(fltk::app::grab().is_none(), "the menu is closed");
                    handle_edit(message, &rig.state, &rig.split_panel);
                    handled += 1;
                }
            }
            x11::sync();
        }
        handled
    }

    /// Opens a split view over the whole editor, as a diff tab does. Its
    /// left and its right pane.
    fn open_split(rig: &mut Rig, read_only: bool) -> (TextDisplay, TextEditor) {
        let request = SplitViewRequest {
            right: SplitPane {
                read_only,
                ..SplitPane::default()
            },
            ..SplitViewRequest::default()
        };
        rig.split_panel.show_request_with_syntax(
            1,
            &request,
            None,
            None,
            &[],
            (30, 30, 30),
            (220, 220, 220),
            fltk::enums::Font::Courier,
            14,
        );
        let panel = rig.split_panel.widget();
        // SAFETY: `build_main_window` puts the panel in a `Flex` column.
        let mut column = unsafe { Flex::from_widget_ptr(panel.parent().unwrap().as_widget_ptr()) };
        column.fixed(panel, column.h());
        column.recalc();
        let row = panel.child(panel.children() - 1).unwrap();
        let row = row.as_group().unwrap();
        let pane = |back| row.child(row.children() - back).unwrap().as_widget_ptr();
        // SAFETY: `SplitPanel::new` builds the panes as these widgets.
        unsafe {
            (
                TextDisplay::from_widget_ptr(pane(2)),
                TextEditor::from_widget_ptr(pane(1)),
            )
        }
    }

    /// T0250: the six commands, chosen in the menu with the mouse and the
    /// keyboard, act on the text that has the focus. The document behind a
    /// split view keeps its text, its undo list and its modified mark.
    fn menu_acts_on_the_text_with_the_focus(rig: &mut Rig) {
        let xid = rig.state.window.raw_handle() as u64;
        // The middle of the title "Edit": 16 px around each label.
        let labels = menu_bar_label_widths(&rig.state.menu);
        let edit_title = labels[0] + 16 + (labels[1] + 16) / 2;
        let mut failures = Vec::new();
        for place in ["editor", "left pane", "read-only pane", "editable pane"] {
            let mut document = rig.state.active_buffer();
            let mut target = document.clone();
            let mut at = (rig.state.editor.x() + 100, rig.state.editor.y() + 50);
            if place != "editor" {
                let (left, right) = open_split(rig, place == "read-only pane");
                rig.pump();
                let (pane, buffer) = if place == "left pane" {
                    (left.as_base_widget(), left.buffer())
                } else {
                    (right.as_base_widget(), right.buffer())
                };
                target = buffer.unwrap();
                at = (pane.x() + 100, pane.y() + 50);
            }
            let read_only = matches!(place, "left pane" | "read-only pane");
            x11::button(xid, at.0, at.1, 1);
            rig.wait();
            for (n, (command, text, selection)) in COMMANDS.into_iter().enumerate() {
                let what = format!("{place}, {command}");
                prepare(&mut document);
                document.select(4, 7);
                if place != "editor" {
                    prepare(&mut target);
                }
                target.select(0, 3);
                let doc = rig.state.tab_manager.active_doc_mut().unwrap();
                doc.mark_clean();
                fltk::app::copy("clip");

                // Edit, the menu bar's second title, then down to the item.
                x11::button(xid, edit_title, 12, 1);
                for _ in 0..=n {
                    x11::key(xid, XK_DOWN, 0);
                }
                x11::key(xid, XK_RETURN, 0);
                assert_eq!(main_loop(rig), 1, "{what}: one message");

                let mut check = |name: &str, got: String, want: String| {
                    if got != want {
                        failures.push(format!("{what}: {name}: {got:?}, not {want:?}"));
                    }
                };
                let changes = !matches!(command, "Copy" | "Select All");
                let expected = if read_only && changes {
                    ("one two", "one")
                } else {
                    (text, selection)
                };
                check(
                    "the text with the focus",
                    format!("{:?}", text_and_selection(&target)),
                    format!("{expected:?}"),
                );
                let copies = command == "Copy" || (command == "Cut" && !read_only);
                let copied = if copies { "one" } else { "clip" };
                check("the clipboard", x11::clipboard(), copied.into());
                let modified = rig.state.tab_manager.active_doc().unwrap().is_dirty();
                if place == "editor" {
                    check("modified", modified.to_string(), changes.to_string());
                } else {
                    check(
                        "the document modified",
                        modified.to_string(),
                        "false".into(),
                    );
                    check(
                        "the document",
                        format!("{:?}", text_and_selection(&document)),
                        format!("{:?}", ("one two", "two")),
                    );
                    check(
                        "the document's undo list",
                        undo_list(&mut document).join(", "),
                        "one, zero one two".into(),
                    );
                }
            }
        }

        // The left pane has no undo, cut or paste key of its own: the menu
        // takes the shortcut.
        let (left, _) = open_split(rig, false);
        left.buffer().unwrap().set_text("a pane's text");
        rig.pump();
        x11::button(xid, left.x() + 100, left.y() + 50, 1);
        rig.wait();
        let mut document = rig.state.active_buffer();
        for (name, key, mask) in [
            ("Ctrl+Z", 'z', CONTROL_MASK),
            ("Ctrl+Shift+Z", 'z', CONTROL_MASK | SHIFT_MASK),
            ("Ctrl+X", 'x', CONTROL_MASK),
            ("Ctrl+V", 'v', CONTROL_MASK),
        ] {
            prepare(&mut document);
            document.select(4, 7);
            x11::key(xid, key.into(), mask);
            assert_eq!(main_loop(rig), 1, "{name}: one message");
            let got = text_and_selection(&document);
            if got != ("one two".into(), "two".into()) {
                failures.push(format!("left pane, {name}: the document: {got:?}"));
            }
        }
        // With the view still open, the editor gets them back.
        let _ = rig.state.editor.take_focus();
        handle_edit(Message::SelectAll, &rig.state, &rig.split_panel);
        assert_eq!(document.selection_text(), document.text(), "the editor");
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));

        // With no document open only a pane has a text.
        let id = rig.state.tab_manager.active_id().unwrap();
        rig.state.tab_manager.remove(id);
        handle_edit(Message::EditCut, &rig.state, &rig.split_panel);
        x11::button(xid, left.x() + 100, left.y() + 50, 1);
        rig.wait();
        let pane = left.buffer().unwrap();
        handle_edit(Message::SelectAll, &rig.state, &rig.split_panel);
        assert_eq!(pane.selection_text(), "a pane's text");
    }
}
