# Sourced by the right-to-left scenarios: Noto Sans Arabic as the Arabic-script
# fallback, as rtl-today-sans-arabic.sh does (T0222), so that the Arabic
# and Persian lines are readable. Without it fontconfig picks Noto
# Nastaliq Urdu, whose rows are twice as high (T0234).
sed -i 's|</fontconfig>|  <alias binding="strong"><family>monospace</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n  <alias binding="strong"><family>Courier</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n  <alias binding="strong"><family>sans-serif</family><prefer><family>Noto Sans Arabic</family></prefer></alias>\n</fontconfig>|' "$work/fonts.conf"
