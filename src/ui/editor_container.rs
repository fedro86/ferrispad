use std::cell::RefCell;
use std::rc::Rc;

use crate::app::{AppSettings, Message};
use crate::ui::color::fltk_rgb;
use fltk::{
    app::Sender,
    enums::Event,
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

/// The main editor's event handler (one: FLTK's `handle()` replaces):
/// - Tab types an indent, spaces with "use spaces" (FLTK's own Tab binding
///   is replaced with a no-op, so this is the only one);
/// - Ctrl + the mouse wheel zooms (T0219, `zoom_input`); the wheel alone
///   scrolls as before.
pub fn install_editor_handler(
    editor: &mut TextEditor,
    settings: Rc<RefCell<AppSettings>>,
    sender: Sender<Message>,
) {
    editor.add_key_binding(
        fltk::enums::Key::Tab,
        fltk::enums::Shortcut::None,
        |_key, _editor| 1, // 1 = handled (do nothing, our handle() already inserted text)
    );
    editor.handle(move |editor, event| {
        if event == Event::MouseWheel {
            return match super::zoom_input::wheel_event() {
                super::zoom_input::WheelOutcome::Scroll => false,
                super::zoom_input::WheelOutcome::Zoom(step) => {
                    if let Some(step) = step {
                        sender.send(Message::Zoom(step));
                    }
                    true
                }
            };
        }
        if event == Event::KeyDown
            && fltk::app::event_key() == fltk::enums::Key::Tab
            && tab_key_inserts_indent(fltk::app::event_state())
        {
            let Ok(s) = settings.try_borrow() else {
                return false;
            };
            if let Some(mut buf) = editor.buffer() {
                let pos = editor.insert_position();
                if s.use_spaces {
                    let spaces = " ".repeat(s.tab_size as usize);
                    buf.insert(pos, &spaces);
                    editor.set_insert_position(pos + s.tab_size as i32);
                } else {
                    buf.insert(pos, "\t");
                    editor.set_insert_position(pos + 1);
                }
            }
            return true;
        }
        false
    });
}

/// Whether a Tab key press, with the modifier `state` held, types an indent
/// in the editor (a tab, or spaces with "use spaces"). The editor's Tab
/// handler (`install_editor_handler`) takes the key only when this says so.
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
