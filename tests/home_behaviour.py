"""The New Tab page: its two piles of cards, and editing widgets and wallpaper. Run through run_ui.py."""
import base64, os, sys
from playwright.sync_api import sync_playwright

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
URL = os.environ.get("THREADIX_URL", "http://127.0.0.1:4173/?demo&many")
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
failed = []


def check(name, ok, extra=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {extra}"))
    if not ok:
        failed.append(name)


def home(pg):
    pg.goto(URL); pg.wait_for_timeout(800)
    pg.get_by_role("button", name="New tab", exact=True).click(); pg.wait_for_timeout(400)


def order(pg):
    return pg.evaluate("[...document.querySelectorAll('.wg')].map((e) => e.dataset.id)")


def drag(pg, x0, y0, x1, y1, drop=True):
    pg.mouse.move(x0, y0); pg.mouse.down(); pg.mouse.move((x0 + x1) / 2, (y0 + y1) / 2, steps=5); pg.mouse.move(x1, y1, steps=5)
    if drop:
        pg.mouse.up(); pg.wait_for_timeout(300)


def middle(pg, selector):
    r = pg.locator(selector).bounding_box()
    return r["x"] + r["width"] / 2, r["y"] + r["height"] / 2


PAGE = "(() => { const n = document.querySelector('.nt'); return [n.scrollHeight, n.scrollWidth - n.clientWidth] })()"
LIST = "(() => { const l = document.querySelector('.act-list'), n = document.querySelector('.nt').getBoundingClientRect(); return { bottom: l.getBoundingClientRect().bottom, page: n.bottom, max: l.scrollHeight - l.clientHeight, top: l.scrollTop } })()"

with sync_playwright() as p:
    b = p.chromium.launch()
    pg = b.new_page(viewport={"width": 1440, "height": 900})
    pg.set_default_timeout(4000)
    errors = []
    pg.on("pageerror", lambda e: errors.append(str(e)))
    home(pg)

    # ── the pile ──
    before = pg.evaluate(PAGE)
    news = pg.locator(".act-in .c.f").nth(1)
    check("at most 100 are counted", "99 more" in news.inner_text(), news.inner_text())
    news.click(); pg.wait_for_timeout(500)
    check("opening it shows 100", pg.locator(".act-list li").count() == 100)
    for h in (900, 700, 520):
        pg.set_viewport_size({"width": 1440, "height": h}); pg.wait_for_timeout(120)
        l = pg.evaluate(LIST)
        check(f"100 cards scroll inside their own space at height {h}", l["max"] > 1000 and (h < 900 or l["bottom"] <= l["page"]), l)
    pg.set_viewport_size({"width": 1440, "height": 900}); pg.wait_for_timeout(120)
    check("the page itself does not grow", pg.evaluate(PAGE) == before, [before, pg.evaluate(PAGE)])
    pg.mouse.move(*middle(pg, ".act-list")); pg.mouse.wheel(0, 600); pg.wait_for_timeout(300)
    check("the wheel scrolls the cards", pg.evaluate(LIST)["top"] > 300)
    pg.evaluate("document.querySelector('.act-list').scrollTop = 0"); pg.wait_for_timeout(100)

    first = pg.locator(".act-list li").first
    first.hover(); first.locator(".x").click(); pg.wait_for_timeout(200)
    check("the cross dismisses one", pg.locator(".act-list li").count() == 100 and "Notice 2" in pg.locator(".act-list li").first.inner_text(), pg.locator(".act-list li").first.inner_text())
    x, y = middle(pg, ".act-list li:first-child")
    tabs = pg.locator(".tab").count()
    drag(pg, x, y, x - 40, y)
    check("a short swipe puts it back and opens nothing", "Notice 2" in pg.locator(".act-list li").first.inner_text() and pg.locator(".tab").count() == tabs)
    drag(pg, x, y, x - 160, y)
    check("a long swipe dismisses it", "Notice 3" in pg.locator(".act-list li").first.inner_text())
    pg.locator(".act-list .row").first.focus(); pg.keyboard.press("Escape"); pg.wait_for_timeout(200)
    check("Escape closes the pile", pg.locator(".act-list").count() == 0)
    pg.locator(".act-in .c.f").nth(1).click(); pg.wait_for_timeout(200)
    pg.get_by_role("button", name="Clear all").click(); pg.wait_for_timeout(300)
    check("clearing all closes it and says so", pg.locator(".act-list").count() == 0 and pg.get_by_text("all caught up").count() == 1)

    # ── editing ──
    was = order(pg)
    pg.get_by_role("button", name="Edit home page").click(); pg.wait_for_timeout(300)
    tabs = pg.locator(".tab").count()
    x0, y0 = middle(pg, '.wg[data-id="mail"]'); x1, y1 = middle(pg, '.wg[data-id="docs"]')
    pg.mouse.click(x0, y0); pg.wait_for_timeout(200)
    check("pressing a widget chooses it instead of opening it", pg.locator(".tab").count() == tabs and pg.locator(".wg.sel").get_attribute("data-id") == "mail")
    drag(pg, x0, y0, x1, y1)
    moved = order(pg)
    check("a widget can be dragged to another place", moved != was and sorted(moved) == sorted(was), moved)
    check("nothing is left hanging after the drop", pg.evaluate("[...document.querySelectorAll('.wg')].every((e) => !e.style.translate && !e.classList.contains('dragging'))"))
    pg.get_by_role("button", name="Undo").click(); pg.wait_for_timeout(200)
    check("one undo takes the whole drag back", order(pg) == was, order(pg))

    size = lambda i: pg.evaluate("(i) => { const e = document.querySelector(`.wg[data-id=\"${i}\"]`); return [e.style.getPropertyValue('--w'), e.style.getPropertyValue('--h')] }", i)
    r = pg.locator('.wg[data-id="focus"] .wg-size').bounding_box()
    drag(pg, r["x"] + 10, r["y"] + 10, r["x"] + 3000, r["y"] + 3000)
    check("the corner sizes it, never past the page", size("focus") == ["12", "3"], size("focus"))
    pg.keyboard.press("Control+z"); pg.wait_for_timeout(200)
    check("Ctrl+Z undoes", size("focus") == ["5", "2"], size("focus"))
    pg.locator('.wg[data-id="mail"]').focus(); pg.keyboard.press("ArrowLeft"); pg.wait_for_timeout(200)
    check("the keyboard moves a widget", order(pg)[0] == "mail" and pg.evaluate("document.activeElement.dataset.id") == "mail", order(pg))
    pg.keyboard.press("Shift+ArrowRight"); pg.wait_for_timeout(100)
    check("and sizes it", size("mail") == ["5", "1"], size("mail"))

    pg.locator(".he .btn", has_text="Link").click(); pg.wait_for_timeout(300)
    pg.locator(".he-opt").get_by_label("Address", exact=True).fill("not an address"); pg.keyboard.press("Enter"); pg.wait_for_timeout(100)
    check("a link needs a real address", pg.get_by_role("alert").count() == 1)
    pg.locator(".he-opt").get_by_label("Address", exact=True).fill("example.org/x"); pg.keyboard.press("Enter")
    pg.locator(".he-opt").get_by_label("Name", exact=True).fill("My link"); pg.wait_for_timeout(200)
    check("a new link shows its name", pg.locator(".wg.sel").get_by_text("My link").count() == 1 and pg.locator(".wg.sel").get_by_text("example.org").count() == 1)
    pg.locator(".he .btn", has_text="World clock").click(); pg.wait_for_timeout(200)
    pg.locator(".he-opt").get_by_label("Place", exact=True).select_option("Asia/Tokyo"); pg.wait_for_timeout(100)
    check("a clock shows its place", pg.locator(".wg.sel").get_by_text("Tokyo").count() == 1)
    pg.locator(".wg.sel .wg-x").click(); pg.wait_for_timeout(200)
    check("the cross removes a widget", len(order(pg)) == 7, order(pg))
    pg.locator(".he .btn", has_text="Note").click(); pg.wait_for_timeout(200)

    pg.get_by_role("radio", name="Wallpaper", exact=True).click()
    pg.get_by_role("radio", name="Tide").click(); pg.wait_for_timeout(100)
    check("a wallpaper shows at once", pg.locator(".wall").count() == 1)
    pg.set_input_files('input[type="file"]', {"name": "x.txt", "mimeType": "image/png", "buffer": b"not a picture"}); pg.wait_for_timeout(300)
    check("a file that is no picture is refused", pg.get_by_role("alert").count() == 1 and pg.get_by_role("radio", name="Tide").get_attribute("aria-checked") == "true")
    pg.set_input_files('input[type="file"]', {"name": "x.png", "mimeType": "image/png", "buffer": PNG}); pg.wait_for_timeout(500)
    check("your own picture becomes the wallpaper", pg.get_by_role("radio", name="Yours").get_attribute("aria-checked") == "true")
    pg.get_by_role("radio", name="Page", exact=True).click()
    pg.get_by_role("switch", name="Numbers").click(); pg.wait_for_timeout(100)
    check("a part of the page can be hidden", pg.locator(".stats").count() == 0)
    for w in (1440, 1100, 900, 640):
        pg.set_viewport_size({"width": w, "height": 700}); pg.wait_for_timeout(100)
        check(f"editing fits at {w}", pg.evaluate(PAGE)[1] <= 0 and pg.evaluate("document.querySelector('.he').getBoundingClientRect().bottom <= innerHeight"))
    pg.set_viewport_size({"width": 1440, "height": 900})
    pg.get_by_role("button", name="Done").click(); pg.wait_for_timeout(200)
    pg.locator(".note textarea").fill("Buy milk"); pg.wait_for_timeout(500)
    kept = order(pg)

    home(pg)
    check("everything is kept after a restart", order(pg) == kept and pg.locator(".stats").count() == 0 and pg.locator(".wall").count() == 1 and pg.locator(".note textarea").input_value() == "Buy milk", [order(pg), kept])
    tabs = pg.locator(".tab").count()
    pg.locator(".wg", has_text="My link").locator("button.w").click(); pg.wait_for_timeout(300)
    check("the new link opens", pg.locator(".tab").count() == tabs + 1 or "example.org" in pg.locator(".tab.on").inner_text())

    home(pg)
    pg.get_by_role("button", name="Edit home page").click(); pg.wait_for_timeout(200)
    pg.get_by_role("button", name="Start over").click(); pg.wait_for_timeout(200)
    check("starting over brings the usual page back", order(pg) == was and pg.locator(".wall").count() == 0, order(pg))
    pg.keyboard.press("Escape"); pg.wait_for_timeout(200)
    check("Escape ends the editing", pg.locator(".he").count() == 0)

    check("no script errors", not errors, errors)
    b.close()
print("ALL PASSED" if not failed else f"FAILED: {failed}")
sys.exit(1 if failed else 0)
