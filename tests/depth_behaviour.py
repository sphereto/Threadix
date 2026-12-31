"""Everyday features in depth, and what happens when something goes wrong. Run through run_ui.py."""
import json, os, sys
from playwright.sync_api import sync_playwright

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
URL = os.environ.get("THREADIX_URL", "http://127.0.0.1:4173/?demo")
BOX = 'input[aria-label="Search or enter address"]'
failed = []


def check(name, ok, extra=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {extra}"))
    if not ok:
        failed.append(name)


def go(pg, where, new=False):
    pg.click(BOX); pg.keyboard.type(where); pg.keyboard.press("Control+Enter" if new else "Enter"); pg.wait_for_timeout(350)


def saved(pg):
    pg.wait_for_timeout(900)
    return json.loads(pg.evaluate("localStorage.getItem('threadix:kv-app') || '{}'"))


def tabs(pg):
    return pg.evaluate("[...document.querySelectorAll('.tab-list .tab:not([aria-hidden])')].map((t) => t.querySelector('span').innerText)")


def emit(pg, event, payload):
    pg.evaluate("([e, p]) => window.__txEmit(e, p)", [event, payload]); pg.wait_for_timeout(350)


def menu(pg, i, item):
    pg.locator(".tab-list .tab").nth(i).click(button="right"); pg.wait_for_timeout(150)
    pg.get_by_role("menuitem", name=item, exact=True).click(); pg.wait_for_timeout(500)


with sync_playwright() as p:
    b = p.chromium.launch()

    def fresh(setup="", url=URL):
        cx = b.new_context(viewport={"width": 1280, "height": 800}, permissions=["clipboard-read", "clipboard-write"])
        pg = cx.new_page(); pg.errors = []
        pg.on("pageerror", lambda e: pg.errors.append(str(e)))
        pg.add_init_script("window.__txCalls = [];" + setup)
        pg.goto(url); pg.wait_for_timeout(700)
        return pg

    # address bar
    pg = fresh()
    pg.click(BOX); pg.keyboard.type("constructor"); pg.wait_for_timeout(200)
    check("typing 'constructor' does not take the window down", not pg.errors and pg.locator(BOX).count() == 1, pg.errors)
    if pg.locator(BOX).count():
        pg.keyboard.press("Enter")
    pg = fresh()
    go(pg, "https://alpha.example/one", True); go(pg, "https://beta.example/two", True)
    pg.click(BOX); pg.keyboard.type("@hi"); pg.wait_for_timeout(150)
    pg.keyboard.press("Enter"); pg.wait_for_timeout(150)
    check("'@hi' is completed to '@history '", pg.input_value(BOX) == "@history ", pg.input_value(BOX))
    pg.keyboard.type("zzznothing"); pg.wait_for_timeout(250)
    check("a search of history with no match says so", pg.locator(".sug-row").count() == 1 and "Nothing in your history" in pg.locator(".sug-row").inner_text())
    asked = [c for c in pg.evaluate("window.__txCalls") if c["cmd"] == "search_suggest" and "@" in json.dumps(c)]
    check("what you look for in history is not sent for suggestions", not asked, asked)
    pg.keyboard.press("Escape"); pg.keyboard.press("Escape")
    pg.click(BOX); pg.keyboard.type("@tabs alpha"); pg.keyboard.press("Enter"); pg.wait_for_timeout(300)
    check("'@tabs' switches to the tab", "alpha" in pg.locator(".tab.on").inner_text(), pg.locator(".tab.on").inner_text())

    # private tabs
    pg = fresh()
    pg.keyboard.press("Control+Shift+n"); pg.wait_for_timeout(300)
    go(pg, "https://secret.example/start")
    label = pg.evaluate("window.__txCalls.filter((c) => c.cmd === 'view_create').map((c) => c.args.args.label).pop()")
    check("the private tab is private", label.startswith("tab-p"), label)
    emit(pg, "view://report", {"label": label, "url": "https://secret.example/inner", "title": "Inner", "favicon": None, "canBack": True, "canFwd": False, "blocked": 0})
    seen = [h["url"] for h in saved(pg).get("history", []) if "secret" in h["url"]]
    check("moving inside a page in a private tab is not written to history", not seen, seen)
    emit(pg, "view://shortcut", {"label": label, "name": "link.open", "url": "https://secret.example/link", "background": True})
    made = pg.evaluate("window.__txCalls.filter((c) => c.cmd === 'tab_open').map((c) => [c.args.input, !!c.args.private])")
    check("Ctrl+click in a private tab opens a private tab", ["https://secret.example/link", True] in made, made)
    check("nothing about private tabs is saved as closed", not any("secret" in c["url"] for c in saved(pg).get("closed", [])))

    # tabs
    pg = fresh()
    for x in ("a", "b", "c", "d"):
        go(pg, f"https://{x}.example/", True)
    n = len(tabs(pg)); at = tabs(pg).index("b.example")
    menu(pg, at, "Close tab"); pg.keyboard.press("Control+Shift+t"); pg.wait_for_timeout(400)
    check("a reopened tab goes back to its place", tabs(pg).index("b.example") == at and len(tabs(pg)) == n, tabs(pg))
    before = tabs(pg)
    menu(pg, at, "Close other tabs")
    check("closing many tabs leaves the one", tabs(pg) == ["b.example"], tabs(pg))
    pg.get_by_role("button", name="Undo").click(); pg.wait_for_timeout(1200)
    want = [t for t in before if t != "New Tab"]
    check("Undo brings them all back in order", [t for t in tabs(pg) if t != "New Tab"] == want, (before, tabs(pg)))
    menu(pg, tabs(pg).index("c.example"), "Pin tab")
    pg.evaluate("window.__fail = window.__txHandlers.tab_close; window.__txHandlers.tab_close = () => { throw 'no' }; 0")
    closed = len(saved(pg)["closed"]); many = len(tabs(pg))
    pg.keyboard.press("Control+w"); pg.wait_for_timeout(400)
    check("a tab that could not be closed is not listed as closed", len(saved(pg)["closed"]) == closed and len(tabs(pg)) == many)
    pg.evaluate("window.__txHandlers.tab_close = window.__fail; 0")
    menu(pg, 0, "Duplicate tab")
    pins = pg.evaluate("[...document.querySelectorAll('.tab-list .tab')].map((t) => t.classList.contains('pinned'))")
    check("nothing gets in among the pinned tabs", pins == sorted(pins, reverse=True), pins)
    go(pg, "https://copy.example/x", True)
    menu(pg, tabs(pg).index("copy.example"), "Copy address")
    check("the menu copies the address", pg.evaluate("navigator.clipboard.readText()") == "https://copy.example/x")

    # history
    go(pg, "threadix://history", True)
    check("history lists recently closed tabs", pg.get_by_role("region", name="Recently closed").count() == 1 or not saved(pg)["closed"])
    rows = lambda: pg.locator(".hrow:has(.hpick)")
    n = rows().count()
    pg.locator(".hpick").nth(0).check(); pg.locator(".hpick").nth(1).check()
    pg.get_by_role("group", name="Selected pages").get_by_role("button", name="Remove").click(); pg.wait_for_timeout(300)
    check("selected pages are removed together", rows().count() == n - 2, (n, rows().count()))
    pg.get_by_role("button", name="Undo").click(); pg.wait_for_timeout(300)
    check("and Undo puts them back", rows().count() == n, (n, rows().count()))
    pg.fill('input[aria-label="Search history"]', "site:example.com notes"); pg.wait_for_timeout(200)
    check("site: keeps one site", rows().count() == 1, rows().count())
    pg.fill('input[aria-label="Search history"]', "")
    pg.get_by_role("radio", name="Last hour").click(); pg.wait_for_timeout(150)
    check("a time range shows only that time, and Clear names it", rows().count() < n and pg.get_by_role("button", name="Clear last hour").count() == 1, rows().count())
    pg.get_by_role("radio", name="Everything").click(); pg.wait_for_timeout(150)
    pg.get_by_role("button", name="Clear all", exact=True).click()
    check("clearing everything asks again", rows().count() == n)
    pg.get_by_role("button", name="Press again to clear").click(); pg.wait_for_timeout(300)
    check("then history is empty", rows().count() == 0)
    pg.get_by_role("button", name="Undo").click(); pg.wait_for_timeout(300)
    check("clearing can be undone", rows().count() == n)

    # downloads
    go(pg, "threadix://downloads", True)
    more = lambda name: pg.locator(".dr", has_text=name).get_by_role("button", name="More options")
    more("dataset-export").click()
    check("a running download cannot be lost from the list", pg.get_by_role("menuitem", name="Remove from list").count() == 0)
    pg.keyboard.press("Escape"); pg.mouse.click(5, 400)
    more("hero-render").click(); pg.get_by_role("menuitem", name="Delete file").click()
    gone = lambda: [c for c in pg.evaluate("window.__txCalls") if c["cmd"] == "download_remove"]
    check("deleting a file asks again", not gone())
    pg.get_by_role("menuitem", name="Press again to delete").click(); pg.wait_for_timeout(100)
    check("then it is deleted", len(gone()) == 1 and gone()[0]["args"]["deleteFile"], gone())
    pg.evaluate("""() => { const h = window.__txHandlers, real = h.downloads_list; h.downloads_list = (a) => real(a).map((d) => ({ ...d, missing: d.state === 'done' })); window.dispatchEvent(new Event('focus')) }""")
    pg.wait_for_timeout(300)
    check("a file moved elsewhere is shown as gone", pg.get_by_text("File moved or deleted").count() >= 1)

    # bookmarks
    go(pg, "threadix://settings", True)
    first = pg.get_by_role("button", name="Edit Gemini", exact=True)
    first.click()
    form = pg.get_by_role("form", name="Edit Gemini")
    form.get_by_label("Address").fill("not an address"); form.get_by_role("button", name="Save").click()
    check("a bookmark needs a real address", form.get_by_role("alert").count() == 1)
    form.get_by_label("Address").fill("example.org/new"); form.get_by_label("Name").fill("Renamed"); form.get_by_label("Folder").fill("Work")
    form.get_by_role("button", name="Save").click(); pg.wait_for_timeout(200)
    mark = [m for m in saved(pg)["bookmarks"] if m["title"] == "Renamed"]
    check("name, address and folder can be changed", len(mark) == 1 and mark[0]["url"] == "https://example.org/new" and mark[0]["folder"] == "Work", mark)
    pg.get_by_role("button", name="Remove folder Work").click(); pg.wait_for_timeout(200)
    check("a folder can be removed", not any(m.get("folder") == "Work" for m in saved(pg)["bookmarks"]))
    pg.get_by_role("button", name="Undo").click(); pg.wait_for_timeout(200)
    check("and brought back", any(m.get("folder") == "Work" for m in saved(pg)["bookmarks"]))
    check("no script errors", not pg.errors, pg.errors)

    # saving
    pg.evaluate("window.__set = window.__txHandlers.kv_set; window.__n = 0; window.__txHandlers.kv_set = (a) => { if (a.key !== 'app') return window.__set(a); window.__n++; throw 'drive away' }; 0")
    go(pg, "https://later.example/", True); pg.wait_for_timeout(900)
    tried = pg.evaluate("window.__n")
    pg.evaluate("window.__txHandlers.kv_set = window.__set; 0"); pg.wait_for_timeout(4500)
    check("a save that failed is tried again by itself", tried > 0 and any("later.example" in t["url"] for t in saved(pg)["tabs"]), tried)

    good = json.dumps({"bookmarks": [{"id": "1", "title": "Precious", "url": "https://p.example/"}], "history": [], "legacyImported": True})
    pg = fresh("localStorage.setItem('threadix:kv-app', %s);" % json.dumps(good[:-10]), URL.split("?")[0])
    go(pg, "https://x.example/"); pg.wait_for_timeout(900)
    check("damaged data is put aside, not overwritten", "Precious" in (pg.evaluate("localStorage.getItem('threadix:kv-app-damaged')") or ""))
    pg = fresh("localStorage.setItem('threadix:kv-app', JSON.stringify({ history: 5, bookmarks: [null], closed: 'x', legacyImported: true }));", URL.split("?")[0])
    check("wrong kinds of data do not stop the start", pg.locator(BOX).count() == 1 and not pg.errors, pg.errors)

print("FAILED" if failed else "ALL PASSED")
sys.exit(1 if failed else 0)
