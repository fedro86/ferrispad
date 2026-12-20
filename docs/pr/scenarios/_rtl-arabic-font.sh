# Sourced by the T0224 scenarios: Noto Sans Arabic as the Arabic-script
# fallback, as rtl-today-sans-arabic.sh does (T0222), so that the Arabic
# and Persian lines are readable. Without it fontconfig picks Noto
# Nastaliq Urdu, which the editor cuts (a separate 1.0.0 ticket).
sed -i 's|</fontconfig>|  <alias binding="strong"><family>monospace</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n  <alias binding="strong"><family>Courier</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n  <alias binding="strong"><family>sans-serif</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n</fontconfig>|' "$work/fonts.conf"
