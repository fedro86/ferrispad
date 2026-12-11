//! Tree panel UI for displaying hierarchical data.
//!
//! Used for showing file browsers, YAML/JSON viewers, and outline views.
//! Plugin-driven via the Widget API.

use crate::ui::color::fltk_rgb;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use fltk::{
    app::Sender,
    button::Button,
    enums::{Align, Color, ColorDepth, Event, Font, FrameType, Key},
    frame::Frame,
    group::Flex,
    image::RgbImage,
    input::Input,
    menu::MenuButton,
    prelude::*,
    tree::{Tree, TreeItem, TreeReason},
};

use super::color::ThemeRgb;
use super::dialogs::{DialogTheme, SCROLLBAR_SIZE, show_themed_choice, show_themed_input};
use super::divider::{self, DragAxis};
use super::scrollbar::style_scrollbars;
use super::theme::{PanelTheme, Themeable, divider_color_from_bg};
use crate::app::Message;
use crate::app::plugins::widgets::{
    ContextMenuItem, ContextMenuTarget, TreeClickMode, TreeNode, TreeViewRequest,
};

/// Height of the tree panel header: the tab bar's live height, so the two
/// line up at every text size (T0147).
fn header_height() -> i32 {
    super::tab_bar::bar_height()
}

/// Height of the search bar row
const SEARCH_HEIGHT: i32 = 24;

/// Default height of the tree panel
const DEFAULT_HEIGHT: i32 = 200;

/// Placeholder text for the search input (magnifying glass + hint)
const SEARCH_PLACEHOLDER: &str = "\u{1F50D} Find...";

/// Sentinel label used on placeholder children of lazy-load nodes.
const LAZY_PLACEHOLDER_LABEL: &str = "\u{231B}"; // hourglass

/// Tree panel widget for showing hierarchical data
pub struct TreePanel {
    /// The outer container (Flex column)
    pub container: Flex,
    /// Header frame showing title
    header: Frame,
    /// The header's row, as tall as the tab bar beside it (T0147)
    header_row: Flex,
    /// Search row containing the search input
    search_row: Flex,
    /// Search input below header
    search_input: Input,
    /// Tree widget
    tree: Tree,
    /// Refresh button in header
    refresh_btn: Button,
    /// Close button in header
    close_btn: Button,
    /// Message sender
    sender: Sender<Message>,
    /// Current session ID
    session_id: Option<u32>,
    /// Whether panel is currently visible
    visible: bool,
    /// Action to send on node click
    on_click_action: Option<String>,
    /// Whether to require double-click (true) or single-click (false)
    double_click: bool,
    /// Item text color for per-item styling
    item_fg: Color,
    /// Project root path from plugin (for Copy Path and context menu)
    context_path: Option<String>,
    /// Plugin-defined context menu items
    context_menu: Vec<ContextMenuItem>,
    /// Reusable context menu widget (created once, parented to container)
    ctx_menu: MenuButton,
    /// Draggable divider between tree panel and editor (4px, managed externally).
    /// None until `create_divider()` is called from main_window.rs.
    pub divider: Option<Frame>,
    /// Stored root node for search/filter rebuilds
    current_nodes: Option<TreeNode>,
    /// Stored expand depth for search/filter rebuilds
    current_expand_depth: i32,
    /// Whether the current theme is dark (for resolving semantic label colors)
    is_dark: bool,
    /// Current syntax theme background, shared with the context-menu callback
    /// so its input/confirm popups match the theme at click time.
    theme_bg: Rc<Cell<(u8, u8, u8)>>,
    /// Node path of the item being dragged (set on Push, used on Released)
    drag_source_path: Rc<RefCell<Option<Vec<String>>>>,
    /// Whether a drag is in progress (Push captured source, Drag detected movement)
    dragging: Rc<Cell<bool>>,
    /// Set of expanded folder paths (semantic node paths like "src/ui/dialogs").
    /// Maintained via TreeReason::Opened/Closed callbacks. Used to preserve
    /// expansion state across tree rebuilds (refresh, move, rename, etc.).
    expanded_paths: Rc<RefCell<HashSet<String>>>,
    /// The plugin node each tree item stands for (T0175). Actions get the
    /// node's own labels from here, never a path parsed back from the drawn
    /// labels.
    node_refs: NodeRefs,
    /// The tree's open and close icons, in the theme's colors (T0126).
    /// `Fl_Tree` keeps only pointers to them, and a fltk-rs image deletes
    /// its `Fl_Image` with its last handle, so the panel holds them for as
    /// long as the tree draws them.
    expander_icons: Option<(RgbImage, RgbImage)>,
}

/// What a tree item stands for (T0175): the plugin node's path (its labels
/// below the project root, which is `[]`), its own label, and whether it is
/// a folder.
#[derive(Clone)]
struct NodeRef {
    path: Vec<String>,
    name: String,
    is_folder: bool,
}

/// [`NodeRef`]s by tree item address. An item is only looked up while the
/// tree holds it: the map is emptied with the tree (`reset_tree`).
type NodeRefs = Rc<RefCell<HashMap<usize, NodeRef>>>;

fn item_key(item: &TreeItem) -> usize {
    item.as_ptr() as usize
}

/// What the right-click context menu needs, captured when the callbacks are
/// set up for a request.
struct ContextMenuCtx {
    session_id: u32,
    sender: Sender<Message>,
    context_path: Option<String>,
    context_menu: Vec<ContextMenuItem>,
    ctx_menu_ptr: fltk::app::WidgetPtr,
    node_refs: NodeRefs,
}

impl TreePanel {
    /// Follow the tab bar's height after its text size changed (T0147).
    pub fn follow_bar_height(&mut self) {
        self.container.fixed(&self.header_row, header_height());
        self.container.recalc();
    }

    /// Create a new tree panel
    pub fn new(sender: Sender<Message>) -> Self {
        let mut container = Flex::default().column();
        container.set_frame(FrameType::FlatBox);
        container.set_margin(0);
        container.set_pad(0);

        // Header bar with title and close button
        let mut header_row = Flex::default().row();
        header_row.set_frame(FrameType::FlatBox);
        header_row.set_margin(0);
        header_row.set_pad(0);
        header_row.set_color(fltk_rgb(60, 60, 60));

        let mut header = Frame::default();
        header.set_frame(FrameType::FlatBox);
        header.set_color(fltk_rgb(60, 60, 60));
        header.set_label_color(Color::White);
        header.set_label_font(Font::HelveticaBold);
        header.set_label_size(12);
        header.set_align(Align::Left | Align::Inside);
        header.set_label("  Tree View");

        let mut refresh_btn = Button::default().with_size(24, 24).with_label("\u{21BB}");
        refresh_btn.set_frame(FrameType::FlatBox);
        refresh_btn.set_color(fltk_rgb(60, 60, 60));
        refresh_btn.set_label_color(fltk_rgb(180, 180, 180));
        refresh_btn.set_label_size(14);
        refresh_btn.set_tooltip("Refresh");

        let mut close_btn = Button::default().with_size(24, 24).with_label("X");
        close_btn.set_frame(FrameType::FlatBox);
        close_btn.set_color(fltk_rgb(60, 60, 60));
        close_btn.set_label_color(fltk_rgb(180, 180, 180));
        close_btn.set_label_size(11);

        // Title takes remaining space; only buttons are fixed
        header_row.fixed(&refresh_btn, 24);
        header_row.fixed(&close_btn, 24);
        header_row.end();
        container.fixed(&header_row, header_height());

        // Search row (separate from header, below it)
        let mut search_row = Flex::default().row();
        search_row.set_frame(FrameType::FlatBox);
        search_row.set_margin(0);
        search_row.set_pad(0);
        search_row.set_color(fltk_rgb(50, 50, 50));

        let mut search_input = Input::default();
        search_input.set_frame(FrameType::FlatBox);
        search_input.set_color(fltk_rgb(50, 50, 50));
        search_input.set_text_color(fltk_rgb(160, 160, 160));
        search_input.set_text_size(13);
        search_input.set_value(SEARCH_PLACEHOLDER);
        search_input.set_tooltip("Search tree...");

        search_row.end();
        container.fixed(&search_row, SEARCH_HEIGHT);

        // Tree widget
        let mut tree = Tree::default();
        tree.set_frame(FrameType::FlatBox);
        tree.set_color(fltk_rgb(40, 40, 40));
        tree.set_selection_color(fltk_rgb(70, 100, 130));
        tree.set_item_label_fgcolor(fltk_rgb(220, 220, 220));
        tree.set_connector_color(fltk_rgb(100, 100, 100));
        tree.set_margin_left(10);
        tree.set_item_draw_mode(fltk::tree::TreeItemDrawMode::LabelAndWidget);
        tree.set_item_reselect_mode(fltk::tree::TreeItemReselectMode::Always);
        tree.set_select_frame(FrameType::FlatBox);
        tree.set_show_root(false);

        // Reusable context menu — parented to container so Wayland can
        // anchor the popup to our window via xdg_positioner.
        let mut ctx_menu = MenuButton::new(1, 1, 1, 1, None);
        ctx_menu.hide();

        container.end();
        container.hide();

        // Search input callback — placeholder text + search on each key press
        let search_sender = sender;
        let active_text_color = fltk_rgb(220, 220, 220);
        let dim_color = fltk_rgb(160, 160, 160);
        search_input.handle(move |input, ev| {
            match ev {
                Event::Focus => {
                    // Clear placeholder on focus
                    if input.value() == SEARCH_PLACEHOLDER {
                        input.set_value("");
                        input.set_text_color(active_text_color);
                    }
                    false // let FLTK handle focus
                }
                Event::Unfocus => {
                    // Restore placeholder if empty
                    if input.value().is_empty() {
                        input.set_value(SEARCH_PLACEHOLDER);
                        input.set_text_color(dim_color);
                    }
                    false
                }
                Event::KeyUp => {
                    let query = input.value();
                    // Don't search for placeholder text
                    if query != SEARCH_PLACEHOLDER {
                        search_sender.send(Message::TreeViewSearch { query });
                    }
                    false
                }
                _ => false,
            }
        });

        Self {
            container,
            header,
            header_row: header_row.clone(),
            search_row,
            search_input,
            tree,
            refresh_btn,
            close_btn,
            sender,
            session_id: None,
            visible: false,
            on_click_action: None,
            double_click: true,
            item_fg: fltk_rgb(220, 220, 220),
            context_path: None,
            context_menu: Vec::new(),
            ctx_menu,
            divider: None,
            current_nodes: None,
            current_expand_depth: 2,
            is_dark: true,
            theme_bg: Rc::new(Cell::new((30, 30, 30))),
            drag_source_path: Rc::new(RefCell::new(None)),
            dragging: Rc::new(Cell::new(false)),
            expanded_paths: Rc::new(RefCell::new(HashSet::new())),
            node_refs: Rc::new(RefCell::new(HashMap::new())),
            expander_icons: None,
        }
    }

    /// Create the draggable divider widget. Must be called within the parent
    /// Flex group (content_row) so the divider is properly parented.
    /// Call this after inserting the tree panel container into the layout.
    pub fn create_divider(&mut self, sender: Sender<Message>) {
        self.divider = Some(divider::new_divider(
            sender,
            DragAxis::X,
            Message::TreeViewResize,
        ));
    }

    /// Get a reference to the container widget for layout
    pub fn widget(&self) -> &Flex {
        &self.container
    }

    /// Convert a semantic node path (e.g., ["src", "ui"]) to a key for the
    /// expanded_paths set.
    fn node_path_key(node_path: &[String]) -> String {
        node_path.join("/")
    }

    /// Show the tree panel with content from a plugin request
    pub fn show_request(&mut self, session_id: u32, request: &TreeViewRequest) {
        // On first show, clear expanded_paths so it gets populated from expand_depth.
        // On refresh (already visible), keep the existing set.
        if !self.visible {
            self.expanded_paths.borrow_mut().clear();
        }

        self.session_id = Some(session_id);
        self.on_click_action = request.on_click_action.clone();
        self.double_click = request.click_mode == TreeClickMode::DoubleClick;
        self.context_path = request.context_path.clone();
        self.context_menu = request.context_menu.clone();

        // Store root node for search/filter rebuilds
        self.current_nodes = request.root.clone();
        self.current_expand_depth = request.expand_depth;
        self.search_input.set_value(SEARCH_PLACEHOLDER);
        self.search_input.set_text_color(fltk_rgb(160, 160, 160));

        // Update header title
        if !request.title.is_empty() {
            self.header.set_label(&format!(
                "  {}",
                super::dialogs::plugin_text_label(&request.title)
            ));
        } else {
            self.header.set_label("  Tree View");
        }

        // Clear existing tree and color tracking
        self.reset_tree();

        // Populate tree from root node
        if let Some(ref root) = request.root {
            self.add_tree_node(None, &[], root, request.expand_depth, 0);
        }

        // Set up callbacks
        self.setup_callbacks(session_id);

        // Show the panel
        self.container.show();
        self.visible = true;
        self.container.redraw();
    }

    /// Show a "Loading..." placeholder in the tree panel.
    /// Keeps the panel visible (no hide/show flash) while new content is being prepared.
    pub fn show_loading(&mut self) {
        self.header.set_label("  Loading...");
        self.reset_tree();
        self.container.redraw();
    }

    /// Resolve a semantic label color name to an FLTK Color, theme-aware.
    fn resolve_label_color(&self, name: &str) -> Option<Color> {
        readable_git_label_rgb(name, self.is_dark, self.theme_bg.get())
            .map(|(r, g, b)| fltk_rgb(r, g, b))
    }

    /// Empty the tree, keeping FLTK's hidden root item, so every node can be
    /// inserted under its parent item with its literal label (T0175).
    /// `Tree::clear` deletes the root too, and only the path-parsing
    /// `Tree::add` recreates it. Deleting an item resets the tree's focus if
    /// it was that item; `_lastselect` is only read in multi-select mode,
    /// and this tree is single-select.
    fn reset_tree(&mut self) {
        if let Some(root) = self.tree.root() {
            self.tree.clear_children(&root);
        }
        self.node_refs.borrow_mut().clear();
    }

    /// Insert `node`'s item, with its literal label, as the last child of
    /// `parent` (`None`: the tree's root, for the project root node), and
    /// record what it stands for. `parent_path` is the parent node's path.
    /// `Tree::add` is never used for a node: it reads its argument as a path,
    /// so `/` would split a label and a backslash would be dropped (T0175).
    fn insert_node(
        &mut self,
        parent: Option<&TreeItem>,
        parent_path: &[String],
        node: &TreeNode,
    ) -> Option<(TreeItem, Vec<String>)> {
        let parent = match parent {
            Some(item) => item.clone(),
            None => self.tree.root()?,
        };
        let label = format!("{}{}", icon_prefix(node), node.label);
        let mut item = self.tree.insert(&parent, &label, parent.children())?;
        let custom_color = node
            .label_color
            .as_deref()
            .and_then(|name| self.resolve_label_color(name));
        item.set_label_fgcolor(custom_color.unwrap_or(self.item_fg));
        // The project root node is `[]`; below it, each node adds its label.
        let path = if parent.is_root() {
            Vec::new()
        } else {
            let mut path = parent_path.to_vec();
            path.push(node.label.clone());
            path
        };
        self.node_refs.borrow_mut().insert(
            item_key(&item),
            NodeRef {
                path: path.clone(),
                name: node.label.clone(),
                is_folder: icon_prefix(node) == FOLDER_ICON || node.has_children() || node.lazy,
            },
        );
        Some((item, path))
    }

    /// Add a node to the tree recursively, under `parent` (see
    /// [`Self::insert_node`]).
    fn add_tree_node(
        &mut self,
        parent: Option<&TreeItem>,
        parent_path: &[String],
        node: &TreeNode,
        expand_depth: i32,
        current_depth: i32,
    ) {
        let Some((mut item, path)) = self.insert_node(parent, parent_path, node) else {
            return;
        };
        let semantic_key = Self::node_path_key(&path);

        // Decide expansion: if expanded_paths is populated (refresh),
        // use it; otherwise fall back to expand_depth (first show).
        let has_saved_state = !self.expanded_paths.borrow().is_empty();
        let should_expand = if !node.has_children() {
            false
        } else if has_saved_state {
            self.expanded_paths.borrow().contains(&semantic_key)
        } else if expand_depth < 0 {
            true // -1 means expand all
        } else {
            current_depth < expand_depth
        };

        if should_expand {
            item.open();
            self.expanded_paths.borrow_mut().insert(semantic_key);
        } else {
            item.close();
        }

        // Add children recursively, or a placeholder for lazy nodes
        if node.lazy && node.children.is_empty() {
            // Lazy node: a placeholder child (not in `node_refs`) so FLTK
            // shows the expand arrow.
            self.tree.insert(&item, LAZY_PLACEHOLDER_LABEL, 0);
        } else {
            for child in &node.children {
                self.add_tree_node(Some(&item), &path, child, expand_depth, current_depth + 1);
            }
        }

        // Re-apply open state after children are added (FLTK may reset
        // the state when children are added to a closed node)
        if should_expand && node.has_children() {
            item.open();
        }
    }

    /// The node path of the currently selected tree item (see
    /// [`Self::node_path_for_item`]).
    fn selected_node_path(node_refs: &NodeRefs, tree: &Tree) -> Option<Vec<String>> {
        let item = tree.first_selected_item()?;
        Self::node_path_for_item(node_refs, &item)
    }

    /// The path of the plugin node `item` stands for (`[]` for the project
    /// root), or `None` for an item that is no node (a lazy placeholder).
    fn node_path_for_item(node_refs: &NodeRefs, item: &TreeItem) -> Option<Vec<String>> {
        node_refs
            .borrow()
            .get(&item_key(item))
            .map(|node| node.path.clone())
    }

    /// Set up tree callbacks
    fn setup_callbacks(&mut self, session_id: u32) {
        let sender = self.sender;
        let on_click_action = self.on_click_action.clone();
        let double_click = self.double_click;

        // Tree callback — activate on click + track expand/collapse
        let expanded_paths = self.expanded_paths.clone();
        let node_refs = self.node_refs.clone();
        self.tree.set_callback(move |tree| {
            let reason = tree.callback_reason();

            // Track user-initiated expand/collapse for state preservation
            if reason == TreeReason::Opened || reason == TreeReason::Closed {
                if let Some(item) = tree.callback_item()
                    && let Some(node_path) = Self::node_path_for_item(&node_refs, &item)
                {
                    let key = Self::node_path_key(&node_path);
                    if reason == TreeReason::Opened {
                        expanded_paths.borrow_mut().insert(key.clone());
                        // Check if this node has a lazy placeholder child
                        // (the placeholder is the one child that is no node)
                        if let Some(first_child) = item.next()
                            && first_child.parent().as_ref() == Some(&item)
                        {
                            let placeholder =
                                !node_refs.borrow().contains_key(&item_key(&first_child));
                            if placeholder {
                                sender.send(Message::TreeViewNodeExpanded {
                                    session_id,
                                    node_path,
                                });
                            }
                        }
                    } else {
                        expanded_paths.borrow_mut().remove(&key);
                    }
                }
                return;
            }

            let activate = if double_click {
                reason == TreeReason::Reselected && fltk::app::event_clicks()
            } else {
                reason == TreeReason::Selected
            };
            if activate
                && let Some(path) = Self::selected_node_path(&node_refs, tree)
                && on_click_action.is_some()
            {
                sender.send(Message::TreeViewNodeClicked {
                    session_id,
                    node_path: path,
                });
            }
        });

        // Drag-and-drop + Enter key + right-click context menu + color re-apply
        let sender2 = self.sender;
        let on_click_action2 = self.on_click_action.clone();
        let ctx = ContextMenuCtx {
            session_id,
            sender: self.sender,
            context_path: self.context_path.clone(),
            context_menu: self.context_menu.clone(),
            ctx_menu_ptr: self.ctx_menu.as_widget_ptr(),
            node_refs: self.node_refs.clone(),
        };
        let drag_source = self.drag_source_path.clone();
        let dragging = self.dragging.clone();
        let theme_bg = self.theme_bg.clone();
        let node_refs2 = self.node_refs.clone();
        self.tree.handle(move |tree, ev| {
            match ev {
                // Left-click: record potential drag source BEFORE FLTK processes
                Event::Push if fltk::app::event_button() == 1 => {
                    // Capture the item under the mouse as potential drag source
                    let item = tree.find_clicked(true);
                    if let Some(ref it) = item {
                        *drag_source.borrow_mut() = Self::node_path_for_item(&node_refs2, it);
                    } else {
                        *drag_source.borrow_mut() = None;
                    }
                    dragging.set(false);

                    false // let FLTK handle normal selection
                }

                // Right-click context menu
                Event::Push if fltk::app::event_button() == 3 => {
                    Self::show_context_menu(tree, &ctx, theme_bg.get());
                    true
                }

                // Mouse movement with button held: mark as dragging
                Event::Drag => {
                    if drag_source.borrow().is_some() {
                        dragging.set(true);
                    }
                    false // don't consume — let FLTK handle scroll etc.
                }

                // Mouse released: if dragging, detect drop target and send move
                Event::Released if dragging.get() => {
                    dragging.set(false);
                    let source_node_path = drag_source.borrow_mut().take();

                    if let Some(source_node_path) = source_node_path
                        && !source_node_path.is_empty()
                    {
                        // Find the item under the mouse at drop time
                        let target_node_path = match tree.find_clicked(true) {
                            Some(ref item) => match Self::node_path_for_item(&node_refs2, item) {
                                Some(path) => path,
                                // A placeholder is no node: nothing to drop on.
                                None => return false,
                            },
                            None => vec![], // Dropped on empty area → project root
                        };

                        // Don't move onto self
                        if source_node_path != target_node_path {
                            sender2.send(Message::TreeViewContextAction {
                                session_id,
                                action: "move".to_string(),
                                node_path: source_node_path,
                                input_text: None,
                                target_path: Some(target_node_path),
                            });
                            return true;
                        }
                    }
                    false
                }

                // Normal release (no drag): clear source
                Event::Released => {
                    *drag_source.borrow_mut() = None;
                    false
                }

                // Enter key — open selected file
                Event::KeyDown if fltk::app::event_key() == Key::Enter => {
                    if let Some(path) = Self::selected_node_path(&node_refs2, tree)
                        && on_click_action2.is_some()
                    {
                        sender2.send(Message::TreeViewNodeClicked {
                            session_id,
                            node_path: path,
                        });
                        return true;
                    }
                    false
                }

                _ => false,
            }
        });

        // Refresh button callback — re-scan the same folder, don't re-detect project root
        let sender3 = self.sender;
        self.refresh_btn.set_callback(move |_| {
            sender3.send(Message::TreeViewContextAction {
                session_id,
                action: "refresh".to_string(),
                node_path: vec![],
                input_text: None,
                target_path: None,
            });
        });

        // Close button callback
        let sender4 = self.sender;
        self.close_btn.set_callback(move |_| {
            sender4.send(Message::TreeViewHide(session_id));
        });
    }

    /// Fill the context menu with one flat item per definition, its label
    /// drawn literally (no submenu from a '/', no divider from a leading
    /// '_', no shortcut from a '&'), and return the definitions in menu
    /// order: the n-th item is the n-th returned (T0175). A definition FLTK
    /// merges into an earlier item gets none ([`crate::ui::menu::add_literal_items`]).
    fn fill_context_menu<'a>(
        menu: &mut MenuButton,
        items: &[&'a ContextMenuItem],
    ) -> Vec<&'a ContextMenuItem> {
        let labels: Vec<&str> = items.iter().map(|d| d.label.as_str()).collect();
        crate::ui::menu::add_literal_items(menu, &labels)
            .into_iter()
            .map(|i| items[i])
            .collect()
    }

    /// Show the right-click context menu built from plugin-defined items.
    /// Uses a pre-created MenuButton (parented to the container) for reliable
    /// Wayland popup positioning via xdg_positioner.
    fn show_context_menu(tree: &mut Tree, ctx: &ContextMenuCtx, theme_bg: (u8, u8, u8)) {
        let ContextMenuCtx {
            session_id,
            sender,
            context_path,
            context_menu,
            ctx_menu_ptr,
            node_refs,
        } = ctx;
        let (session_id, sender, ctx_menu_ptr) = (*session_id, *sender, *ctx_menu_ptr);
        // No menu items defined by plugin — do nothing
        if context_menu.is_empty() {
            return;
        }

        // Capture event coordinates before any other FLTK calls
        let mx = fltk::app::event_x();
        let my = fltk::app::event_y();

        // Find item under mouse and select it (visual feedback)
        let clicked_item = tree.find_clicked(true);
        if let Some(ref item) = clicked_item {
            tree.set_item_focus(item);
            let _ = tree.select_only(item, false);
        }

        // What the clicked item stands for: a node, or (placeholder, empty
        // area) nothing.
        let clicked_node = clicked_item
            .as_ref()
            .and_then(|item| node_refs.borrow().get(&item_key(item)).cloned());
        let (node_path, item_name, is_folder) = match &clicked_node {
            Some(node) => (node.path.clone(), node.name.clone(), node.is_folder),
            None => (vec![], String::new(), false),
        };

        // Determine click target for filtering
        let click_target = match &clicked_node {
            Some(_) if is_folder => ContextMenuTarget::Folder,
            Some(_) => ContextMenuTarget::File,
            None => ContextMenuTarget::Empty,
        };

        // Build full path for clipboard actions
        let full_path = context_path.as_ref().map(|root| {
            if node_path.is_empty() {
                root.clone()
            } else {
                format!("{}/{}", root, node_path.join("/"))
            }
        });

        // Filter visible items for the clicked target type
        let visible_items: Vec<&ContextMenuItem> = context_menu
            .iter()
            .filter(|item_def| {
                item_def.target == click_target || item_def.target == ContextMenuTarget::All
            })
            .filter(|item_def| {
                // Skip clipboard items when there's no context_path
                !item_def.clipboard || full_path.is_some()
            })
            .collect();

        if visible_items.is_empty() {
            return;
        }

        // SAFETY: ctx_menu_ptr is a valid MenuButton widget pointer created in
        // the constructor and stored for the lifetime of this panel. We reuse it
        // (rather than creating a new one) so Wayland can anchor the popup.
        let mut menu = unsafe { MenuButton::from_widget_ptr(ctx_menu_ptr) };
        menu.clear();
        menu.resize(mx, my, 1, 1);
        let menu_items = Self::fill_context_menu(&mut menu, &visible_items);

        // popup() returns the chosen MenuItem (if any); value() is its index.
        let chosen = menu.popup();

        // Match the chosen item back to its definition by position (two
        // definitions may share a label) and dispatch.
        if chosen.is_some() {
            let index = usize::try_from(menu.value()).ok();
            if let Some(item_def) = index.and_then(|i| menu_items.get(i)) {
                if item_def.clipboard {
                    if let Some(ref fp) = full_path {
                        crate::app::infrastructure::platform::copy_to_clipboard(fp);
                    }
                } else if let Some(ref prompt) = item_def.input_prompt {
                    let prefill = if item_def.input_prefill_node_name {
                        &item_name
                    } else {
                        ""
                    };
                    if let Some(input) =
                        show_themed_input(theme_bg, &item_def.label, prompt, prefill)
                    {
                        let input = input.trim().to_string();
                        if !input.is_empty() {
                            sender.send(Message::TreeViewContextAction {
                                session_id,
                                action: item_def.action.clone(),
                                node_path: node_path.clone(),
                                input_text: Some(input),
                                target_path: None,
                            });
                        }
                    }
                } else if let Some(ref prompt) = item_def.confirm_prompt {
                    let choice =
                        show_themed_choice(theme_bg, &item_def.label, prompt, "Cancel", "OK", "");
                    if choice == Some(1) {
                        sender.send(Message::TreeViewContextAction {
                            session_id,
                            action: item_def.action.clone(),
                            node_path: node_path.clone(),
                            input_text: None,
                            target_path: None,
                        });
                    }
                } else {
                    // Plain action — send immediately
                    sender.send(Message::TreeViewContextAction {
                        session_id,
                        action: item_def.action.clone(),
                        node_path: node_path.clone(),
                        input_text: None,
                        target_path: None,
                    });
                }
            }
        }
    }

    /// Hide the tree panel
    /// The node path each visible tree item hands to the plugin's actions
    /// (click, context menu, expand), in tree order. For the main-thread
    /// checks (T0175).
    #[doc(hidden)]
    pub fn item_node_paths(&self) -> Vec<Vec<String>> {
        let mut paths = Vec::new();
        let mut item = self.tree.first();
        while let Some(it) = item {
            if !it.is_root()
                && let Some(path) = Self::node_path_for_item(&self.node_refs, &it)
            {
                paths.push(path);
            }
            item = it.next();
        }
        paths
    }

    pub fn hide(&mut self) {
        self.container.hide();
        self.visible = false;
        self.session_id = None;
        self.reset_tree();
        self.on_click_action = None;
        self.double_click = true;
        self.context_path = None;
        self.context_menu.clear();
        self.current_nodes = None;
        self.search_input.set_value(SEARCH_PLACEHOLDER);
        self.search_input.set_text_color(fltk_rgb(160, 160, 160));
        *self.drag_source_path.borrow_mut() = None;
        self.dragging.set(false);
        self.expanded_paths.borrow_mut().clear();
    }

    /// Check if the panel is visible
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Default width when shown in left/right position
    pub const DEFAULT_WIDTH: i32 = 250;

    /// Get the current panel height for flex layout (bottom position)
    pub fn current_height(&self) -> i32 {
        if self.visible {
            header_height() + SEARCH_HEIGHT + DEFAULT_HEIGHT
        } else {
            0
        }
    }

    /// Get the current panel width for flex layout (left/right position)
    pub fn current_width(&self) -> i32 {
        if self.visible { Self::DEFAULT_WIDTH } else { 0 }
    }

    /// Apply search filter to the tree. Rebuilds the tree showing only matching nodes.
    pub fn apply_search(&mut self, query: &str) {
        let root = match &self.current_nodes {
            Some(r) => r.clone(),
            None => return,
        };

        self.reset_tree();

        if query.is_empty() {
            // Restore full tree
            self.add_tree_node(None, &[], &root, self.current_expand_depth, 0);
        } else {
            let query_lower = query.to_lowercase();
            // Build filtered tree showing only matching nodes and their ancestors
            self.add_filtered_tree_node(None, &[], &root, &query_lower, 0);
        }

        self.tree.redraw();
    }

    /// Recursively check if any node in the subtree matches the query
    fn node_subtree_matches(node: &TreeNode, query: &str) -> bool {
        if node.label.to_lowercase().contains(query) {
            return true;
        }
        node.children
            .iter()
            .any(|child| Self::node_subtree_matches(child, query))
    }

    /// Add a filtered tree node — only includes subtrees containing matches.
    /// All matching nodes and their ancestors are shown; matches are expanded.
    #[allow(clippy::only_used_in_recursion)]
    fn add_filtered_tree_node(
        &mut self,
        parent: Option<&TreeItem>,
        parent_path: &[String],
        node: &TreeNode,
        query: &str,
        current_depth: i32,
    ) {
        let self_matches = node.label.to_lowercase().contains(query);
        let children_match: Vec<bool> = node
            .children
            .iter()
            .map(|c| Self::node_subtree_matches(c, query))
            .collect();
        let any_child_matches = children_match.iter().any(|&m| m);

        // Skip this subtree entirely if nothing matches
        if !self_matches && !any_child_matches {
            return;
        }

        let Some((mut item, path)) = self.insert_node(parent, parent_path, node) else {
            return;
        };
        // Expand nodes that have matching descendants
        item.open();

        // Recurse only into children that have matches
        for (i, child) in node.children.iter().enumerate() {
            if self_matches || children_match[i] {
                self.add_filtered_tree_node(Some(&item), &path, child, query, current_depth + 1);
            }
        }
    }
}

impl TreePanel {
    /// Give the tree open and close icons in `colors` (T0126), replacing
    /// the previous ones only once the tree points at the new.
    fn set_expander_icons(&mut self, colors: ExpanderColors) {
        let icon = |plus| {
            RgbImage::new(
                &expander_pixels(plus, colors),
                EXPANDER_SIZE as i32,
                EXPANDER_SIZE as i32,
                ColorDepth::Rgb8,
            )
            .ok()
        };
        let (Some(open), Some(close)) = (icon(true), icon(false)) else {
            return;
        };
        let previous = self.expander_icons.replace((open, close));
        if let Some((open, close)) = &self.expander_icons {
            self.tree.set_open_icon(Some(open.clone()));
            self.tree.set_close_icon(Some(close.clone()));
        }
        drop(previous);
    }
}

/// The side of the tree's open/close box: FLTK's own default
/// (`Fl_System_Driver::tree_draw_expando_button`, `Fl_Tree_Prefs.cxx`).
const EXPANDER_SIZE: usize = 11;

/// The colors of the open/close box (T0126), from the panel's theme.
#[derive(Clone, Copy)]
struct ExpanderColors {
    /// Inside the box: the tree's background.
    fill: (u8, u8, u8),
    /// The 1 px border: the tree's connector color.
    outline: (u8, u8, u8),
    /// The "+" or "−": the item text color.
    sign: (u8, u8, u8),
}

/// RGB pixels of the open/close box, drawn as FLTK draws its default
/// (`tree_draw_expando_button`): an 11×11 box with a 1 px border, a
/// horizontal bar from x 3 to 7 on row 5, and for the "+" (`plus`, the icon
/// that opens a closed item) a vertical bar from y 3 to 7 on column 5. Only
/// the colors are the theme's.
fn expander_pixels(plus: bool, colors: ExpanderColors) -> Vec<u8> {
    let mut px = Vec::with_capacity(EXPANDER_SIZE * EXPANDER_SIZE * 3);
    let last = EXPANDER_SIZE - 1;
    for y in 0..EXPANDER_SIZE {
        for x in 0..EXPANDER_SIZE {
            let border = x == 0 || y == 0 || x == last || y == last;
            let bar = (y == 5 && (3..=7).contains(&x)) || (plus && x == 5 && (3..=7).contains(&y));
            let (r, g, b) = if border {
                colors.outline
            } else if bar {
                colors.sign
            } else {
                colors.fill
            };
            px.extend([r, g, b]);
        }
    }
    px
}

impl Themeable for TreePanel {
    /// Apply theme colors derived from the syntax theme background.
    /// Uses DialogTheme for consistent color derivation across the app.
    fn apply_theme(&mut self, panel_theme: PanelTheme) {
        let PanelTheme {
            is_dark,
            bg: theme_bg,
        } = panel_theme;
        self.is_dark = is_dark;
        self.theme_bg.set(theme_bg);
        let theme = DialogTheme::from_theme_bg(theme_bg);
        let editor = ThemeRgb::from_tuple(theme_bg);

        if let Some(ref mut div) = self.divider {
            div.set_color(divider_color_from_bg(theme_bg));
        }

        // Tree background matches the editor background
        self.tree.set_color(editor.to_fltk());

        // Header uses the dialog background (a slightly muted editor background)
        self.header.set_color(theme.bg);
        self.header.set_label_color(theme.text);
        self.refresh_btn.set_color(theme.bg);
        self.refresh_btn.set_label_color(theme.text_dim);
        self.close_btn.set_color(theme.bg);
        self.close_btn.set_label_color(theme.text_dim);

        // Search row background matches header
        self.search_row.set_color(theme.bg);

        // Search input styling
        let search_bg = if theme.is_dark() {
            editor.lighten(0.05)
        } else {
            editor.darken(0.95)
        }
        .to_fltk();
        self.search_input.set_color(search_bg);
        self.search_input.set_frame(FrameType::FlatBox);
        // Update text color: dim for placeholder, normal for active search
        if self.search_input.value() == SEARCH_PLACEHOLDER {
            self.search_input.set_text_color(theme.text_dim);
        } else {
            self.search_input.set_text_color(theme.text);
        }

        // Selected row: a soft band (1.5:1) on which a file's name keeps its
        // git color (T0104).
        crate::ui::theme::style_panel_selection(&mut self.tree, theme_bg);
        self.tree.set_select_frame(FrameType::FlatBox);

        // Item text color
        self.item_fg = theme.text;
        self.tree.set_item_label_fgcolor(theme.text);

        // Re-build tree from stored nodes so label_color is re-resolved for the new theme.
        // Falls back to iterating items if no stored nodes (shouldn't happen).
        if let Some(ref root) = self.current_nodes.clone() {
            self.reset_tree();
            self.add_tree_node(None, &[], root, self.current_expand_depth, 0);
        } else {
            let fg = self.item_fg;
            let mut item = self.tree.first();
            while let Some(mut it) = item {
                it.set_label_fgcolor(fg);
                item = it.next();
            }
        }
        self.tree.set_connector_color(theme.text_dim);
        // FLTK's default open/close box fills with the global
        // FL_BACKGROUND2_COLOR (white) and draws its sign in the global
        // foreground, light on a dark menu: on dark themes the sign vanished
        // (T0126). macOS draws a triangle on the tree's background instead.
        if !cfg!(target_os = "macos") {
            self.set_expander_icons(ExpanderColors {
                fill: theme_bg,
                outline: theme.text_dim.to_rgb(),
                sign: theme.text.to_rgb(),
            });
        }

        // Style context menu to match the main menu bar
        let mc = super::theme::menu_colors_from_bg(theme_bg);
        self.ctx_menu.set_frame(FrameType::FlatBox);
        self.ctx_menu.set_down_frame(FrameType::FlatBox);
        self.ctx_menu.set_text_size(fltk::app::font_size());
        self.ctx_menu.set_color(mc.color);
        self.ctx_menu.set_text_color(mc.text_color);
        self.ctx_menu.set_selection_color(mc.selection_color);

        // Style scrollbars to match the editor (Tree inherits Fl_Group)
        self.tree.set_scrollbar_size(SCROLLBAR_SIZE);
        style_scrollbars(&self.tree, theme.scroll_track, theme.scroll_thumb);
    }

    /// Re-themed by its show path, so a hidden panel is skipped.
    fn wants_retheme(&self) -> bool {
        self.is_visible()
    }
}

/// Label prefix for a folder (or any node with children and no icon hint).
const FOLDER_ICON: &str = "\u{1F4C1} ";
/// Label prefix for a leaf node with no icon hint.
const FILE_ICON: &str = "\u{1F4C4} ";

/// Icon hint (`TreeNode::icon`) → label prefix. The single source of truth for
/// the icons both tree builders draw.
const ICON_PREFIXES: [(&str, &str); 5] = [
    ("folder", FOLDER_ICON),
    ("file", FILE_ICON),
    ("error", "\u{274C} "),   // Red X
    ("warning", "\u{26A0} "), // Warning
    ("info", "\u{2139} "),    // Info
];

/// Label prefix for a tree node, shared by the normal and the filtered tree
/// builders so the two views can never disagree on a node's icon.
///
/// - A known hint maps through `ICON_PREFIXES`.
/// - Any other hint, notably `"none"` (YAML/JSON structured data), gets no icon.
/// - No hint: folder if the node has children, file otherwise.
fn icon_prefix(node: &TreeNode) -> &'static str {
    match node.icon.as_deref() {
        Some(hint) => ICON_PREFIXES
            .iter()
            .find(|(name, _)| *name == hint)
            .map_or("", |(_, prefix)| prefix),
        None if node.has_children() => FOLDER_ICON,
        None => FILE_ICON,
    }
}

/// The RGB of a semantic tree label color (git status), for a dark or light
/// theme; `None` for an unknown name.
pub fn git_label_rgb(name: &str, is_dark: bool) -> Option<(u8, u8, u8)> {
    Some(if is_dark {
        match name {
            "modified" => (229, 192, 123),
            "added" | "untracked" => (152, 195, 121),
            "conflict" => (224, 108, 117),
            "ignored" => (120, 120, 120),
            _ => return None,
        }
    } else {
        match name {
            "modified" => (190, 140, 40),
            "added" | "untracked" => (60, 140, 50),
            "conflict" => (190, 50, 50),
            "ignored" => (160, 160, 160),
            _ => return None,
        }
    })
}

/// Minimum WCAG contrast of a git-status label on the tree (AA text).
const GIT_LABEL_CONTRAST: f64 = 4.5;

/// The git-status color drawn on a tree with background `tree_bg` (T0109):
/// [`git_label_rgb`], unchanged where it already reads at
/// [`GIT_LABEL_CONTRAST`], otherwise stepped in lightness only (its hue
/// kept) until it does, by the shared `push_to_contrast` rule.
pub fn readable_git_label_rgb(
    name: &str,
    is_dark: bool,
    tree_bg: (u8, u8, u8),
) -> Option<(u8, u8, u8)> {
    use crate::ui::color::push_to_contrast;
    let base = ThemeRgb::from_tuple(git_label_rgb(name, is_dark)?);
    let bg = ThemeRgb::from_tuple(tree_bg);
    Some(push_to_contrast(base, bg, GIT_LABEL_CONTRAST, bg.brightness() < 128).to_tuple())
}

/// FLTK widget checks that must run on the process main thread (T0089):
/// called by `tests/fltk_main_thread.rs`; not part of the public API.
#[doc(hidden)]
pub mod main_thread_checks {
    use super::*;
    use crate::app::domain::settings::SyntaxTheme;
    use crate::app::plugins::widgets::{TreeNode, TreeViewRequest};
    use crate::ui::color::wcag_contrast;

    fn node(label: &str, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            label: label.to_string(),
            children,
            ..TreeNode::default()
        }
    }

    /// T0175: a plugin's node label is one node, drawn and handed back exactly.
    /// `Fl_Tree::add` reads a path, so "a/b" became two nodes and "c\\d" lost
    /// its backslash; a node named "ROOT" was dropped from its children's
    /// paths, and a label starting with an icon lost it. Each of these made a
    /// tree action (click, context menu) target another node than the one
    /// the user picked.
    pub fn tree_node_labels_are_literal() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let win = fltk::window::Window::default().with_size(300, 400);
        let mut panel = TreePanel::new(sender);
        win.end();
        let root = node(
            "project",
            vec![
                node("a/b", vec![]),
                node("c\\d", vec![]),
                node("ROOT", vec![node("inner", vec![])]),
                node("\u{1F4C4} x", vec![]),
                node("e/../f", vec![node("g", vec![])]),
            ],
        );
        panel.show_request(
            1,
            &TreeViewRequest {
                root: Some(root),
                expand_depth: -1,
                ..TreeViewRequest::default()
            },
        );
        let got = panel.item_node_paths();
        let want: Vec<Vec<String>> = [
            vec![],
            vec!["a/b"],
            vec!["c\\d"],
            vec!["ROOT"],
            vec!["ROOT", "inner"],
            vec!["\u{1F4C4} x"],
            vec!["e/../f"],
            vec!["e/../f", "g"],
        ]
        .iter()
        .map(|p| p.iter().map(|s| s.to_string()).collect())
        .collect();
        assert_eq!(
            got, want,
            "each plugin node must be one item with its own path"
        );
        panel.hide();
        drop(win);
    }

    /// T0175: a plugin's context-menu labels are one item each, in order, drawn
    /// as written: a '/' made a submenu, a '&' an underlined shortcut, so
    /// the menu showed other entries than the plugin defined, and the chosen
    /// one was matched back by its (changed) label.
    pub fn tree_context_menu_items_are_literal() {
        // FLTK sees "R&D" and "RD" as one item ('&' is ignored when it
        // compares labels), and a tab is drawn as a space.
        let labels = [
            "Copy/Move",
            "R&D",
            "RD",
            "_hidden",
            "a\\b",
            "Mail@home",
            "a\tb",
            "a b",
            "Copy/Move",
        ];
        let defs: Vec<ContextMenuItem> = labels
            .iter()
            .map(|l| ContextMenuItem {
                label: l.to_string(),
                action: "a".to_string(),
                target: ContextMenuTarget::All,
                input_prompt: None,
                confirm_prompt: None,
                input_prefill_node_name: false,
                clipboard: false,
            })
            .collect();
        let refs: Vec<&ContextMenuItem> = defs.iter().collect();
        let mut menu = MenuButton::default();
        let shown = TreePanel::fill_context_menu(&mut menu, &refs);
        // One item per label FLTK tells apart, in order (no submenus).
        let items: Vec<String> = (0..menu.size())
            .filter_map(|i| menu.at(i))
            .filter_map(|item| item.label())
            .collect();
        let kept = ["Copy/Move", "R&D", "_hidden", "a\\b", "Mail@home", "a\tb"];
        let drawn: Vec<String> = kept
            .iter()
            .map(|l| crate::ui::menu::escape_label_text(&l.replace('\t', " ")))
            .collect();
        assert_eq!(
            items, drawn,
            "one literal menu item per definition, in order"
        );
        // The n-th item is the n-th returned definition.
        let shown: Vec<&str> = shown.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(shown, kept, "the n-th item is the n-th returned definition");
    }

    /// The colors of the open/close box's sign and fill as the tree draws
    /// them. With an icon set, they are the icon's own pixels (the sign
    /// crosses the center, the fill is inside the outline). Without one,
    /// FLTK draws its default (`tree_draw_expando_button`): off macOS the
    /// sign in `FL_FOREGROUND_COLOR` on `FL_BACKGROUND2_COLOR`, on macOS a
    /// triangle in `FL_FOREGROUND_COLOR` on the tree's background.
    fn drawn_expander(tree: &Tree, open: bool) -> ((u8, u8, u8), (u8, u8, u8)) {
        let icon = if open {
            tree.open_icon()
        } else {
            tree.close_icon()
        };
        if let Some(icon) = icon {
            let w = icon.data_w() as usize;
            let px = icon.to_rgb_data();
            let at = |x: usize, y: usize| {
                let i = (y * w + x) * 3;
                (px[i], px[i + 1], px[i + 2])
            };
            return (at(5, 5), at(2, 2));
        }
        let fill = if cfg!(target_os = "macos") {
            tree.color().to_rgb()
        } else {
            Color::Background2.to_rgb()
        };
        (Color::Foreground.to_rgb(), fill)
    }

    /// T0126: on every built-in theme, in dark and light mode, the tree's
    /// open and close boxes show their sign: at least 3:1 against the fill
    /// (WCAG, non-text). On master the dark themes drew a light sign on
    /// FLTK's white default box.
    pub fn tree_expanders_read_on_every_theme() {
        let (sender, _receiver) = fltk::app::channel::<Message>();
        let mut panel = TreePanel::new(sender);
        let mut failures = Vec::new();
        for theme in SyntaxTheme::all() {
            for is_dark in [true, false] {
                let panel_theme = PanelTheme {
                    is_dark,
                    bg: theme.background(),
                };
                panel.apply_theme(panel_theme);
                // As `dispatch::retheme_panels` does after every panel.
                let (r, g, b) = crate::ui::theme::menu_foreground(panel_theme);
                fltk::app::foreground(r, g, b);
                for open in [true, false] {
                    let (sign, fill) = drawn_expander(&panel.tree, open);
                    let ratio = wcag_contrast(sign, fill);
                    if ratio < 3.0 {
                        failures.push(format!(
                            "{theme:?} (dark mode {is_dark}) {} box: sign {sign:?} on {fill:?} is {ratio:.2}:1",
                            if open { "open" } else { "close" }
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T0126: the open/close icons keep FLTK's default box (11×11, 1 px
    /// border, a 5 px bar on row 5, and for "+" a 5 px bar on column 5);
    /// only the colors come from the theme.
    #[test]
    fn expander_icons_keep_fltks_geometry() {
        let colors = ExpanderColors {
            fill: (1, 1, 1),
            outline: (2, 2, 2),
            sign: (3, 3, 3),
        };
        let draw = |plus| {
            let px = expander_pixels(plus, colors);
            assert_eq!(px.len(), EXPANDER_SIZE * EXPANDER_SIZE * 3);
            (0..EXPANDER_SIZE)
                .map(|y| {
                    (0..EXPANDER_SIZE)
                        .map(|x| match px[(y * EXPANDER_SIZE + x) * 3] {
                            1 => '.',
                            2 => '#',
                            _ => 'o',
                        })
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
        };
        let plus = [
            "###########",
            "#.........#",
            "#.........#",
            "#....o....#",
            "#....o....#",
            "#..ooooo..#",
            "#....o....#",
            "#....o....#",
            "#.........#",
            "#.........#",
            "###########",
        ];
        assert_eq!(draw(true), plus);
        let minus: Vec<String> = plus
            .iter()
            .enumerate()
            .map(|(y, row)| {
                if y == 5 {
                    row.to_string()
                } else {
                    row.replace('o', ".")
                }
            })
            .collect();
        assert_eq!(draw(false), minus);
    }

    /// Hue in degrees, or `None` for a gray.
    fn hue((r, g, b): (u8, u8, u8)) -> Option<f64> {
        let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        if d < 8.0 {
            return None;
        }
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        Some(h * 60.0)
    }

    /// T0109: every git-status color reads (>= 4.5:1) on the tree background
    /// and keeps its hue; a color that already read is unchanged. The hue is
    /// strict on the built-in themes. On a mid-tone custom background 4.5:1
    /// can need near-white or near-black, where a hue fades toward gray
    /// (readability wins, as for T0104's selected row), but it never turns
    /// into another hue.
    #[test]
    fn git_labels_read_on_the_tree() {
        use crate::app::domain::settings::SyntaxTheme;
        use crate::ui::color::{ThemeRgb, wcag_contrast};
        let mut failures = Vec::new();
        for (theme, bg) in crate::ui::color::theme_test_backgrounds() {
            let built_in = SyntaxTheme::all().iter().any(|t| t.background() == bg);
            let is_dark = ThemeRgb::from_tuple(bg).brightness() < 128;
            for name in ["modified", "added", "untracked", "conflict", "ignored"] {
                let base = git_label_rgb(name, is_dark).expect("known status");
                let got = readable_git_label_rgb(name, is_dark, bg).expect("known status");
                let ratio = wcag_contrast(got, bg);
                // Built-in themes: the hue is kept (integer rounding only).
                // Custom mid-tones: within 12°, or faded to near-gray.
                let chroma = {
                    let (r, g, b) = got;
                    r.max(g).max(b) - r.min(g).min(b)
                };
                let hue_ok = match (hue(got), hue(base)) {
                    (Some(a), Some(b)) => {
                        let d = (a - b).abs();
                        let d = d.min(360.0 - d);
                        if built_in {
                            d <= 3.0
                        } else {
                            d <= 12.0 || chroma < 16
                        }
                    }
                    (None, None) => true,
                    (None, Some(_)) => !built_in,
                    (Some(_), None) => false,
                };
                let unchanged_ok = wcag_contrast(base, bg) < 4.5 || got == base;
                if ratio < 4.5 || !hue_ok || !unchanged_ok {
                    failures.push(format!(
                        "{theme}: {name} {got:?} (was {base:?}) on {bg:?} = {ratio:.2}:1, \
                         hue kept: {hue_ok}, unchanged where readable: {unchanged_ok}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    fn node(icon: Option<&str>, with_child: bool) -> TreeNode {
        TreeNode {
            label: "n".to_string(),
            icon: icon.map(str::to_string),
            children: if with_child {
                vec![TreeNode::default()]
            } else {
                Vec::new()
            },
            ..TreeNode::default()
        }
    }

    #[test]
    fn none_hint_has_no_icon_with_or_without_children() {
        assert_eq!(icon_prefix(&node(Some("none"), false)), "");
        assert_eq!(icon_prefix(&node(Some("none"), true)), "");
    }

    #[test]
    fn unknown_hint_has_no_icon() {
        assert_eq!(icon_prefix(&node(Some("bogus"), false)), "");
        assert_eq!(icon_prefix(&node(Some(""), true)), "");
    }

    #[test]
    fn known_hints_map_to_their_icon_regardless_of_children() {
        for with_child in [false, true] {
            assert_eq!(icon_prefix(&node(Some("folder"), with_child)), FOLDER_ICON);
            assert_eq!(icon_prefix(&node(Some("file"), with_child)), FILE_ICON);
            assert_eq!(icon_prefix(&node(Some("error"), with_child)), "\u{274C} ");
            assert_eq!(icon_prefix(&node(Some("warning"), with_child)), "\u{26A0} ");
            assert_eq!(icon_prefix(&node(Some("info"), with_child)), "\u{2139} ");
        }
    }

    #[test]
    fn no_hint_falls_back_to_folder_or_file() {
        assert_eq!(icon_prefix(&node(None, true)), FOLDER_ICON);
        assert_eq!(icon_prefix(&node(None, false)), FILE_ICON);
    }
}
