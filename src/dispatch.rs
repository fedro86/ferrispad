//! Dispatch handler functions for the main event loop.
//!
//! Each function handles a group of related `Message` variants,
//! keeping `main.rs` as a thin dispatcher.

use fltk::prelude::*;

use ferris_pad::split_parent;

use crate::app::controllers::highlight::ClearAnnotations;
use crate::app::controllers::plugin::PluginController;
use crate::app::controllers::tabs::ToFront;
use crate::app::controllers::update::BannerWidgets;
use crate::app::domain::document::Document;
use crate::app::domain::messages::Message;
use crate::app::domain::settings::TreePanelPosition;
use crate::app::infrastructure::buffer::selection_text_no_leak;
use crate::app::infrastructure::defer::defer_send;
use crate::app::mcp;
use crate::app::plugins::widgets::SplitDisplayMode;
use crate::app::services::session;
use crate::app::services::updater::{current_timestamp, open_session_window};
use crate::app::state::AppState;
use crate::ui::dialogs::about::show_about_dialog;
use crate::ui::dialogs::find::{show_find_dialog, show_replace_dialog};
use crate::ui::dialogs::goto_line::show_goto_line_dialog;
use crate::ui::dialogs::session_picker::{
    SessionPickerResult, show_new_session_dialog, show_session_picker,
};
use crate::ui::dialogs::update::{check_for_updates_ui, show_update_installed};
use crate::ui::divider::{DockEdge, dragged_size};
use crate::ui::main_window::LayoutWidgets;
use crate::ui::split_panel::SplitPanel;
use crate::ui::tab_bar::bar_height;
use crate::ui::theme::{DIVIDER_WIDTH, Themeable};
use crate::ui::toast::ToastLevel;

/// Result from a dispatch handler that may request quit.
pub enum DispatchResult {
    Continue,
    Quit,
    /// Quit, then start the installed update (T0260).
    Restart,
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
        Message::RestartAfterUpdate | Message::FileQuit | Message::WindowClose => {
            let restart = matches!(msg, Message::RestartAfterUpdate);
            // Snapshot the window before the prompt; saved only on a confirmed
            // quit. A title-bar close arrives here as WindowClose with the
            // window still shown (T0082), or minimized from the taskbar.
            crate::ui::main_window::capture_close_geometry(&state.window, &state.window_geometry);
            if state.file_quit() {
                state.save_window_geometry();
                return if restart {
                    DispatchResult::Restart
                } else {
                    DispatchResult::Quit
                };
            }
            // User cancelled — reset the flag
            fltk::app::program_should_quit(false);
            if let Ok(mut geometry) = state.window_geometry.try_borrow_mut() {
                geometry.discard_close();
            }
            if restart {
                state.update.installed = true;
                show_update_installed(state.highlight.highlighter().theme_background());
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
            state.switch_to_document(id);
            state.tab_manager.bring_to_front();
            show_chosen_document(state, lw);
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
            // The tab in front: a split tab closes as with its own button.
            if lw.split_panel.covers_editor()
                && let Some(session_id) = lw.split_panel.session_id()
            {
                handle_split_view(Message::SplitViewReject(session_id), state, lw);
            } else if let Some(id) = state.tab_manager.active_id() {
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
/// By now the menu is closed: it does not take the focus. A document behind a
/// split tab is not that text, whatever has the focus (T0259).
pub fn handle_edit(msg: Message, state: &AppState, split: &SplitPanel) {
    let document = || {
        if split.covers_editor() {
            return None;
        }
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

/// The commands that search, move or change the text of the document in front:
/// not available while a split tab covers it (T0266), also without a document
/// (T0273). On the start page they do nothing.
pub fn handle_find(msg: Message, state: &mut AppState, split: &SplitPanel) {
    if split.covers_editor() {
        let command = match msg {
            Message::ShowFind => "Find",
            Message::ShowReplace => "Replace",
            Message::ShowGoToLine => "Go To Line",
            _ => "Line Endings",
        };
        // FLTK checked the clicked line ending: the next sync puts it back.
        state.line_ending_menu.invalidate();
        state.sender.send(Message::ToastShow(
            ToastLevel::Info,
            // One line that does not wrap: short, for the narrowest window.
            format!("{command}: not with a split view in front"),
        ));
        return;
    }
    match msg {
        // Also without a document: it puts the menu's check back (T0220).
        Message::SetLineEnding(ending) => state.set_line_ending(ending),
        _ if state.tab_manager.count() == 0 => {}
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
pub fn retheme_panels(state: &mut AppState, lw: &mut LayoutWidgets) {
    let theme = state.panel_theme();
    for panel in lw.themeable_panels() {
        if panel.wants_retheme() {
            panel.apply_theme(theme);
        }
    }
    // The split view's text needs the highlighter too (T0255).
    if lw.split_panel.wants_retheme() {
        state
            .widget
            .color_split_view(&mut lw.split_panel, &mut state.highlight);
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
            if state.update.installed {
                show_update_installed(theme_bg);
            } else {
                check_for_updates_ui(&state.window, &state.settings, theme_bg, state.sender);
            }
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
            after,
        } => {
            state.on_buffer_modified(id);
            state.schedule_rehighlight(id, pos, after);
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
                state.sender,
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
    match msg {
        Message::DiagnosticsUpdate => {
            match state.get_active_diagnostics() {
                Some(diagnostics) => lw.diagnostic_panel.update_diagnostics(diagnostics),
                // Never linted, or no tab: no panel
                None => lw.diagnostic_panel.clear(),
            }
            let height = lw.diagnostic_panel.current_height();
            lw.flex.fixed(lw.diagnostic_panel.widget(), height);
            lw.flex.recalc();
            lw.wind.redraw();
        }
        Message::DiagnosticsClear => {
            lw.diagnostic_panel.clear();
            let height = lw.diagnostic_panel.current_height();
            lw.flex.fixed(lw.diagnostic_panel.widget(), height);
            lw.flex.recalc();
            lw.wind.redraw();
        }
        Message::DiagnosticsAutoDismiss => {
            let panel = &lw.diagnostic_panel;
            if panel.is_showing_success() && !panel.hide_timer.running() {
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
                state.tab_manager.bring_line_to_front();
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
            // The open brought its document to the front, if it was the user's.
            state.tab_manager.take_to_front();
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
            state.tab_manager.take_to_front(); // as DeferredPluginHooks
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
                path.clone(),
                &mut state.tab_manager,
                &state.settings,
                theme_bg,
                state.tabs_enabled,
            );
            state.dispatch_file_actions(actions);
            // The view of the same answer is about the file, if it opened (T0274).
            let tabs = &state.tab_manager;
            let opened = tabs.active_doc().filter(|doc| {
                doc.file_path.as_ref() == Some(&path) || tabs.find_file(&path, None) == Some(doc.id)
            });
            if let Some(document) = opened.map(Document::viewed) {
                let sessions = &mut state.widget.widget_manager;
                sessions.file_opened(&path, document);
                let shown = lw.split_panel.session_id();
                let shown = shown.and_then(|id| sessions.get_session(id)?.document);
                if shown == Some(document) {
                    let order = state.reading_order_of(Some(document.id));
                    lw.split_panel.set_document(Some(document.id), order);
                }
            }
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
        // The file it is for came to the front. With a split tab still there
        // it did not open, and the document behind is another one.
        Message::DeferredGotoLine(_) if lw.split_panel.covers_editor() => {}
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
        Message::ToastHide if !lw.toast.hide_timer.running() => {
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
            // plugin's split view has the document it was opened for, which
            // may not be the active one any more (T0274).
            let document = match state.pending_diff_reviews.get(&session_id) {
                Some((path, _)) => state.tab_manager.find_by_path(path),
                None => {
                    let sessions = &state.widget.widget_manager;
                    let viewed = sessions.get_session(session_id).and_then(|s| s.document);
                    viewed.map(|document| document.id)
                }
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
                // It takes the place of a view that had a tab (T0269).
                if let Some(ref mut tb) = state.tab_bar {
                    tb.clear_diff_tab();
                }
            }
            parent.recalc();
            lw.wind.redraw();
        }
        Message::SplitViewAccept(session_id) => {
            let shown = lw.split_panel.session_id() == Some(session_id);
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
                    .hide_split_view(session_id, &mut lw.split_panel);
            } else if shown && state.widget.widget_manager.has_session(session_id) {
                state.accept_split_view(session_id, &mut lw.split_panel);
            } else {
                // Nothing to accept: it only closes, and says so to the user,
                // who confirmed a change of the document (T0270). One line that
                // does not wrap: short, for the narrowest window.
                state
                    .widget
                    .hide_split_view(session_id, &mut lw.split_panel);
                let why = if shown {
                    "Not changed: plugin turned off or reloaded"
                } else {
                    "Not changed: another view took its place"
                };
                let notice = Message::ToastShow(ToastLevel::Warning, why.to_string());
                state.sender.send(notice);
            }
            if shown {
                close_split_place(state, lw);
            }
        }
        Message::SplitViewReject(session_id) => {
            let shown = lw.split_panel.session_id() == Some(session_id);
            // A review without a FIFO only closes. A tab that show_diff
            // loaded knows its file already; one that it did not load, or
            // that is behind the file by now, must still notice (T0261).
            if let Some((_, Some(fifo_path))) = state.pending_diff_reviews.remove(&session_id) {
                // preview_edit: signal rejection via FIFO and decline in terminal
                let _ = std::fs::write(fifo_path, "reject\n");
                lw.terminal_panel.send_input(b"3\n");
            }
            if shown {
                state.widget.handle_split_view_reject(
                    session_id,
                    &mut lw.split_panel,
                    &state.plugins,
                    &state.tab_manager,
                );
                close_split_place(state, lw);
            } else {
                state
                    .widget
                    .hide_split_view(session_id, &mut lw.split_panel);
            }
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

/// Gives the split view's place back to the editor, when the view shown there
/// ends. One that ends after another took its place has none (T0270).
fn close_split_place(state: &mut AppState, lw: &mut LayoutWidgets) {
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

        // A client's request does not take the split tab from the user.
        state.tab_manager.take_to_front();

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
                    open_session_window(&name);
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
            open_session_window(&name);
        }
        Message::SessionSaveAs(name) => {
            if let Some(sanitized) = session::sanitize_session_name(&name) {
                // Force-save current state under the new name
                state.session.set_session_name(sanitized);
                state.session.force_save(
                    &mut state.tab_manager,
                    &state.editor,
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
            if let Some(name) = show_new_session_dialog(&lw.wind, theme_bg) {
                open_session_window(&name);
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
    if !lw.wind.shown() {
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

/// What fills the editor's place in the main window.
#[derive(Clone, Copy, PartialEq)]
enum Shown {
    StartPage,
    Editor,
    /// A split or diff tab: the editor is behind it.
    Split,
}

impl Shown {
    fn now(state: &AppState, lw: &LayoutWidgets) -> Self {
        if lw.split_panel.covers_editor() {
            Self::Split
        } else if state.tab_manager.count() > 0 {
            Self::Editor
        } else {
            Self::StartPage
        }
    }
}

/// Who gets the keyboard when a message changes what is shown (T0259):
/// decided here for every message, not where each view opens.
pub struct Keyboard {
    shown: Shown,
    /// It was in the document or in a pane of the split view.
    in_text: bool,
    /// The user picks a tab.
    chosen: bool,
    /// The user opens a document: New, or a recent file that still exists.
    opened: bool,
}

impl Keyboard {
    /// Where it is before `msg` is handled.
    pub fn before(msg: &Message, state: &AppState, lw: &LayoutWidgets) -> Self {
        Self {
            shown: Shown::now(state, lw),
            in_text: lw.split_panel.has_focus() || state.editor.has_focus(),
            chosen: matches!(msg, Message::TabSwitch(_) | Message::DiffTabActivate(_)),
            opened: match msg {
                Message::FileNew => true,
                // As `AppState::open_recent`: one that is gone opens nothing.
                Message::OpenRecentFile(path) => std::path::Path::new(path).is_file(),
                _ => false,
            },
        }
    }

    /// Gives it to the text that is shown now: when the user picked a tab,
    /// when the user opened a document and the editor is in view, when the cursor
    /// went to a line behind a split tab, and when it was in a text and another
    /// view took its place. Otherwise it stays, in a
    /// terminal, a tree or a dialog, and in a pane that is still in view.
    pub fn after(self, state: &mut AppState, lw: &mut LayoutWidgets) {
        let line = show_chosen_document(state, lw);
        let shown = Shown::now(state, lw);
        // The editor behind a split tab refuses it, whoever offers it: FLTK
        // when the window becomes active, a click on a tree node.
        state.editor.visible_focus(shown != Shown::Split);
        // No focus: another program has the keyboard. After a dialog it is
        // back in this window (`run_dialog_with`, T0274).
        if fltk::app::focus().is_none() {
            return;
        }
        let replaced = self.in_text && self.shown != shown && !lw.split_panel.has_focus();
        let opened = self.opened && shown == Shown::Editor;
        if self.chosen || opened || replaced || line {
            focus_shown_text(state, lw);
        }
    }
}

/// Brings the active document in front of a split tab when the message opened
/// or chose it (T0266). The split tab stays in the tab bar; with tabs off
/// nothing would lead back to it, so it becomes a panel beside the document.
/// Whether the keyboard goes with it: the editor behind the split tab refused
/// it when the cursor went to a line.
fn show_chosen_document(state: &mut AppState, lw: &mut LayoutWidgets) -> bool {
    let chosen = state.tab_manager.take_to_front();
    let (Some(chosen), true) = (chosen, lw.split_panel.covers_editor()) else {
        return false;
    };
    // It closed again: nothing to show in front of the split tab (T0273).
    if state.tab_manager.count() == 0 {
        return false;
    }
    let Some(session_id) = lw.split_panel.session_id() else {
        return false;
    };
    if let Some(ref mut tb) = state.tab_bar {
        lw.split_panel.container.hide();
        let parent = split_parent!(lw);
        parent.fixed(lw.split_panel.widget(), 0);
        if let Some(ref mut div) = lw.split_panel.divider {
            div.hide();
            parent.fixed(div, 0);
        }
        parent.recalc();
        tb.set_diff_tab(session_id, lw.split_panel.diff_title(), false);
    } else {
        handle_split_view(Message::SplitViewToggleMode(session_id), state, lw);
    }
    chosen == ToFront::Line
}

/// Gives the keyboard to the text in the editor's place: the editor, or a pane
/// of the split tab over it. A pane that has it keeps it, with its selection.
pub fn focus_shown_text(state: &mut AppState, lw: &mut LayoutWidgets) {
    match Shown::now(state, lw) {
        Shown::Split if !lw.split_panel.has_focus() => lw.split_panel.take_focus(),
        Shown::Editor => {
            let _ = state.editor.take_focus();
        }
        Shown::Split | Shown::StartPage => {}
    }
}

/// Shows what belongs in the editor's place: the editor while a document is
/// open, else the split tab, else the start page; the tab bar with the first
/// two (T0273). Called after every dispatched message in the main loop.
///
/// The start page is a child of `editor_col` (or `content_row` for Bottom tree position).
/// FLTK Flex skips hidden children in layout, so show/hide + layout() is sufficient.
pub fn sync_start_page(state: &mut AppState, lw: &mut LayoutWidgets) {
    let has_document = state.tab_manager.count() > 0;
    let mut changed = has_document != state.editor.visible();
    if changed && has_document {
        state.editor.show();
    } else if changed {
        // The last document went. An empty buffer: the hidden editor must
        // not paint stale text.
        state.editor.set_buffer(fltk::text::TextBuffer::default());
        state.editor.hide();
        state.sender.send(Message::DiagnosticsUpdate);
        state.rebuild_tab_bar();
        state.update_window_title();
        // A split tab that was behind it is the only tab left.
        if lw.split_panel.is_tab_mode()
            && let Some(session_id) = lw.split_panel.session_id()
        {
            handle_split_view(Message::DiffTabActivate(session_id), state, lw);
        }
    }

    let start_page = Shown::now(state, lw) == Shown::StartPage;
    let page_changed = start_page != lw.start_page.visible();
    changed |= page_changed;
    if page_changed && let Some(ref mut tab_bar) = state.tab_bar {
        if start_page {
            tab_bar.widget.hide();
        } else {
            tab_bar.widget.show();
        }
    }
    if start_page {
        let theme_bg = state.highlight.highlighter().theme_background();
        // Also re-render on a theme change, or when the recent-files list
        // changed (Clear Recent, or an entry dropped) while the page is
        // shown (T0116).
        changed |= lw.start_page.last_theme_bg() != Some(theme_bg)
            || lw.start_page.last_recent() != state.recent_files.as_slice();
        if changed {
            let session_name = state.session.current_session_name().to_string();
            lw.start_page
                .show(state.sender, theme_bg, &session_name, &state.recent_files);
        }
    } else if page_changed {
        lw.start_page.hide();
    }
    if !changed {
        return;
    }
    let parent = lw.editor_col.as_mut().unwrap_or(&mut lw.content_row);
    parent.layout();
    if start_page {
        lw.menu_width.refresh(&state.menu);
        lw.start_page.enforce_min_window_size(lw.menu_width.width());
        if page_changed {
            fltk::app::flush();
        }
    }
    lw.wind.redraw();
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
            main.contains("dispatch::retheme_panels(&mutstate,&mutlw)"),
            "startup must apply the initial theme through retheme_panels"
        );
        assert!(
            !main.contains("app::foreground("),
            "startup must not choose the menu text colour with a rule of its own"
        );
    }
}
