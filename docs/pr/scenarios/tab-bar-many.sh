# Scenario: many tabs in the tab bar (T0127).
#
# Every text fixture is open, the long Japanese file name among them. At the
# default width the tabs fit at their own width. Run it with --size 900x300
# to see the long name cut with an ellipsis, and with --size 420x300 to see
# the bar scroll.

OPEN_FILES=(hello.rs notes.txt notes@home.md R\&D.md todo.md Untitled
  メモ-日本語のノート-プレゼンテーション資料-最終版-Größenänderung.txt)

scenario() {
  wait_idle 20
  # Move the pointer off the bar, so no tab is hovered.
  point "$((win_w / 2))" "$((win_h / 2))"
  wait_idle
  shot tabs
}
