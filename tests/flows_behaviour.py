"""Keyboard behaviour of the full-screen flows, Undo, and visible focus. Run through run_ui.py."""
import os, sys
from playwright.sync_api import sync_playwright

URL = os.environ.get("THREADIX_URL", "http://127.0.0.1:4173/?demo")
ADDRESS = 'input[aria-label="Search or enter address"]'
failed = []


def check(name, ok, extra=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {extra}"))
    if not ok:
        failed.append(name)


def go(pg, where):
    pg.click(ADDRESS); pg.keyboard.type(where); pg.keyboard.press("Enter"); pg.wait_for_timeout(600)


def rings(pg, presses=25):
    """Tab through the screen and name every focused control that shows no outline."""
    bad = []
    for _ in range(presses):
        pg.keyboard.press("Tab")
        bad += pg.evaluate("""() => { const e = document.activeElement; if (!e || e === document.body) return [];
          const seen = [e, e.parentElement, e.parentElement?.parentElement].some((x) => x && getComputedStyle(x).outlineStyle !== "none");
          return seen ? [] : [e.tagName + "." + e.className] }""")
    return sorted(set(bad))


with sync_playwright() as p:
    pg = p.chromium.launch().new_page(viewport={"width": 1280, "height": 800})
    errors = []
    pg.on("pageerror", lambda e: errors.append(str(e)))
    pg.goto(URL); pg.wait_for_timeout(1000)
    go(pg, "threadix://settings")
    opener = pg.get_by_role("button", name="Clear…")
    opener.focus(); pg.keyboard.press("Enter"); pg.wait_for_timeout(400)
    inside = "!!document.activeElement.closest('dialog.flow')"
    check("focus moves into the flow", pg.evaluate(inside))
    pg.get_by_role("radio", name="7 days").click()
    check("choosing does not advance", pg.locator("dialog.flow h1").inner_text() == "Clear browsing data")
    escaped = []
    for _ in range(10):
        pg.keyboard.press("Tab")
        escaped.append(pg.evaluate("!document.activeElement.closest('dialog.flow') && document.activeElement !== document.body"))
    check("Tab stays inside the flow", not any(escaped))
    pg.keyboard.press("Escape"); pg.wait_for_timeout(300)
    check("Escape closes the flow", pg.locator("dialog.flow").count() == 0)
    check("focus returns to the button that opened it", opener.evaluate("e => e === document.activeElement"))

    pg.get_by_role("button", name="Remove Gemini", exact=True).click()
    undo = pg.get_by_role("button", name="Undo")
    undo.focus(); pg.keyboard.press("Enter"); pg.wait_for_timeout(300)
    check("Undo restores a removed bookmark", pg.get_by_role("button", name="Remove Gemini", exact=True).count() == 1)

    for where in ("threadix://settings", "threadix://history", "threadix://downloads"):
        go(pg, where)
        bad = rings(pg)
        check(f"every focused control has a ring: {where}", not bad, bad)

    pg.goto(URL + "&slow"); pg.wait_for_timeout(1000)
    pg.evaluate("window.__txCalls = []")
    pg.keyboard.press("Control+t"); pg.wait_for_timeout(200)
    go(pg, "https://first.example/"); go(pg, "https://second.example/"); go(pg, "https://third.example/")
    sent = "window.__txCalls.filter((c) => c.cmd === 'view_create' || c.cmd === 'view_navigate').map((c) => c.cmd + ' ' + (c.args.url ?? c.args.args.url))"
    early = pg.evaluate(sent); pg.wait_for_timeout(2500)
    check("an address typed while the page is still opening is not lost", early == ["view_create https://first.example/"] and pg.evaluate(sent) == early + ["view_navigate https://third.example/"], (early, pg.evaluate(sent)))
    check("no script errors", not errors, errors)

print("FAILED" if failed else "ALL PASSED")
sys.exit(1 if failed else 0)
