"""A chrome-headless-shell stand-in for visual_check.sh, over Playwright (T0196).

On a macOS host visual_check.sh runs in the Linux container, which has no
chrome-headless-shell, and a full Chromium's headless mode will not make a
window narrower than 500 px. Playwright sets the viewport itself, so the
390 px render is a real 390 px one. This takes the subset of the Chrome
command line that visual_check.sh uses:

    chrome_shim.py [--window-size=W,H] [--blink-settings=preferredColorScheme=N]
                   (--dump-dom URL | --screenshot=FILE URL) [other flags]

  --dump-dom prints the document after its scripts ran, title included;
  --screenshot saves a W x H PNG of the viewport, as Chrome does.
preferredColorScheme 0 is dark and 1 light, as in Chrome. Other flags are
passed to Chromium when they are switches it knows, or ignored.
"""
import sys

from playwright.sync_api import sync_playwright


def main(argv):
    width, height, scheme = 1280, 900, "light"
    dump, shot, url, extra = False, None, None, []
    for a in argv:
        if a.startswith("--window-size="):
            w, h = a.split("=", 1)[1].split(",")
            width, height = int(w), int(h)
        elif a.startswith("--blink-settings=preferredColorScheme="):
            scheme = "dark" if a.rsplit("=", 1)[1] == "0" else "light"
        elif a == "--dump-dom":
            dump = True
        elif a.startswith("--screenshot="):
            shot = a.split("=", 1)[1]
        elif a.startswith("--"):
            if a in ("--hide-scrollbars", "--disable-gpu", "--disable-dev-shm-usage"):
                extra.append(a)
        else:
            url = a
    if url is None or dump == (shot is not None):
        print("usage: chrome_shim.py [flags] (--dump-dom | --screenshot=FILE) URL", file=sys.stderr)
        return 2
    with sync_playwright() as p:
        browser = p.chromium.launch(channel="chromium", args=extra + ["--disable-dev-shm-usage"])
        page = browser.new_page(viewport={"width": width, "height": height}, color_scheme=scheme)
        page.goto(url, wait_until="load")
        if dump:
            print(page.content())
        else:
            page.screenshot(path=shot)
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
