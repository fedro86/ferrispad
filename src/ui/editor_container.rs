use crate::ui::color::fltk_rgb;
use fltk::{
    group::Flex,
    prelude::*,
    text::{TextBuffer, TextEditor},
};

pub struct EditorContainer {
    editor: TextEditor,
}

impl EditorContainer {
    pub fn new(_parent_flex: &Flex) -> Self {
        let mut editor = TextEditor::new(0, 0, 0, 0, "");
        editor.set_buffer(TextBuffer::default());

        // Enable native line numbers
        editor.set_linenumber_width(super::line_numbers::MIN_WIDTH);
        editor.set_linenumber_bgcolor(fltk_rgb(240, 240, 240));
        editor.set_linenumber_fgcolor(fltk_rgb(100, 100, 100));

        Self { editor }
    }

    pub fn editor(&self) -> &TextEditor {
        &self.editor
    }
}

/// Whether a Tab key press, with the modifier `state` held, types an indent
/// in the editor (a tab, or spaces with "use spaces"). The editor's Tab
/// handler (`main.rs`) takes the key only when this says so.
///
/// With Ctrl, Alt or Meta (Cmd) held it does not: the key is left to the
/// menu's shortcuts, such as Ctrl+Tab and Ctrl+Shift+Tab for File → Next
/// Tab and Previous Tab (T0156). Shift alone still indents.
pub fn tab_key_inserts_indent(state: fltk::enums::Shortcut) -> bool {
    use fltk::enums::Shortcut;
    !state.intersects(Shortcut::Ctrl | Shortcut::Alt | Shortcut::Meta)
}

#[cfg(test)]
mod tests {
    use super::tab_key_inserts_indent;
    use fltk::enums::Shortcut;

    /// T0156: Ctrl+Tab and Ctrl+Shift+Tab are File → Next Tab and Previous
    /// Tab. With Ctrl, Alt or Meta held the editor types nothing and leaves
    /// the key to the menu's shortcuts; plain Tab and Shift+Tab indent.
    #[test]
    fn tab_key_indents_only_without_ctrl_alt_or_meta() {
        let cases = [
            (Shortcut::None, true),
            (Shortcut::Shift, true),
            (Shortcut::Ctrl, false),
            (Shortcut::Ctrl | Shortcut::Shift, false),
            (Shortcut::Alt, false),
            (Shortcut::Alt | Shortcut::Shift, false),
            (Shortcut::Meta, false),
            (Shortcut::Meta | Shortcut::Shift, false),
        ];
        let wrong: Vec<_> = cases
            .iter()
            .filter(|(state, want)| tab_key_inserts_indent(*state) != *want)
            .map(|(state, want)| format!("{state:?}: want {want}"))
            .collect();
        assert!(wrong.is_empty(), "Tab with {}", wrong.join(", "));
    }
}
