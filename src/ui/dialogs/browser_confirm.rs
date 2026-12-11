//! "Open in browser" confirmations (T0172): the question before FerrisPad hands
//! a link from a plugin, the registry or a diagnostic to the browser.

use super::{show_themed_choice, show_themed_message, wrap_lines};
use crate::app::plugins::security::web_url_host;

/// Label size of a themed popup's message (`build_themed_popup`).
const MESSAGE_SIZE: i32 = 13;

/// At most this many lines of the address are shown; the rest is counted.
/// With the four fixed lines and the count, the message stays well within
/// the popup's `POPUP_MAX_LINES`.
const MAX_URL_LINES: usize = 12;

/// The address as drawn: wrapped to `width` (a URL has no spaces, so it
/// breaks anywhere), at most `max_lines` lines (not escaped: the popup
/// escapes its message once, T0173), then
/// "… (N more characters)" when some of it is not shown. Concatenated,
/// the lines are always the start of `url`; the second value is
/// that start's length in bytes.
fn url_lines(
    url: &str,
    width: i32,
    measure: impl Fn(&str) -> i32,
    max_lines: usize,
) -> (Vec<String>, usize) {
    let mut lines = wrap_lines(url, width, measure);
    let mut tail = None;
    if lines.len() > max_lines {
        let hidden: usize = lines[max_lines..].iter().map(|l| l.chars().count()).sum();
        lines.truncate(max_lines);
        tail = Some(format!("… ({hidden} more characters)"));
    }
    let shown = lines.iter().map(String::len).sum();
    // Not escaped here: the themed popup escapes its whole message once
    // (T0173's `popup_message_label`).
    lines.extend(tail);
    (lines, shown)
}

/// The confirmation's text for `url`, as drawn in a themed popup whose
/// message column is `width` px wide, with `measure` giving a line's width
/// (T0172). The address wraps instead of being clipped at the column's edge,
/// every `@` is drawn as itself, a long address is cut at its end with a
/// count of what is hidden, and "Continue?" is always the last line.
///
/// `None` when `url` must not be opened: it is not a web URL by
/// `security::is_web_url` (userinfo, invisible characters, a backslash…),
/// or its host is too long to be shown whole.
pub(crate) fn open_in_browser_message(
    url: &str,
    width: i32,
    measure: impl Fn(&str) -> i32,
) -> Option<String> {
    let host = web_url_host(url)?;
    // "scheme://" then the host: the part that must never be cut.
    let origin_len = url.find("://")? + 3 + host.len();
    let (lines, shown) = url_lines(url, width, measure, MAX_URL_LINES);
    if shown < origin_len {
        return None;
    }
    Some(format!(
        "This will open your browser to:\n\n{}\n\nContinue?",
        lines.join("\n")
    ))
}

/// The notice for a link that is not opened, with the link shown the same
/// way as in the question.
fn not_opened_message(url: &str, width: i32, measure: impl Fn(&str) -> i32) -> String {
    // A refused link may hold control or invisible characters: show them
    // as U+ escapes rather than drawing them (T0170's helper).
    let visible = super::reveal_invisible(url);
    format!(
        "This link is not a web address, so it was not opened:\n\n{}",
        url_lines(&visible, width, measure, MAX_URL_LINES)
            .0
            .join("\n")
    )
}

/// Ask before opening `url` in the browser. Returns `true` only when the
/// user chose "Open in Browser"; a link that must not be opened gets a
/// notice instead, and `false`.
pub fn confirm_open_in_browser(theme_bg: (u8, u8, u8), url: &str) -> bool {
    let measure = |s: &str| super::label_width(s, MESSAGE_SIZE);
    let width = super::POPUP_WIDTH - 2 * super::POPUP_PADDING;
    match open_in_browser_message(url, width, measure) {
        Some(message) => {
            show_themed_choice(
                theme_bg,
                "Open in Browser",
                &message,
                "Cancel",
                "Open in Browser",
                "",
            ) == Some(1)
        }
        None => {
            show_themed_message(
                theme_bg,
                "Open in Browser",
                &not_opened_message(url, width, measure),
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: i32 = 390;

    fn measure(s: &str) -> i32 {
        s.chars().count() as i32 * 7
    }

    /// A frame label as FLTK draws it: "@@" is '@', and an undoubled '@'
    /// followed by another character ends the drawn text.
    fn drawn(label: &str) -> String {
        let mut out = String::new();
        let mut chars = label.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, chars.peek()) {
                ('@', Some('@')) => {
                    chars.next();
                    out.push('@');
                }
                ('@', Some(_)) => break,
                _ => out.push(c),
            }
        }
        out
    }

    /// The popup draws `msg` through T0173's one escaping point
    /// (`popup_message_label`): what it shows must be `msg` itself, so
    /// the message is never escaped twice.
    fn assert_drawn_as_is(msg: &str) {
        let label = super::super::popup_message_label(msg);
        assert_eq!(
            drawn(&label),
            msg,
            "the popup does not draw the message as is"
        );
    }

    /// T0172: the confirmation shows where the browser goes, and asks. Its URL
    /// lines start with the scheme and the whole host, each line fits the
    /// popup's column, every `@` is drawn as itself, and the question stays
    /// within the lines the popup shows. A long address is cut at its end,
    /// never in the host, with a count of what is not shown.
    #[test]
    fn browser_confirm_shows_the_real_host_and_its_question() {
        let long_path = format!("https://example.com/{}", "a".repeat(600));
        let long_host = format!("https://{}example.com/x", "sub.".repeat(30));
        for url in [
            "https://github.com/fedro86/ferrispad-plugins/tree/main/python-lint",
            "https://www.npmjs.com/package/@scope/pkg@1.0",
            long_path.as_str(),
            long_host.as_str(),
        ] {
            let msg = open_in_browser_message(url, W, measure)
                .unwrap_or_else(|| panic!("{url:?} is a web URL"));
            let lines: Vec<&str> = msg.split('\n').collect();
            let n = lines.len();
            assert!(
                n <= super::super::POPUP_MAX_LINES,
                "{url:?}: {n} lines, the popup shows {}",
                super::super::POPUP_MAX_LINES
            );
            assert_eq!(lines[0], "This will open your browser to:", "{url:?}");
            assert_eq!(
                lines[n - 1],
                "Continue?",
                "{url:?}: the question is not last"
            );
            assert_eq!(lines[n - 2], "", "{url:?}");
            assert_drawn_as_is(&msg);
            for line in &lines {
                assert!(
                    measure(line) <= W,
                    "{url:?}: {line:?} is wider than the column"
                );
            }
            let body = &lines[2..n - 2];
            let (shown, marker) = match body.last() {
                Some(last) if last.starts_with('…') => (&body[..body.len() - 1], Some(*last)),
                _ => (body, None),
            };
            let shown: String = shown.concat();
            let host = crate::app::plugins::security::web_url_host(url).unwrap();
            let origin = &url[..url.find(host).unwrap() + host.len()];
            assert!(
                shown.starts_with(origin),
                "{url:?}: the host is cut: {shown:?}"
            );
            assert!(url.starts_with(&shown), "{url:?}: shown {shown:?}");
            let hidden = url.chars().count() - shown.chars().count();
            match marker {
                None => assert_eq!(hidden, 0, "{url:?}: cut with no marker"),
                Some(m) => assert_eq!(m, format!("… ({hidden} more characters)"), "{url:?}"),
            }
        }
    }

    /// T0172: a link that is not a web address, or whose host cannot be shown
    /// whole, gets no "Open in Browser" question at all.
    #[test]
    fn browser_confirm_refuses_what_it_cannot_show() {
        let huge_host = format!("https://{}.example/x", "h".repeat(3000));
        for url in [
            "https://github.com@evil.example/x",
            "file:///tmp/x.desktop",
            "https://evil.example/\u{202e}moc.buhtig",
            huge_host.as_str(),
        ] {
            assert_eq!(open_in_browser_message(url, W, measure), None, "{url:?}");
        }
    }

    /// T0172: the notice for a refused link shows it literally too: its `@` is
    /// drawn (so the notice cannot be cut short), an invisible character is
    /// spelled out, and every line fits the column.
    #[test]
    fn browser_refusal_notice_shows_the_link_literally() {
        let url = "https://github.com@evil.example/\u{202e}x";
        let msg = not_opened_message(url, W, measure);
        let body = msg.split_once("\n\n").unwrap().1.replace('\n', "");
        assert_eq!(body, "https://github.com@evil.example/<U+202E>x");
        assert_drawn_as_is(&msg);
        for line in msg.split('\n') {
            assert!(measure(line) <= W, "{line:?}");
        }
    }
}
