# Sourced by the right-to-left scenarios: Vazirmatn as the Arabic-script
# fallback, the one a Fedora desktop has. It holds the ASCII signs too, so a
# sign next to an Arabic letter is drawn in it, with another width than in the
# main font (T0226). The machine must have the font.
fc-list | grep -q Vazirmatn || { echo "no Vazirmatn font on this machine" >&2; exit 1; }
sed -i 's|</fontconfig>|  <alias binding="strong"><family>monospace</family><prefer><family>Vazirmatn</family></prefer></alias>\n  <alias binding="strong"><family>Courier</family><prefer><family>Vazirmatn</family></prefer></alias>\n</fontconfig>|' "$work/fonts.conf"
