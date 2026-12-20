use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::services::line_endings::LineEnding;
use crate::app::{AppSettings, Message};

thread_local! {
    /// FLTK called the editor's Enter binding for the key event being
    /// handled (T0220): only then does Enter type a line ending. An input
    /// method or a dead key confirmed with Enter commits its text through
    /// `Fl::compose` instead, without calling the binding, and must not
    /// get a line break too.
    static ENTER_BINDING_FIRED: Cell<bool> = const { Cell::new(false) };
}

/// The editor's Enter binding: FLTK calls it for an Enter that is a key,
/// not an input method's commit. It types nothing itself (it has no
/// line ending to type); our handle() does, after it.
fn enter_binding(_key: fltk::enums::Key, _editor: fltk::text::TextEditorPtr) -> i32 {
    ENTER_BINDING_FIRED.with(|f| f.set(true));
    1
}

/// Whether FLTK called the Enter binding since the last call: read once
/// per Enter key event, and reset.
fn take_enter_binding() -> bool {
    ENTER_BINDING_FIRED.with(|f| f.replace(false))
}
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
        // Right-to-left text in the text widgets: bidi levels from Rust,
        // for the patched FLTK (T0224, a spike). A global hook, set again
        // by each editor: harmless.
        crate::app::services::bidi::install();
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
/// - Enter types `new_line_ending`, the document's own line ending
///   (T0220), with any modifier held, as FLTK's own Enter did: its
///   bindings are replaced by no-ops, as Tab's, since FLTK's handler runs
///   before this one and would type an LF. No command is bound to Enter
///   (the menu's shortcuts cannot name it);
/// - Ctrl + the mouse wheel zooms (T0219, `zoom_input`); the wheel alone
///   scrolls as before;
/// - Ctrl + Right Shift lays the paragraphs out right to left, Ctrl + Left
///   Shift goes back to the default (T0224, a spike: `rtl_toggle`).
pub fn install_editor_handler(
    editor: &mut TextEditor,
    settings: Rc<RefCell<AppSettings>>,
    new_line_ending: Rc<Cell<LineEnding>>,
    sender: Sender<Message>,
) {
    editor.add_key_binding(
        fltk::enums::Key::Tab,
        fltk::enums::Shortcut::None,
        |_key, _editor| 1, // 1 = handled (do nothing, our handle() already inserted text)
    );
    for key in [fltk::enums::Key::Enter, fltk::enums::Key::KPEnter] {
        // Every combination of the modifiers FLTK's key bindings tell
        // apart (Shift, Ctrl, Alt, Meta): FLTK's own Enter is bound to any
        // state, so each needs its no-op. Our handle() types the line
        // ending.
        for state in all_modifier_states() {
            editor.add_key_binding(key, state, enter_binding);
        }
    }
    let mut rtl_toggle = super::rtl_toggle::ShiftToggle::default();
    editor.handle(move |editor, event| {
        // Ctrl + Right/Left Shift: the reading order (T0224, spike). The
        // keys are not consumed.
        super::rtl_toggle::handle_event(&mut rtl_toggle, editor, event);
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
            && matches!(
                fltk::app::event_key(),
                fltk::enums::Key::Enter | fltk::enums::Key::KPEnter
            )
        {
            // FLTK's handler ran first: only an Enter it gave the binding
            // types a line ending; an input method's commit does not.
            return take_enter_binding() && type_line_ending(editor, new_line_ending.get());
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

/// The 16 combinations of Shift, Ctrl, Alt and Meta, none included.
fn all_modifier_states() -> Vec<fltk::enums::Shortcut> {
    use fltk::enums::Shortcut;
    let mods = [
        Shortcut::Shift,
        Shortcut::Ctrl,
        Shortcut::Alt,
        Shortcut::Meta,
    ];
    (0..16u8)
        .map(|bits| {
            mods.iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .fold(Shortcut::None, |acc, (_, &m)| acc | m)
        })
        .collect()
}

/// Enter in a document whose lines end with `ending` (T0220): what FLTK's
/// own Enter (`kf_enter`) does, the selection replaced, the cursor after
/// the new line and in view, but with `ending` for its LF.
fn type_line_ending(editor: &mut TextEditor, ending: LineEnding) -> bool {
    let Some(mut buf) = editor.buffer() else {
        return false;
    };
    let mut pos = editor.insert_position();
    if let Some((start, end)) = buf.selection_position().filter(|(s, e)| s != e) {
        buf.remove_selection();
        pos = start.min(end);
    }
    let text = ending.as_str();
    buf.insert(pos, text);
    editor.set_insert_position(pos + text.len() as i32);
    editor.show_insert_position();
    editor.set_changed();
    true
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
    /// Re-review of #452: an Enter key event that FLTK did not give the
    /// Enter binding (an input method or a dead key committing its text
    /// through `Fl::compose`) types no line ending; one it gave the
    /// binding types one, once.
    #[test]
    fn enter_types_a_line_ending_only_after_the_binding() {
        use super::{enter_binding, take_enter_binding};
        let _ = take_enter_binding();
        assert!(!take_enter_binding(), "a commit: the binding did not fire");
        assert_eq!(
            enter_binding(fltk::enums::Key::Enter, std::ptr::null_mut()),
            1
        );
        assert!(take_enter_binding(), "a key: the binding fired");
        assert!(!take_enter_binding(), "consumed by one event");
    }

    /// Review of #452: every modifier combination gets its Enter binding.
    #[test]
    fn enter_bindings_cover_every_modifier_state() {
        let states = super::all_modifier_states();
        assert_eq!(states.len(), 16);
        let distinct: std::collections::HashSet<i32> = states.iter().map(|s| s.bits()).collect();
        assert_eq!(distinct.len(), 16);
        assert!(states.contains(&Shortcut::None));
        assert!(
            states.contains(&(Shortcut::Ctrl | Shortcut::Alt | Shortcut::Shift | Shortcut::Meta))
        );
    }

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
