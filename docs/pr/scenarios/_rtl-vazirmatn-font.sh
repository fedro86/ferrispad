# Sourced by the right-to-left scenarios: Vazirmatn as the first font for
# Arabic text, as on a Fedora desktop that has it. It holds the ASCII signs too,
# so a sign next to an Arabic letter is drawn in it, with another width than in
# the main font (T0226). An alias, as in _rtl-arabic-font.sh, would keep the
# signs in the main font. The machine must have Vazirmatn.
[ -n "$(fc-list Vazirmatn)" ] || { echo "no Vazirmatn font on this machine" >&2; exit 1; }
sed -i 's|</fontconfig>|  <match target="pattern"><test name="lang" compare="contains"><string>ar</string></test><edit name="family" mode="prepend_first" binding="strong"><string>Vazirmatn</string></edit></match>\n</fontconfig>|' "$work/fonts.conf"
# Pango asks for an Arabic font by language only in a real locale, not in
# shoot.sh's C.UTF-8. shoot.sh gives app_env to the app, and the last LANG wins.
# shellcheck disable=SC2154,SC2034
app_env+=("LANG=en_US.UTF-8")
