"""Sessions UI behaviour (browser mode, mock backend + src/lib/ws-local.ts). Needs: pip install playwright && playwright install chromium.
   Start the UI first: npm run dev    then:    python3 tests/panes_behaviour.py
   Checks docs/LAYOUT.md model A: shared tabs, isolated chips that toggle resizable panes, address bar opens tabs,
   broadcast prompt for open panes. Asserts the native-view commands the UI would send to Rust."""
import os, sys, tempfile
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")  # Windows runners default to cp1252
from playwright.sync_api import sync_playwright

BASE = os.environ.get("THREADIX_URL", "http://localhost:1420/?demo")
ok = True
def check(name, cond, extra=""):
    global ok
    print(("PASS " if cond else "FAIL ") + name + (" — " + str(extra) if extra and not cond else ""))
    ok = ok and bool(cond)

OMNI = 'input[aria-label="Search or enter address"]'
with sync_playwright() as p:
    b = p.chromium.launch()
    ctx = b.new_context(viewport={"width": 1280, "height": 800})
    pg = ctx.new_page()
    errs = []
    pg.on("pageerror", lambda e: errs.append(str(e)))
    pg.on("console", lambda m: errs.append(m.text) if m.type == "error" else None)
    pg.add_init_script("window.__txCalls=[]")
    pg.goto(BASE); pg.wait_for_timeout(900)
    calls = lambda c: [x for x in pg.evaluate("window.__txCalls") if x["cmd"] == c]
    titles = lambda: pg.locator(".tab > span").all_inner_texts()
    # Workspace commands are answered by ws-local.ts, which saves the workspace with kv_set: that is what we can observe.
    import json
    saves = lambda: [json.loads(c["args"]["value"]) for c in calls("kv_set") if c["args"]["key"] == "workspace"]
    widths = lambda: [round(pg.locator(".split > .cell").nth(i).bounding_box()["width"]) for i in range(pg.locator(".split > .cell").count())]

    # 1. first start imports the M1 tabs once; no panes, no chips yet
    check("M1 web tabs imported, blank tab dropped", titles() == ["board.example.com", "notes.example.com", "weather.example.com"] or len(titles()) == 3, titles())
    check("no pane and no divider before a chip is opened", pg.locator(".pn").count() == 0 and pg.locator(".dv").count() == 0)
    check("empty toolbar offers 'Add session'", pg.get_by_role("button", name="Add a session").inner_text().strip() == "Add session")

    # 2. add a chip from the popular list: chip + pane open, view in its own profile
    pg.get_by_role("button", name="Add a session").click()
    check("add popover lists popular sites", pg.get_by_role("button", name="Claude").count() == 1)
    pg.get_by_role("button", name="Claude").click(); pg.wait_for_timeout(500)
    check("Claude chip exists and is pressed", pg.locator('.chip[aria-pressed="true"]').count() == 1 and pg.locator(".chip-list .chip").first.inner_text() == "Claude")
    check("one pane opens beside the tab page", pg.locator(".pn").count() == 1 and pg.locator(".split > .cell").count() == 2)
    vc = [c["args"]["args"] for c in calls("view_create")]
    iso = [a for a in vc if a["label"].startswith("pane-iso-")]
    check("pane view uses label pane-iso-<id> and profile isolated:<id>", len(iso) == 1 and iso[0]["profile"] == "isolated:" + iso[0]["label"][len("pane-iso-"):] and iso[0]["url"] == "https://claude.ai/new", iso)
    check("tab page keeps the shared profile", any(a["label"].startswith("tab-") and a["profile"] == "shared" for a in vc), vc)
    check("broadcast prompt appears with a pane open", pg.locator('textarea[aria-label="Prompt for all panes"]').count() == 1)

    # 3. a second chip typed by hand
    pg.get_by_role("button", name="Add a session").click()
    pg.fill('input[aria-label="Address"]', "example.org/docs"); pg.fill('input[aria-label="Name"]', "Docs"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    check("second chip added and opened", pg.locator(".chip-list .chip").count() == 2 and pg.locator(".pn").count() == 2)
    pg.get_by_role("button", name="Add a session").click()
    pg.fill('input[aria-label="Address"]', "just some words"); pg.get_by_role("button", name="Add", exact=True).click()
    check("a plain search is refused as a session address", pg.get_by_role("alert").count() == 1)
    pg.keyboard.press("Escape"); pg.wait_for_timeout(200)
    check("Escape closes the popover", pg.locator(".pop").count() == 0)

    # 4. widths: three cells fill the row; divider drag; double click resets; persistence
    w0 = widths()
    row = pg.locator(".split").bounding_box()
    check("tab page + 2 panes + 2 gutters fill the row", abs(sum(w0) + 24 - row["width"]) <= 2, (w0, row["width"]))
    pg.wait_for_timeout(900); s0 = len(saves())
    dv = pg.locator(".dv").nth(0).bounding_box()
    pg.mouse.move(dv["x"] + 6, dv["y"] + 200); pg.mouse.down(); pg.mouse.move(dv["x"] + 106, dv["y"] + 200, steps=6); pg.mouse.up(); pg.wait_for_timeout(300)
    w1 = widths()
    check("divider drag widens the tab page and shrinks its neighbour only", w1[0] > w0[0] + 80 and w1[1] < w0[1] - 80 and abs(w1[2] - w0[2]) <= 1 and abs(sum(w1) - sum(w0)) <= 1, (w0, w1))
    check("the whole drag is saved ONCE, with the new ratio", len(saves()) == s0 + 1 and saves()[-1]["weights"]["tab"] > 1.1, (s0, len(saves())))
    dv = pg.locator(".dv").nth(0).bounding_box()
    pg.mouse.move(dv["x"] + 6, dv["y"] + 200); pg.mouse.down(); pg.mouse.move(0, dv["y"] + 200, steps=8); pg.mouse.up(); pg.wait_for_timeout(300)
    check("a pane never goes below its minimum width", min(widths()) >= 239, widths())
    wb = widths(); pg.wait_for_timeout(800)
    pg.reload(); pg.wait_for_timeout(1000)
    w2 = widths()
    check("pane widths and open panes survive a reload (mock persistence)", pg.locator(".pn").count() == 2 and all(abs(a - b) <= 2 for a, b in zip(w2, wb)) and w2[0] < 260, (wb, w2))
    pg.locator(".dv").nth(0).dblclick(); pg.wait_for_timeout(300)
    w3 = widths()
    check("double-click on a divider resets to equal widths", max(w3) - min(w3) <= 2, w3)
    pg.locator(".dv").nth(1).focus(); pg.keyboard.press("ArrowRight"); pg.wait_for_timeout(300)
    w4 = widths()
    check("arrow keys nudge a divider by 24px", w4[1] - w3[1] == 24 and w4[2] - w3[2] == -24, (w3, w4))

    # 5. chips toggle: closing hides the page (kept loaded), reopening does not create it again
    n_create = len(calls("view_create"))
    pg.locator(".chip-list .chip").nth(1).click(); pg.wait_for_timeout(400)
    check("click on an open chip closes its pane", pg.locator(".pn").count() == 1 and pg.locator('.chip[aria-pressed="true"]').count() == 1)
    hid = [i for c in calls("view_layout") for i in c["args"]["items"] if i["label"].startswith("pane-iso-") and not i["visible"]]
    check("the closed pane's view is hidden, not destroyed", len(hid) >= 1 and not any(c["args"]["label"].startswith("pane-iso-") for c in calls("view_close")))
    pg.locator(".chip-list .chip").nth(1).click(); pg.wait_for_timeout(400)
    check("reopening shows the same view (no second view_create)", pg.locator(".pn").count() == 2 and len(calls("view_create")) == n_create)

    # 6. broadcast goes to open panes only, honours exclusions
    pg.fill('textarea[aria-label="Prompt for all panes"]', "Compare Rust and Go"); pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(300)
    ev = calls("view_eval")
    check("Ctrl+Enter broadcasts to both open panes", len(ev) == 2 and all(e["args"]["label"].startswith("pane-iso-") and "Compare Rust and Go" in e["args"]["js"] for e in ev), ev)
    check("each pane got its own provider adapter", any("ProseMirror" in e["args"]["js"] for e in ev))
    check("draft cleared after send", pg.input_value('textarea[aria-label="Prompt for all panes"]') == "")
    pg.locator(".bc .tog").nth(1).click()
    pg.fill('textarea[aria-label="Prompt for all panes"]', "second"); pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(300)
    check("an excluded pane is skipped", len(calls("view_eval")) == 3)
    pg.locator(".chip-list .chip").nth(1).click(); pg.locator(".chip-list .chip").nth(0).click(); pg.wait_for_timeout(300)
    check("with every pane closed the prompt bar and dividers go away", pg.locator(".bc").count() == 0 and pg.locator(".dv").count() == 0)
    pg.locator(".chip-list .chip").nth(0).click(); pg.locator(".chip-list .chip").nth(1).click(); pg.wait_for_timeout(300)

    # 7. the address bar opens tabs
    n = pg.locator(".tab").count()
    pg.click(OMNI); pg.keyboard.type("example.net/page"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    check("Enter in the address bar opens a NEW tab and activates it", pg.locator(".tab").count() == n + 1 and pg.locator(".tab.on > span").inner_text() == "example.net", (n, titles()))
    check("opening that tab did not touch the panes", pg.locator(".pn").count() == 2)
    last = saves()[-1]
    check("the new tab is saved in the workspace and active", last["tabs"][-1]["url"].startswith("https://example.net/") and last["activeTab"] == last["tabs"][-1]["id"], last["tabs"][-1])
    pg.keyboard.press("Control+l"); pg.keyboard.type("example.com/alt"); pg.keyboard.press("Alt+Enter"); pg.wait_for_timeout(500)
    check("Alt+Enter navigates the current tab instead", pg.locator(".tab").count() == n + 1 and "example.com/alt" in pg.input_value(OMNI), (pg.locator(".tab").count(), pg.input_value(OMNI)))
    pg.keyboard.press("Control+t"); pg.wait_for_timeout(400)
    n2 = pg.locator(".tab").count()
    pg.keyboard.type("filled.example.io"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    check("typing on a blank New Tab fills it (no stray blank tab)", pg.locator(".tab").count() == n2 and pg.locator(".tab.on > span").inner_text() == "filled.example.io", titles())

    # 8. tab strip: reorder by dragging commits ONE tab_move; close + reopen
    pg.wait_for_timeout(900); s0 = len(saves()); order0 = [t["id"] for t in saves()[-1]["tabs"]]
    before = titles(); box = pg.locator(".tab").nth(0).bounding_box(); box2 = pg.locator(".tab").nth(2).bounding_box()
    pg.mouse.move(box["x"] + 60, box["y"] + 16); pg.mouse.down(); pg.mouse.move(box["x"] + 120, box["y"] + 16, steps=4); pg.mouse.move(box2["x"] + 90, box2["y"] + 16, steps=8); pg.mouse.up(); pg.wait_for_timeout(300)
    order1 = [t["id"] for t in saves()[-1]["tabs"]]
    check("dragging reorders tabs and saves ONE move", before != titles() and sorted(before) == sorted(titles()) and len(saves()) == s0 + 1 and order1 != order0 and sorted(order1) == sorted(order0), (before, titles(), s0, len(saves())))
    pg.keyboard.press("Control+w"); pg.wait_for_timeout(300)
    check("closing a tab closes its native view", any(c["args"]["label"].startswith("tab-") for c in calls("view_close")))
    check("closing a tab keeps the panes", pg.locator(".pn").count() == 2)
    pg.keyboard.press("Control+Shift+t"); pg.wait_for_timeout(400)
    check("Ctrl+Shift+T reopens it", pg.locator(".tab").count() == n2)

    # 9. internal page shares the row with the panes
    pg.keyboard.press("Control+,"); pg.wait_for_timeout(500)
    check("Settings opens in the tab cell next to the panes", pg.locator(".tabcell .page, .tabcell").first.inner_text().find("Settings") >= 0 and pg.locator(".pn").count() == 2)
    pg.screenshot(path=os.path.join(os.environ.get("THREADIX_SHOTS", tempfile.gettempdir()), "threadix-panes.png"))

    # 10. chip menu: edit, reorder with the keyboard, remove
    chip = pg.locator(".chip-list .chip").nth(1)
    chip.click(button="right"); pg.wait_for_timeout(200)
    check("right-click opens the chip menu", pg.get_by_role("menu").count() == 1)
    pg.get_by_role("menuitem", name="Edit…").click(); pg.fill('input[aria-label="Name"]', "Handbook"); pg.get_by_role("button", name="Save").click(); pg.wait_for_timeout(400)
    check("rename shows on the chip and the pane header", pg.locator(".chip-list .chip").nth(1).inner_text() == "Handbook" and pg.locator('.pn[aria-label="Handbook"]').count() == 1)
    pg.locator(".chip-list .chip").nth(1).focus(); pg.keyboard.press("Alt+ArrowLeft"); pg.wait_for_timeout(400)
    check("Alt+Left moves a chip left", pg.locator(".chip-list .chip").first.inner_text() == "Handbook" and [x["name"] for x in saves()[-1]["isolated"]][:2] == ["Handbook", "Claude"], [x["name"] for x in saves()[-1]["isolated"]])
    s0 = len(saves())
    a = pg.locator(".chip-list .chip").nth(0).bounding_box(); c2 = pg.locator(".chip-list .chip").nth(1).bounding_box()
    pg.mouse.move(a["x"] + 20, a["y"] + 16); pg.mouse.down(); pg.mouse.move(a["x"] + 40, a["y"] + 16, steps=3); pg.mouse.move(c2["x"] + c2["width"] - 8, c2["y"] + 16, steps=8); pg.mouse.up(); pg.wait_for_timeout(400)
    check("dragging a chip reorders it, saves ONE move and does not toggle it", pg.locator(".chip-list .chip").first.inner_text() == "Claude" and len(saves()) == s0 + 1 and pg.locator(".pn").count() == 2, (pg.locator(".chip-list .chip").all_inner_texts(), s0, len(saves())))
    pg.locator(".chip-list .chip").nth(1).click(button="right"); pg.get_by_role("menuitem", name="Remove…").click(); pg.wait_for_timeout(200)
    check("remove asks first", pg.get_by_text("Remove Handbook?").count() == 1 and pg.locator(".chip-list .chip").count() == 2)
    pg.get_by_role("button", name="Remove", exact=True).click(); pg.wait_for_timeout(500)
    check("removing a session removes chip, pane and closes its view", pg.locator(".chip-list .chip").count() == 1 and pg.locator(".pn").count() == 1 and any(c["args"]["label"].startswith("pane-iso-") for c in calls("view_close")))

    # 11. limits: 6 panes at most, explained in words
    for i in range(7):
        pg.get_by_role("button", name="Add a session").click(); pg.fill('input[aria-label="Address"]', f"site{i}.example.com"); pg.keyboard.press("Enter"); pg.wait_for_timeout(350)
    check("at most 6 panes open", pg.locator(".pn").count() == 6, pg.locator(".pn").count())
    check("the refusal is explained", "At most 6 panes" in (pg.locator(".toast").inner_text() if pg.locator(".toast").count() else ""))
    row = pg.locator(".split").bounding_box()
    check("7 cells still fit the row without overflow", abs(sum(widths()) + 6 * 12 - row["width"]) <= 2 and pg.evaluate("document.querySelector('.split').scrollWidth <= document.querySelector('.split').clientWidth"), widths())
    pg.screenshot(path=os.path.join(os.environ.get("THREADIX_SHOTS", tempfile.gettempdir()), "threadix-panes-6.png"))

    # 12. a failed view_layout (app locked) is not remembered as sent: bounds are re-sent once it works again
    lab = "pane-iso-" + pg.locator(".pn").first.get_attribute("data-session")
    pg.evaluate("""async () => {
      const h = window.__txHandlers; const real = h.view_layout;
      window.__failLayout = true;
      h.view_layout = (a) => { if (window.__failLayout) throw new Error('locked'); return real ? real(a) : undefined; };
    }""")
    pg.set_viewport_size({"width": 1000, "height": 700}); pg.wait_for_timeout(1200)
    pg.evaluate("window.__failLayout = false"); n_flip = len(calls("view_layout")); pg.wait_for_timeout(1200)
    now = pg.locator(".pn").first.locator(".native-slot").bounding_box()
    after = [i for c in calls("view_layout")[n_flip:] for i in c["args"]["items"] if i["label"] == lab and i["visible"]]
    check("once view_layout works again the current bounds are sent, with no other change", bool(after) and abs(after[-1]["w"] - now["width"]) <= 2 and abs(after[-1]["x"] - now["x"]) <= 2, (after[-1:], now))

    print("console errors:", errs[:5] or "none")
    b.close()
sys.exit(0 if ok and not errs else 1)
