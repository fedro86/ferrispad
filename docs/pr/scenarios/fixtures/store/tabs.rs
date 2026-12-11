use crate::editor::Editor;

/// A named, coloured set of tabs.
pub struct TabGroup {
    pub name: String,
    pub color: GroupColor,
    pub collapsed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GroupColor {
    Blue,
    Green,
    Orange,
    Purple,
}

pub struct TabManager {
    tabs: Vec<Editor>,
    groups: Vec<TabGroup>,
    active: usize,
}

impl TabManager {
    pub fn activate(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    pub fn group(&mut self, name: &str, color: GroupColor) -> usize {
        self.groups.push(TabGroup { name: name.into(), color, collapsed: false });
        self.groups.len() - 1
    }
}
