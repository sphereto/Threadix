"""Screenshot comparison of the main screens. Needs: npm run build, pip install pillow, playwright.

  python tests/visual.py --update   save the current screens as the reference
  python tests/visual.py            compare with the reference; differences go to tests/visual/diff/

Fonts render differently per operating system, so make references on the machine that compares them."""
import os, subprocess, sys, time, urllib.request
from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REF, DIFF = os.path.join(ROOT, "tests", "visual"), os.path.join(ROOT, "tests", "visual", "diff")
URL = "http://127.0.0.1:4174/?demo"
SCREENS = {"new-tab": None, "settings": "threadix://settings", "history": "threadix://history", "downloads": "threadix://downloads"}


def shoot(pg, where, theme):
    pg.goto(URL); pg.wait_for_timeout(900)
    if where is None:
        pg.get_by_role("button", name="New tab", exact=True).click()
    else:
        pg.click('input[aria-label="Search or enter address"]'); pg.keyboard.type(where); pg.keyboard.press("Enter")
    pg.mouse.move(640, 790)  # no hover state in the picture
    pg.evaluate("t => { document.documentElement.dataset.theme = t; document.activeElement.blur() }", theme)
    pg.wait_for_timeout(900)


def main(update):
    os.makedirs(DIFF, exist_ok=True)
    server = subprocess.Popen(["node", "node_modules/vite/bin/vite.js", "preview", "--host", "127.0.0.1", "--port", "4174", "--strictPort"], cwd=ROOT, stdout=subprocess.DEVNULL)
    changed = []
    try:
        for _ in range(60):
            try:
                urllib.request.urlopen(URL, timeout=1).close(); break
            except OSError:
                time.sleep(0.5)
        with sync_playwright() as p:
            browser = p.chromium.launch()
            for name, where in SCREENS.items():
                for theme in ("oled", "dim", "light"):
                    ctx = browser.new_context(viewport={"width": 1280, "height": 800}, reduced_motion="reduce")
                    pg = ctx.new_page()
                    pg.clock.set_fixed_time("2026-01-15T10:00:00")
                    shoot(pg, where, theme)
                    ref = os.path.join(REF, f"{name}-{theme}.png")
                    new = os.path.join(DIFF, f"{name}-{theme}.png")
                    pg.screenshot(path=ref if update else new)
                    ctx.close()
                    if update:
                        continue
                    if not os.path.exists(ref):
                        changed.append(f"{name}-{theme} (no reference)")
                    elif ImageChops.difference(Image.open(ref).convert("RGB"), Image.open(new).convert("RGB")).getbbox():
                        changed.append(f"{name}-{theme}")
                    else:
                        os.remove(new)
    finally:
        server.terminate(); server.wait(timeout=10)
    print("reference saved" if update else ("changed: " + ", ".join(changed) if changed else "no visual changes"))
    sys.exit(1 if changed else 0)


if __name__ == "__main__":
    main("--update" in sys.argv)
