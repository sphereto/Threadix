"""Threadix's own pages: New Tab, history by day, overview, extensions. Run through run_ui.py."""
import os, sys
from playwright.sync_api import sync_playwright

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
URL = os.environ.get("THREADIX_URL", "http://127.0.0.1:4173/?demo&ext")
ADDRESS = 'input[aria-label="Search or enter address"]'
ID = "ddkjiahejlhfcafbddmgiahcphecmpfh"
failed = []


def check(name, ok, extra=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {extra}"))
    if not ok:
        failed.append(name)


def go(pg, where):
    pg.click(ADDRESS); pg.keyboard.type(where); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)


OVERLAPS = """() => { const r = (s) => document.querySelector(s).getBoundingClientRect();
  const out = []; const right = r('.nt .r').left, left = r('.nt .l').left;
  if (right > left + 10) for (const e of document.querySelectorAll('.nt .l *')) if (e.getClientRects().length && e.getBoundingClientRect().right > right) out.push(e.className || e.tagName);
  if (document.querySelector('.nt').scrollWidth > document.querySelector('.nt').clientWidth) out.push('sideways scroll');
  return out }"""

with sync_playwright() as p:
    b = p.chromium.launch()
    pg = b.new_page(viewport={"width": 1440, "height": 900})
    errors = []
    pg.on("pageerror", lambda e: errors.append(str(e)))
    pg.goto(URL); pg.wait_for_timeout(900)

    pg.get_by_role("button", name="New tab", exact=True).click(); pg.wait_for_timeout(400)
    for w, h in ((1920, 1080), (1440, 900), (1250, 800), (1100, 700), (1001, 700), (900, 700), (640, 700)):
        pg.set_viewport_size({"width": w, "height": h}); pg.wait_for_timeout(120)
        over = pg.evaluate(OVERLAPS)
        check(f"New Tab: nothing overlaps at {w}", not over, over)
    pg.set_viewport_size({"width": 1440, "height": 900}); pg.wait_for_timeout(120)
    ends = pg.evaluate("['.nt .l', '.nt .r'].map((s) => Math.round(document.querySelector(s).getBoundingClientRect().bottom))")
    check("New Tab: both sides end on the same line", ends[0] == ends[1], ends)

    icons = {}
    for page in ("history", "downloads", "extensions", "overview", "settings"):
        go(pg, "threadix://" + page)
        icons[page] = pg.locator(".tab.on .tab-i").inner_html()
    check("each page has an icon of its own in the strip", len(set(icons.values())) == 5)

    go(pg, "chrome://history/")
    check("Chrome's address for history opens ours", pg.locator("h1").inner_text() == "History")
    check("history is under a day", pg.locator(".sec2").first.inner_text() in ("Today", "Yesterday"), pg.locator(".sec2").all_inner_texts())
    pg.fill('input[aria-label="Search history"]', "zzzz"); pg.wait_for_timeout(150)
    check("a search with no match says so", pg.get_by_text("No matches").count() == 1)

    go(pg, "threadix://overview")
    pg.locator(".ov-c", has_text="Downloads").click(); pg.wait_for_timeout(300)
    check("the overview opens a page", pg.locator("h1").inner_text() == "Downloads")

    go(pg, "threadix://extensions")
    check("what an extension can do is in words", pg.get_by_text("Read and change everything on every site").count() == 1)
    pg.get_by_role("switch", name="Sample blocker on").click(); pg.wait_for_timeout(200)
    check("turning one off waits for a restart, and says so", pg.get_by_text("Turns off when you restart Threadix").count() == 1 and pg.get_by_role("status").filter(has_text="open it again").count() == 1)
    pg.get_by_role("switch", name="Sample blocker on").click(); pg.wait_for_timeout(200)
    check("turning it back on leaves nothing to do", pg.get_by_text("when you restart").count() == 0)
    remove = pg.locator(".ex", has_text="My own tool").get_by_role("button", name="Remove")
    remove.click(); pg.wait_for_timeout(100)
    check("one press does not remove", pg.locator(".ex").count() == 2)
    pg.get_by_role("button", name="Press again to remove").click(); pg.wait_for_timeout(200)
    check("the second press does", pg.locator(".ex").count() == 1)
    pg.fill('input[aria-label="Address of an extension in the store"]', "nonsense"); pg.keyboard.press("Enter"); pg.wait_for_timeout(200)
    check("a refusal is shown and the text is kept", pg.get_by_role("alert").count() == 1 and pg.input_value('input[aria-label="Address of an extension in the store"]') == "nonsense")

    pg.click(".ext-btn"); pg.wait_for_timeout(200)
    items = pg.get_by_role("menuitem").all_inner_texts()
    check("the toolbar lists the extensions with a popup", items == ["Sample blocker", "Manage extensions"], items)
    pg.get_by_role("menuitem", name="Manage extensions").click(); pg.wait_for_timeout(200)

    check("no add button on ordinary pages", pg.locator(".add-ext").count() == 0)
    go(pg, f"https://chromewebstore.google.com/detail/x/{ID}")
    check("an extension's page in the store offers to add it", pg.get_by_role("button", name="Add to Threadix").count() == 1)
    pg.get_by_role("button", name="Add to Threadix").click(); pg.wait_for_timeout(300)
    check("a failed add says why and stays put", pg.get_by_text("only be added on Windows").count() == 1 and pg.locator(".add-ext").count() == 1)

    check("no script errors", not errors, errors)
    b.close()
print("ALL PASSED" if not failed else f"FAILED: {failed}")
sys.exit(1 if failed else 0)
