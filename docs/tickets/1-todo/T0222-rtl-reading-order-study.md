---
id: T0222
title: Study right-to-left reading order (Ctrl + Right Shift) in the FLTK text editor
status: todo
created: 2026-12-19
severity: ~
area: ui
release: 1.0.0
depends-on: []
issue: 449
---

## Goal

GitHub issue #446: Windows Notepad switches a document to right-to-left
reading order with Ctrl + Right Shift (and back with Ctrl + Left Shift),
which matters for Arabic, Hebrew and Persian. FerrisPad's editor is FLTK's
`Fl_Text_Display`/`Fl_Text_Editor`, which lays out, draws and places the
cursor left to right only, with no bidi of its own. Before promising it,
find out what is possible and what it costs. This ticket is a study: its
result is a written answer, not a feature on `master`.

## In scope

- What FerrisPad shows today for Arabic and Hebrew text, mixed with Latin
  and digits, on Linux (Pango), Windows (GDI, the winvm VM) and macOS:
  shots of each, read edge by edge.
- What FLTK 1.4/1.5 offers (Pango's bidi in `fl_draw`, `fl_rtl_draw`,
  anything in `Fl_Text_Display`) and what the Windows and macOS drivers do
  with RTL runs.
- The options, each with a rough size and its risks: right alignment only;
  RTL paragraph direction with the platform's shaping; a custom drawing of
  the text widget (cursor, selection, line wrap, hit testing); or nothing.
- Telling Ctrl + Right Shift from Ctrl + Left Shift (`Key::ShiftR` /
  `Key::ShiftL`) on each platform, and whether macOS gets it.
- A throwaway prototype on a branch if it answers a question; it is not
  merged.

## Out of scope

- Shipping RTL. That becomes its own ticket(s), with the release decided
  by the user after this study.

## How to test

The study is reviewed, not run: the ticket's Notes hold the findings, the
shots (in the PR page) and a recommendation the user can decide on.

## Acceptance criteria

- [ ] Shots of today's rendering on Linux, Windows and macOS.
- [ ] Each option with a size, its risks and the platforms it covers.
- [ ] A recommendation, and the follow-up tickets drafted if the user
      picks one.

## Affected files

- This ticket; possibly a throwaway branch.

## Notes

- Tracking: its own issue, "Part of #446", never closing or commenting #446.
- macOS shots need the real screen: ask the coordinator, who runs them.
