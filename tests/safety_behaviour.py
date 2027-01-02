"""What a page may make the browser say or do, and closing with unsaved work. Run through run_ui.py."""
import json, os, sys
from playwright.sync_api import sync_playwright

URL = os.environ.get("THREADIX_URL", "http://127.0.0.1:4173/?demo")
BOX = 'input[aria-label="Search or enter address"]'
failed = []


def check(name, ok, extra=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {extra}"))
    if not ok:
        failed.append(name)


def go(pg, text):
    pg.click(BOX); pg.keyboard.type(text); pg.keyboard.press("Enter"); pg.wait_for_timeout(350)


def emit(pg, event, payload=None):
    pg.evaluate("([e, p]) => window.__txEmit(e, p)", [event, payload]); pg.wait_for_timeout(300)


def calls(pg, cmd):
    return [c["args"] for c in pg.evaluate("window.__txCalls") if c["cmd"] == cmd]


def saved(pg):
    pg.wait_for_timeout(900)
    return json.loads(pg.evaluate("localStorage.getItem('threadix:kv-app') || '{}'"))


def arrive(pg, label, url):
    emit(pg, "view://load", {"label": label, "url": url, "loading": True})
    emit(pg, "view://load", {"label": label, "url": url, "loading": False})


def on_label(pg):
    return calls(pg, "view_create")[-1]["args"]["label"]


with sync_playwright() as p:
    b = p.chromium.launch()

    def fresh(extra=""):
        pg = b.new_context(viewport={"width": 1280, "height": 800}).new_page(); pg.errors = []
        pg.on("pageerror", lambda e: pg.errors.append(str(e)))
        pg.add_init_script("window.__txCalls = [];")
        pg.goto(URL + extra); pg.wait_for_timeout(700)
        pg.keyboard.press("Control+t"); pg.wait_for_timeout(300)  # a clean tab, with a page yet to be made
        pg.evaluate("window.__txCalls = []; 0")
        return pg

    lock = ".pill .i.secure"

    # the address bar
    pg = fresh()
    go(pg, "https://evil.example/"); label = on_label(pg)
    arrive(pg, label, "https://evil.example/")
    check("a page that has arrived has its lock", pg.locator(lock).count() == 1)
    emit(pg, "view://navigated", {"label": label, "url": "https://bank.example/login"})
    check("a visit that has not arrived does not change the address", "evil.example" in pg.input_value(BOX), pg.input_value(BOX))
    go(pg, "https://other.example/")
    check("an address still on its way has no lock", "other.example" in pg.input_value(BOX) and pg.locator(lock).count() == 0, pg.input_value(BOX))
    arrive(pg, label, "https://other.example/")
    check("it has one once it is there", pg.locator(lock).count() == 1)
    emit(pg, "view://navigated", {"label": label, "url": "https://gone.example/"})
    emit(pg, "view://load-error", {"label": label, "kind": "dns"})
    check("a failed visit shows its own address", "gone.example" in pg.input_value(BOX), pg.input_value(BOX))
    emit(pg, "view://load", {"label": label, "url": "https://gone.example/", "loading": False})
    pages = [h["url"] for h in saved(pg)["history"]]
    check("history has the pages you saw, not the ones that failed", "https://other.example/" in pages and "https://gone.example/" not in pages and "https://bank.example/login" not in pages, pages[:5])

    before = len(calls(pg, "tab_open")) + len(calls(pg, "view_navigate"))
    go(pg, "C:\\Users\\me\\taxes.pdf")
    check("a file's path goes nowhere, and you are told", len(calls(pg, "tab_open")) + len(calls(pg, "view_navigate")) == before and "not sent anywhere" in pg.inner_text("body"))

    # the old page has nothing more to say once you have sent the tab elsewhere
    pg = fresh()
    name = lambda: pg.locator(".tab.on").inner_text()
    go(pg, "https://www.google.example/"); label = on_label(pg)
    arrive(pg, label, "https://www.google.example/"); emit(pg, "view://title", {"label": label, "title": "Google"})
    emit(pg, "view://navigated", {"label": label, "url": "https://slow.example/"})  # a visit under way
    go(pg, "https://videos.example/")
    old = {"label": label, "url": "https://www.google.example/", "title": "Google", "favicon": None, "canBack": False, "canFwd": False, "blocked": 0}
    emit(pg, "view://load", {"label": label, "url": "https://www.google.example/", "loading": False})
    emit(pg, "view://report", old); emit(pg, "view://title", {"label": label, "title": "Google"})
    check("an address you enter stays while its page is on the way", "videos.example" in pg.input_value(BOX) and "Google" not in name(), (pg.input_value(BOX), name()))
    emit(pg, "view://load", {"label": label, "url": "https://videos.example/", "loading": True})
    emit(pg, "view://title", {"label": label, "title": "Videos"})
    emit(pg, "view://load", {"label": label, "url": "https://videos.example/", "loading": False})
    check("the tab takes the new page's name", "Videos" in name(), name())
    emit(pg, "view://load", {"label": label, "url": "https://plain.example/", "loading": True})
    check("on another site the last one's name goes at once", "plain.example" in name(), name())
    emit(pg, "view://load", {"label": label, "url": "https://plain.example/", "loading": False})
    go(pg, "https://nothing.example/")
    emit(pg, "view://load", {"label": label, "url": "https://plain.example/", "loading": False})
    check("a visit that ends without a page goes back to the page you see", "plain.example" in pg.input_value(BOX), pg.input_value(BOX))

    # what you type stays, as in Chrome
    pg.click(BOX); pg.keyboard.type("half an idea"); pg.wait_for_timeout(150)
    pg.evaluate("document.activeElement.blur()"); pg.wait_for_timeout(200)
    check("clicking away keeps what you typed, without the page's lock", pg.input_value(BOX) == "half an idea" and pg.locator(lock).count() == 0, pg.input_value(BOX))
    pg.keyboard.press("Control+t"); pg.wait_for_timeout(300)
    check("another tab has a bar of its own", pg.input_value(BOX) == "", pg.input_value(BOX))
    pg.keyboard.press("Control+w"); pg.wait_for_timeout(400)
    check("coming back to the tab, it is still there", pg.input_value(BOX) == "half an idea", pg.input_value(BOX))
    pg.click(BOX); pg.wait_for_timeout(100)
    arrive(pg, label, "https://plain.example/two")
    check("a page loading while you are in the bar does not take it", pg.input_value(BOX) == "half an idea", pg.input_value(BOX))
    pg.keyboard.press("Escape"); pg.wait_for_timeout(150)
    check("Escape gives the address back", "plain.example/two" in pg.input_value(BOX), pg.input_value(BOX))
    pg.click(BOX); pg.keyboard.type("other"); pg.evaluate("document.activeElement.blur()"); pg.wait_for_timeout(150)
    arrive(pg, label, "https://plain.example/three")
    check("following a link replaces it", "plain.example/three" in pg.input_value(BOX), pg.input_value(BOX))
    pg.click(BOX); pg.keyboard.press("Control+a"); pg.keyboard.press("Delete"); pg.evaluate("document.activeElement.blur()"); pg.wait_for_timeout(150)
    check("an emptied bar shows the address again", "plain.example/three" in pg.input_value(BOX), pg.input_value(BOX))
    pg.click(BOX); pg.keyboard.type("red shoes"); pg.evaluate("document.activeElement.blur()"); pg.wait_for_timeout(150)
    pg.click(BOX); pg.keyboard.press("Enter"); pg.wait_for_timeout(300)
    check("Enter later still uses it", any("red%20shoes" in c["url"] for c in calls(pg, "view_navigate")), calls(pg, "view_navigate"))

    # a flood
    pg = fresh()
    go(pg, "https://a.example/"); label = on_label(pg)
    before = len(calls(pg, "tab_open"))
    pg.evaluate("""async (label) => { for (let i = 0; i < 25; i++) {
        window.__txEmit("view://shortcut", { label, name: "link.open", url: "https://ad.example/" + i, background: true });
        await new Promise((r) => setTimeout(r, 120)); } }""", label)
    pg.wait_for_timeout(400)
    opened = len(calls(pg, "tab_open")) - before
    check("a page cannot open tabs without end", 0 < opened <= 10, opened)

    # a private tab's icon is not fetched by the interface
    pg = fresh()
    pg.keyboard.press("Control+Shift+n"); pg.wait_for_timeout(300)
    asked = []
    pg.on("request", lambda r: asked.append(r.url) if "secret" in r.url else None)
    go(pg, "https://secret.example/"); label = on_label(pg)
    emit(pg, "view://report", {"label": label, "url": "https://secret.example/", "title": "S", "favicon": "https://secret.example/icon.png", "canBack": False, "canFwd": False, "blocked": 0})
    check("a private tab's icon is not fetched outside it", not asked, asked)

    # a page that closes itself
    pg = fresh()
    go(pg, "https://a.example/"); label = on_label(pg)
    emit(pg, "view://closed", {"label": label}); pg.wait_for_timeout(300)
    check("a page that closes itself closes its tab", [c["id"] for c in calls(pg, "tab_close")] == [label[4:]], calls(pg, "tab_close"))

    # AI panes
    pg = fresh()
    pg.keyboard.press("Control+Shift+a"); pg.wait_for_timeout(900)
    panes = [c["args"] for c in calls(pg, "view_create") if c["args"]["label"].startswith("pane-")]
    one = panes[0]; home = one["url"]
    sites = pg.evaluate("(urls) => urls.map((u) => new URL(u).origin)", [home])
    emit(pg, "view://new-window", {"label": one["label"], "url": sites[0] + "/other"}); pg.wait_for_timeout(600)
    check("a session's own link stays in the session", {"label": one["label"], "url": sites[0] + "/other"} in calls(pg, "view_navigate") and not calls(pg, "tab_open"), calls(pg, "tab_open"))
    emit(pg, "view://new-window", {"label": one["label"], "url": "https://elsewhere.example/"})
    check("its link to another site opens a tab", [c["input"] for c in calls(pg, "tab_open")] == ["https://elsewhere.example/"], calls(pg, "tab_open"))
    emit(pg, "view://load", {"label": one["label"], "url": "https://forum.example/", "loading": False})
    pg.evaluate("window.__txCalls = []")
    pg.fill('textarea[aria-label="Prompt for all panes"]', "hello"); pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(300)
    sent = [c["label"] for c in calls(pg, "view_eval")]
    check("a prompt is not typed into another site that is open in a pane", one["label"] not in sent and "Not sent to" in pg.inner_text("body"), sent)

    # closing the window
    pg = fresh()
    go(pg, "https://a.example/")
    emit(pg, "app://closing"); pg.wait_for_timeout(300)
    check("the window closes at once when nothing would be lost", calls(pg, "app_closing") == [{"asking": True}] and len(calls(pg, "app_quit")) == 1, pg.evaluate("window.__txCalls.slice(-4)"))
    pg = fresh("&unsaved")
    go(pg, "https://a.example/")
    emit(pg, "app://closing"); pg.wait_for_timeout(300)
    ask = pg.get_by_role("alertdialog", name="Close Threadix?")
    check("it asks when something would", ask.count() == 1 and not calls(pg, "app_quit"))
    emit(pg, "app://closing")
    check("a second press does not ask twice", ask.count() == 1)
    pg.get_by_role("button", name="Stay", exact=True).click(); pg.wait_for_timeout(300)
    check("Stay keeps it open", ask.count() == 0 and not calls(pg, "app_quit") and calls(pg, "app_closing")[-1] == {"asking": False})
    emit(pg, "app://closing"); pg.wait_for_timeout(300)
    pg.get_by_role("button", name="Close", exact=True).click(); pg.wait_for_timeout(300)
    check("Close closes it", len(calls(pg, "app_quit")) == 1)

    # two questions at once
    pg = fresh("&unsaved")
    go(pg, "https://a.example/"); first = on_label(pg)[4:]
    pg.keyboard.press("Control+t"); pg.wait_for_timeout(300)
    go(pg, "https://b.example/"); second = on_label(pg)[4:]
    emit(pg, "view://closed", {"label": "tab-" + first}); emit(pg, "view://closed", {"label": "tab-" + second})
    pg.get_by_role("button", name="Leave", exact=True).click(); pg.wait_for_timeout(600)
    check("the second question waits for the first", pg.get_by_role("alertdialog", name="Leave this page?").count() == 1 and [c["id"] for c in calls(pg, "tab_close")] == [first], calls(pg, "tab_close"))
    pg.get_by_role("button", name="Leave", exact=True).click(); pg.wait_for_timeout(500)
    check("and is then asked", [c["id"] for c in calls(pg, "tab_close")] == [first, second], calls(pg, "tab_close"))
    check("no script errors", not pg.errors, pg.errors)

print("FAILED" if failed else "ALL PASSED")
sys.exit(1 if failed else 0)
