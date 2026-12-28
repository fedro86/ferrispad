//! A document's reading order (T0231): left to right, each line in its own
//! direction, or the whole document right to left. The user chooses it, with Format →
//! Reading Order or Ctrl + a Shift key (`ui::rtl_toggle`); nothing of it is
//! written in the file.

/// How the editor lays out a document's lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadingOrder {
    /// From the left edge. Each line still reads in its own direction, from
    /// its first strong letter.
    #[default]
    LeftToRight,
    /// Every line right to left, laid out from the right edge.
    RightToLeft,
}

impl ReadingOrder {
    /// The menu's items, in order.
    pub const ALL: [Self; 2] = [Self::LeftToRight, Self::RightToLeft];

    /// Its name in the menu and in the status bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::LeftToRight => "Left to Right",
            Self::RightToLeft => "Right to Left",
        }
    }

    /// Its name in the session file.
    pub fn id(self) -> &'static str {
        match self {
            Self::LeftToRight => "left-to-right",
            Self::RightToLeft => "right-to-left",
        }
    }

    /// The order [`ReadingOrder::id`] names, if any.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|order| order.id() == id)
    }

    pub fn is_rtl(self) -> bool {
        self == Self::RightToLeft
    }
}
