use super::document::DocumentId;
use super::settings::ThemeRef;
use crate::app::controllers::tabs::{GroupColor, GroupId};
use crate::app::plugins::{LineAnnotation, SplitViewRequest, TerminalViewRequest, TreeViewRequest};
use crate::app::services::plugin_update_checker::PluginUpdateInfo;
use crate::app::services::updater::ReleaseInfo;
use crate::ui::toast::ToastLevel;

/// All messages that can be sent through the FLTK channel.
/// Each menu callback sends one of these; the dispatch loop in main handles them.
#[derive(Debug, Clone)]
pub enum Message {
    // File
    FileNew,
    FileOpen,
    FileSave,
    FileSaveAs,
    /// File → Open Recent, or the start page's Recent Files card (T0116).
    OpenRecentFile(String),
    /// File → Open Recent → Clear Recent (T0116).
    ClearRecentFiles,
    FileReload,
    FileReloadAll,
    /// File → Reopen with Encoding (T0221): read the file again in it.
    ReopenWithEncoding(crate::app::services::encoding::TextEncoding),
    /// File → Save with Encoding (T0221): save the file in it.
    SaveWithEncoding(crate::app::services::encoding::SaveEncoding),
    FileQuit,
    WindowClose,
    WindowFocusGained,
    /// Show the main window, restoring it if minimized, after a later
    /// launch forwarded its files here (T0134).
    ShowMainWindow,

    // Tabs
    TabSwitch(DocumentId),
    TabClose(DocumentId),
    TabCloseActive,
    TabMove(usize, usize),
    TabNext,
    TabPrevious,

    // Tab Groups
    TabGroupCreate(DocumentId),
    TabGroupDelete(GroupId),
    TabGroupClose(GroupId),
    TabGroupRename(GroupId),
    TabGroupRecolor(GroupId, GroupColor),
    TabGroupAddTab(DocumentId, GroupId),
    TabGroupRemoveTab(DocumentId),
    TabGroupToggle(GroupId),
    TabGroupByDrag(DocumentId, DocumentId),
    TabGroupMove(GroupId, usize),
    /// Move a tab to a position and optionally change its group atomically
    TabMoveToGroup(DocumentId, usize, Option<GroupId>),

    // Edit
    EditUndo,
    EditRedo,
    EditCut,
    EditCopy,
    EditPaste,
    SelectAll,
    ShowFind,
    ShowReplace,
    ShowGoToLine,

    // View
    ToggleLineNumbers,
    ToggleWordWrap,
    ToggleCurrentLineHighlight,
    ToggleDarkMode,
    ToggleHighlighting,
    TogglePreview,
    ToggleDiagnosticsPanel,
    /// View → Zoom (T0219): Ctrl + wheel, Ctrl+= / Ctrl+- / Ctrl+0.
    Zoom(crate::app::domain::zoom::ZoomStep),

    // Format
    /// Format → Line Endings (T0220): convert the document's line endings.
    SetLineEnding(crate::app::services::line_endings::LineEnding),
    /// Format → Reading Order, or Ctrl + a Shift key (T0231).
    SetReadingOrder(crate::app::domain::reading_order::ReadingOrder),
    SetFont(String),
    SetFontSize(i32),
    OpenFontPicker,

    // Settings & Help
    OpenSettings,
    CheckForUpdates,
    /// Open FerrisPad's GitHub page, to star it (T0160).
    OpenStarPage,
    ShowAbout,
    ShowKeyShortcuts,
    /// Run the command bound to this normalized shortcut (e.g. "ctrl+z").
    /// Sent when FLTK's key and the typed text disagree because a non-first
    /// keyboard layout is active (T0057).
    RunShortcut(String),

    /// A clean document was just edited (its dirty state flipped): refresh
    /// the window title and the tab bar (T0093). Not sent per keystroke, and
    /// coalesced: flips while one is queued send nothing more (the id is the
    /// first flipped document's).
    DirtyChanged(DocumentId),

    // Syntax highlighting
    BufferModified {
        id: DocumentId,
        pos: i32,
        inserted: i32,
        deleted: i32,
        /// The bytes of the text after the change.
        after: i32,
    },
    DoRehighlight,
    ContinueHighlight,
    /// Debounced text change hook (fires 300ms after last edit)
    DoTextChangeHook,

    // Background updates
    BackgroundUpdateResult(Option<ReleaseInfo>),
    ShowBannerUpdate,
    DismissBanner,
    /// The update is installed: quit as `FileQuit` does, then start the new
    /// version (T0260).
    RestartAfterUpdate,

    // Live preview from the Settings dialog. Dispatched from inside the modal
    // (see `dispatch::handle_settings`), whose loop blocks the channel.
    PreviewSyntaxTheme(ThemeRef),

    // Plugin system
    PluginsToggleGlobal,
    PluginToggle(String),
    PluginsReloadAll,
    CheckPluginPermissions,
    /// A plugin's custom menu action was triggered
    PluginMenuAction {
        plugin_name: String,
        action: String,
    },
    /// Deferred plugin menu action: lets FLTK paint a "Loading..." state
    /// before the synchronous Lua hook runs (which can take seconds on Windows
    /// when it spawns git status / walks the tree).
    DeferredPluginMenuAction {
        plugin_name: String,
        action: String,
    },
    /// Open the plugin manager dialog
    ShowPluginManager,
    /// Open the plugin settings dialog (Run All Checks config)
    ShowPluginSettings,
    /// Open per-plugin configuration dialog
    ShowPluginConfig(String),
    /// Check for plugin updates (triggers background check)
    CheckPluginUpdates,
    /// Plugin update check completed with results
    PluginUpdatesChecked(Vec<PluginUpdateInfo>),

    // Diagnostics
    DiagnosticsUpdate, // Show what the active document has now (T0271)
    DiagnosticsClear,
    DiagnosticGoto(u32),     // Go to line number (single click)
    DiagnosticOpenDocs(u32), // Open documentation URL (double click)
    DiagnosticsAutoDismiss,  // Auto-dismiss "All checks passed" green bar after timeout

    // Line annotations (gutter + inline highlights)
    AnnotationsUpdate(Vec<LineAnnotation>),
    AnnotationsClear,
    ManualHighlight, // Triggered by Ctrl+Shift+L

    // Toast notifications
    ToastShow(ToastLevel, String),
    ToastHide,

    // Window events

    // Widget API - Split View
    /// Show a split view requested by a plugin
    SplitViewShow {
        session_id: u32,
        plugin_name: String,
        request: SplitViewRequest,
    },
    /// User clicked Accept in split view
    SplitViewAccept(u32),
    /// User clicked Reject in split view
    SplitViewReject(u32),

    // Widget API - Tree View
    /// Show a tree view requested by a plugin
    TreeViewShow {
        session_id: u32,
        plugin_name: String,
        request: TreeViewRequest,
    },
    /// Hide the current tree view
    TreeViewHide(u32),
    /// User clicked a node in the tree view
    TreeViewNodeClicked {
        session_id: u32,
        node_path: Vec<String>,
    },
    /// User expanded a lazy-load node in the tree view
    TreeViewNodeExpanded {
        session_id: u32,
        node_path: Vec<String>,
    },
    /// User triggered a context menu action on a tree node
    TreeViewContextAction {
        session_id: u32,
        action: String,
        node_path: Vec<String>,
        input_text: Option<String>,
        target_path: Option<Vec<String>>,
    },
    /// User typed in the tree view search bar
    TreeViewSearch {
        query: String,
    },

    /// Deferred plugin hooks for large files (run after event loop processes banner)
    DeferredPluginHooks {
        path: String,
        content: String,
    },
    /// Deferred tree view refresh on tab switch (avoids blocking UI for large files)
    DeferredTreeRefresh {
        path: Option<String>,
        content: String,
    },
    /// Show "Loading..." placeholder in tree panel (keeps panel visible during refresh)
    TreeViewLoading,
    /// Deferred session restore (runs after window is shown so UI is visible immediately)
    DeferredSessionRestore,
    /// Open an existing file (plugins, start page; deferred to the next loop turn)
    DeferredOpenFile(String),
    /// Open a file from CLI args (deferred so session restore runs first).
    /// A missing file whose folder exists starts a new document bound to it.
    DeferredOpenCliFile(String),
    /// Jump to a line number from CLI --line flag (deferred after file opens)
    DeferredGotoLine(usize),
    /// User dragged the tree panel divider to resize
    TreeViewResize(i32),

    /// User dragged the split panel divider to resize
    SplitViewResize(i32),

    // Widget API - Terminal View
    /// Show a terminal view requested by a plugin
    TerminalViewShow {
        session_id: u32,
        plugin_name: String,
        request: TerminalViewRequest,
    },
    /// Hide the current terminal view
    TerminalViewHide(u32),
    /// Terminal produced output (signal to drain shared buffer)
    TerminalOutput(Vec<u8>),
    /// Terminal child process exited
    TerminalExited,
    /// User dragged the terminal panel divider to resize
    TerminalViewResize(i32),

    /// Deferred malloc_trim to return freed C++ pages to the OS without blocking UI
    MallocTrim,

    /// MCP request from the TCP server thread
    McpRequest {
        request_id: u64,
        json_rpc_id: serde_json::Value,
        method: String,
        params: serde_json::Value,
    },

    /// User clicked the diff tab in the tab bar
    DiffTabActivate(u32),
    /// Toggle split view between panel and tab display mode
    SplitViewToggleMode(u32),

    // Sessions
    /// Show the session picker dialog
    SessionShowPicker,
    /// Switch to a named session (save current, load target)
    SessionSwitchTo(String),
    /// Open a named session in a new window (spawns new process)
    SessionOpenInNewWindow(String),
    /// Save current session under a new name and switch to it
    SessionSaveAs(String),
    /// Delete a named session
    SessionDelete(String),
    /// Prompt for a name and open a new empty session in a new window
    SessionNewWindow,
}
