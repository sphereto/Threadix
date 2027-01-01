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

    # one look: the same heading, search, filter, row and edges on every page
    LOOK = """() => { const box = (s) => { const e = document.querySelector(s); if (!e) return null; const r = e.getBoundingClientRect(), c = getComputedStyle(e); return [Math.round(r.left), Math.round(r.width), Math.round(r.height), c.borderRadius] };
      const h = document.querySelector('.h1').getBoundingClientRect();
      return { head: [Math.round(h.left), Math.round(h.top), getComputedStyle(document.querySelector('.h1')).fontSize], srch: box('.pg > .ct > .srch'), sg: box('.pg > .ct > .sg'), row: box('.li'), mark: box('.li-i'), card: box('.card')?.slice(0, 2) } }"""
    looks = {}
    for page in ("history", "downloads", "extensions", "overview"):
        go(pg, "threadix://" + page); looks[page] = pg.evaluate(LOOK)
    check("history and downloads are built the same", looks["history"] == looks["downloads"], looks)
    check("every page starts at the same place", len({str(x["head"]) for x in looks.values()}) == 1, looks)

    # menus end where their last item ends
    def gap():
        return pg.evaluate("(() => { const p = document.querySelector('.pp').getBoundingClientRect(), k = [...document.querySelectorAll('.pp .mi, .pp .field, .pp .ft')].pop().getBoundingClientRect(); return Math.round(p.bottom - k.bottom) })()")
    pg.locator(".tab-list .tab").nth(1).click(button="right"); pg.wait_for_timeout(250)
    check("no empty space under the tab menu", 0 <= gap() <= 10, gap())
    check("the tab menu shows icons and keys", pg.locator(".pp .mi svg").count() == pg.locator(".pp .mi").count() and pg.locator(".pp kbd", has_text="Ctrl+W").count() == 1)
    pg.keyboard.press("ArrowDown"); pg.keyboard.press("ArrowDown")
    check("arrow keys move in a menu", pg.evaluate("document.activeElement.textContent") .startswith("Reload"), pg.evaluate("document.activeElement.textContent"))
    pg.mouse.click(5, 500); pg.wait_for_timeout(150)

    pg.get_by_role("button", name="Menu", exact=True).click(); pg.wait_for_timeout(250)
    check("no empty space under the personal menu", 0 <= gap() <= 2, gap())
    check("it has nothing to say about a page when there is none", pg.get_by_role("region", name="This page").count() == 0)
    pg.get_by_role("switch", name="Compact").click(); pg.wait_for_timeout(200)
    check("a tile switches in place", pg.get_by_role("switch", name="Compact").get_attribute("aria-checked") == "true" and pg.evaluate("document.documentElement.dataset.density") == "compact")
    pg.get_by_role("switch", name="Compact").click()
    pg.get_by_role("radio", name="OLED").focus(); pg.keyboard.press("ArrowRight"); pg.wait_for_timeout(200)
    check("arrow keys choose in connected buttons", pg.evaluate("document.documentElement.dataset.theme") == "dim")
    pg.keyboard.press("ArrowLeft"); pg.wait_for_timeout(100)
    pg.get_by_role("menuitem", name="History").click(); pg.wait_for_timeout(300)
    check("its items open pages", pg.locator("h1").inner_text() == "History")
    go(pg, "https://zoom.example/")
    pg.get_by_role("button", name="Menu", exact=True).click(); pg.wait_for_timeout(250)
    pg.get_by_role("button", name="Zoom in").click(); pg.wait_for_timeout(250); pg.get_by_role("button", name="Zoom in").click(); pg.wait_for_timeout(250)
    check("zoom keeps the menu open and shows the new size", pg.get_by_role("button", name="Zoom is 125%").count() == 1, pg.locator(".pm .bgroup").first.inner_text())
    pg.get_by_role("button", name="Zoom is").click(); pg.mouse.click(5, 500); pg.wait_for_timeout(150)
    check("no word of an update when there is none", pg.locator(".pm-u, .nav [aria-label=Menu] .dot").count() == 0)
    go(pg, "threadix://settings"); pg.get_by_role("button", name="Check now").click(); pg.wait_for_timeout(300)
    check("looking for an update says it is the newest", pg.get_by_text("This is the newest version.").count() == 1)
    size = pg.viewport_size
    pg.set_viewport_size({"width": 1000, "height": 520}); pg.wait_for_timeout(200)
    pg.get_by_role("button", name="Menu", exact=True).click(); pg.wait_for_timeout(250)
    check("in a short window the personal menu opens at its top, with Exit in view", pg.evaluate("document.querySelector('.pm .scroll').scrollTop") == 0 and pg.evaluate("document.querySelector('.pm .ft').getBoundingClientRect().bottom <= innerHeight"))
    pg.mouse.click(5, 400); pg.set_viewport_size(size); pg.wait_for_timeout(200)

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

    # an update that is there
    pg = b.new_page(viewport={"width": 1280, "height": 860})
    pg.add_init_script("window.__txCalls = []")
    pg.goto(URL + "&update"); pg.wait_for_timeout(900)
    go(pg, "threadix://settings"); pg.get_by_role("button", name="Check now").click(); pg.wait_for_timeout(300)
    check("an update that is ready can be installed from Settings", pg.get_by_role("button", name="Restart to update").count() == 1)
    check("the menu button carries a dot", pg.locator(".nav [aria-label=Menu] .dot").count() == 1)
    pg.evaluate("window.__done = 0; window.__txHandlers.update_restart = () => { window.__done++ }; 0")
    pg.get_by_role("button", name="Menu", exact=True).click(); pg.wait_for_timeout(300)
    check("the menu says which version is ready", pg.get_by_text("Threadix 9.9.9 is ready").count() == 1)
    shot = os.environ.get("THREADIX_MENU_SHOT")
    if shot:
        pg.screenshot(path=shot)
    pg.get_by_role("button", name="Restart", exact=True).click(); pg.wait_for_timeout(200)
    check("with a download running, Restart warns first", pg.evaluate("window.__done") == 0 and pg.get_by_text("Restarting will stop a download").count() == 1)
    pg.get_by_role("button", name="Restart to update").click(); pg.wait_for_timeout(200)
    check("pressed again, it restarts", pg.evaluate("window.__done") == 1)

    check("no script errors", not errors, errors)
    b.close()
print("ALL PASSED" if not failed else f"FAILED: {failed}")
sys.exit(1 if failed else 0)
