//! The third-party licenses viewer (T0133), opened from Help → About: the
//! notices embedded in the binary (`app::services::notices`), read-only.

use fltk::{
    app,
    enums::{Font, FrameType},
    frame::Frame,
    group::Flex,
    prelude::*,
    text::{TextBuffer, TextDisplay, WrapMode},
    window::Window,
};

use super::{DialogTheme, SCROLLBAR_SIZE};
use crate::app::services::notices::third_party_notices;
use crate::ui::scrollbar::style_scrollbars;

/// The window's title, also the About dialog's button label.
pub const LICENSES_TITLE: &str = "Third-party licenses";

/// The licenses viewer's window and widgets, built but not shown (a seam for
/// the layout tests).
pub struct LicensesUi {
    pub window: Window,
    pub buffer: TextBuffer,
    pub display: TextDisplay,
    pub close_btn: fltk::button::Button,
}

/// Build the viewer showing `text`. The notices quote license texts indented
/// and aligned as their authors wrote them, so they are shown in a fixed
/// font, wrapped at the window's edge.
pub fn build_licenses_dialog(theme: &DialogTheme, text: &str) -> LicensesUi {
    // Built top-level even if another group is current (T0058).
    let top_level = super::TopLevelScope::new();
    let close_w = super::max_label_width(&["Close"], app::font_size()).max(100);

    let mut window = Window::default()
        .with_size(760, 560)
        .with_label(LICENSES_TITLE)
        .center_screen();
    window.set_color(theme.bg);

    let mut main_flex = Flex::new(10, 10, 740, 540, None);
    main_flex.set_type(fltk::group::FlexType::Column);
    main_flex.set_spacing(10);

    let mut display = theme.text_display();
    let mut buffer = TextBuffer::default();
    buffer.set_text(text);
    display.set_buffer(buffer.clone());
    display.set_text_font(Font::Courier);
    display.set_text_size(13);
    display.set_linenumber_width(0);
    display.set_scrollbar_size(SCROLLBAR_SIZE);
    // Style the scrollbars first: FLTK re-shows a hidden one when the text
    // changes, and word wrap is what removes the horizontal one for good.
    style_scrollbars(&display, theme.scroll_track, theme.scroll_thumb);
    display.wrap_mode(WrapMode::AtBounds, 0);

    let mut btn_row = Flex::default();
    btn_row.set_type(fltk::group::FlexType::Row);
    let mut spacer = Frame::default();
    spacer.set_frame(FrameType::FlatBox);
    spacer.set_color(theme.bg);
    let close_btn = theme.secondary_button().with_label("Close");
    btn_row.fixed(&close_btn, close_w);
    btn_row.end();
    main_flex.fixed(&btn_row, 35);

    main_flex.end();
    window.end();
    window.make_resizable(true);
    window.size_range(420, 300, 0, 0);
    drop(top_level);
    LicensesUi {
        window,
        buffer,
        display,
        close_btn,
    }
}

/// Show the third-party licenses, modal, until closed. The window and its
/// ~260 KB of text are freed on close: they are built again on demand.
pub fn show_licenses_dialog(theme_bg: (u8, u8, u8)) {
    let theme = DialogTheme::from_theme_bg(theme_bg);
    let LicensesUi {
        mut window,
        buffer,
        mut close_btn,
        ..
    } = build_licenses_dialog(&theme, &third_party_notices());
    window.make_modal(true);

    let mut win_close = window.clone();
    close_btn.set_callback(move |_| win_close.hide());

    window.show();
    theme.apply_titlebar(&window);
    super::run_dialog(&window);

    // The display does not own its buffer: delete the window (and the
    // display in it) first, then the buffer.
    Window::delete(window);
    // SAFETY: the only widget that used this buffer, the display, was
    // deleted with its window just above, and no other handle to the buffer
    // is left: `build_licenses_dialog`'s clone went into that display.
    unsafe { TextBuffer::delete(buffer) };
}
