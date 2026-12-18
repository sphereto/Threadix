"""Sessions UI behaviour (browser mode, mock backend + src/lib/ws-local.ts). Needs: pip install playwright && playwright install chromium.
   Start the UI first: npm run dev    then:    python3 tests/panes_behaviour.py
   Checks docs/LAYOUT.md: shared tabs OR isolated sessions side by side, never both; profiles; Ctrl+Tab.
   Asserts the native-view commands the UI would send to Rust."""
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
    titles = lambda: pg.locator(".tab:not([aria-hidden]) > span").all_inner_texts()
    # Workspace commands are answered by ws-local.ts, which saves the workspace with kv_set: that is what we can observe.
    import json
    saves = lambda: [json.loads(c["args"]["value"]) for c in calls("kv_set") if c["args"]["key"] == "workspace"]
    widths = lambda: [round(pg.locator(".split > .cell").nth(i).bounding_box()["width"]) for i in range(pg.locator(".split > .cell").count())]

    menu = lambda item: (pg.get_by_role("button", name="Profiles and sessions").click(), pg.get_by_role("menuitem", name=item).click())
    def add(address, name=""):
        menu("Add session…")
        pg.fill('input[aria-label="Address"]', address)
        if name: pg.fill('input[aria-label="Name"]', name)
        pg.keyboard.press("Enter"); pg.wait_for_timeout(350)
    chips = lambda: pg.locator(".chip-list .chip")
    panes = lambda: pg.locator(".pn").count()
    tabview = lambda: pg.locator(".tabcell").count() == 1 and panes() == 0
    on_tab = lambda: pg.locator(".tab.on > span").inner_text() if pg.locator(".tab.on").count() else None
    shot = lambda n: pg.screenshot(path=os.path.join(os.environ.get("THREADIX_SHOTS", tempfile.gettempdir()), n))

    # 1. toolbar order and first start
    check("first start imports the old tabs and shows a tab", len(titles()) == 3 and tabview(), titles())
    x = lambda sel: pg.locator(sel).first.bounding_box()["x"]
    check("no + button on the bar", pg.locator(".chip-add, .chip-add-wide").count() == 0)

    # 2. the v menu adds a session; sessions replace the tab page
    pg.get_by_role("button", name="Profiles and sessions").click()
    check("menu lists the profile and 'Add session'", pg.get_by_role("menuitemradio", name="Profile 1").get_attribute("aria-checked") == "true" and pg.get_by_role("menuitem", name="Add session…").count() == 1)
    pg.get_by_role("menuitem", name="Add session…").click()
    pg.get_by_role("button", name="Claude", exact=True).click(); pg.wait_for_timeout(500)
    check("a session opens ALONE, without the tab page", panes() == 1 and pg.locator(".tabcell").count() == 0 and pg.locator(".split > .cell").count() == 1)
    check("order is: v, chips, search bar", x(".profile-btn") < x(".chip-list .chip") < x(".pill"))
    check("no tab looks current and the address bar is empty", on_tab() is None and pg.input_value(OMNI) == "" and pg.get_by_role("button", name="Back").is_disabled())
    iso = [c["args"]["args"] for c in calls("view_create") if c["args"]["args"]["label"].startswith("pane-iso-")]
    check("the pane has its own profile", len(iso) == 1 and iso[0]["profile"] == "isolated:" + iso[0]["label"][len("pane-iso-"):], iso)
    add("example.org/docs", "Docs"); add("example.net/wiki", "Wiki")
    check("three sessions side by side", panes() == 3 and chips().count() == 3 and pg.locator(".dv").count() == 2)
    menu("Add session…"); pg.fill('input[aria-label="Address"]', "just some words"); pg.get_by_role("button", name="Add", exact=True).click()
    check("a plain search is refused as a session address", pg.get_by_role("alert").count() == 1)
    pg.keyboard.press("Escape"); pg.wait_for_timeout(200)

    # 3. widths
    w0 = widths(); row = pg.locator(".split").bounding_box()
    check("panes and gutters fill the row", abs(sum(w0) + 24 - row["width"]) <= 2, (w0, row["width"]))
    pg.wait_for_timeout(900); s0 = len(saves())
    dv = pg.locator(".dv").nth(0).bounding_box()
    pg.mouse.move(dv["x"] + 6, dv["y"] + 200); pg.mouse.down(); pg.mouse.move(dv["x"] + 86, dv["y"] + 200, steps=6); pg.mouse.up(); pg.wait_for_timeout(300)
    w1 = widths()
    check("a divider drag changes its two neighbours only, saved once", w1[0] > w0[0] + 60 and w1[1] < w0[1] - 60 and abs(w1[2] - w0[2]) <= 1 and len(saves()) == s0 + 1, (w0, w1))
    wb = widths(); pg.wait_for_timeout(800); pg.reload(); pg.wait_for_timeout(1000)
    check("open sessions and widths survive a reload", panes() == 3 and all(abs(a - b) <= 2 for a, b in zip(widths(), wb)), (wb, widths()))
    pg.locator(".dv").nth(0).dblclick(); pg.wait_for_timeout(300)
    check("double-click resets to equal widths", max(widths()) - min(widths()) <= 2, widths())
    shot("threadix-panes.png")

    # 4. broadcast
    pg.fill('textarea[aria-label="Prompt for all panes"]', "Compare Rust and Go"); pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(300)
    check("Ctrl+Enter sends to every open session", len(calls("view_eval")) == 3)

    # 5. clicking a tab shows it and closes the sessions
    pg.locator(".tab:not([aria-hidden])").nth(1).click(); pg.wait_for_timeout(500)
    check("clicking a tab shows only that tab", tabview() and pg.locator('.chip[aria-pressed="true"]').count() == 0 and on_tab() == titles()[1], (panes(), on_tab()))
    check("session pages are hidden, not closed", not any(c["args"]["label"].startswith("pane-iso-") for c in calls("view_close")))

    # 6. Ctrl+Tab: from sessions back to the last tab, then onwards like Chrome
    for key in ("Control+Tab", "Control+Shift+Tab"):
        chips().nth(0).click(); pg.wait_for_timeout(300)
        pg.keyboard.press(key); pg.wait_for_timeout(300)
        check(f"{key} from sessions returns to the tab you were on", tabview() and on_tab() == titles()[1], (on_tab(), panes()))
    pg.keyboard.press("Control+Tab"); pg.wait_for_timeout(300)
    check("the next Ctrl+Tab moves on", on_tab() == titles()[2], on_tab())
    pg.keyboard.press("Control+Shift+Tab"); pg.wait_for_timeout(300)
    check("Ctrl+Shift+Tab moves back", on_tab() == titles()[1], on_tab())
    chips().nth(0).click(); pg.wait_for_timeout(300)
    n = pg.locator(".tab:not([aria-hidden])").count(); pg.keyboard.press("Control+w"); pg.wait_for_timeout(300)
    check("Ctrl+W never closes a hidden tab", pg.locator(".tab:not([aria-hidden])").count() == n)

    # 7. searching from the sessions opens a tab
    pg.click(OMNI); pg.keyboard.type("example.net/page"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    check("a search from the sessions opens a new tab and shows it", pg.locator(".tab:not([aria-hidden])").count() == n + 1 and tabview() and on_tab() == "example.net", (titles(), panes()))
    chips().nth(0).click(); pg.wait_for_timeout(300)
    pg.keyboard.press("Control+,"); pg.wait_for_timeout(500)
    check("Settings opens on its own", tabview() and "Settings" in pg.locator(".tabcell").inner_text())

    # 8. profiles: one at a time, starting closed
    chips().nth(0).click(); pg.wait_for_timeout(300)
    menu("New profile…"); pg.fill('input[aria-label="Profile name"]', "Work"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    check("a new profile is empty and shows the tab", chips().count() == 0 and tabview())
    add("work.example.com", "Mail")
    check("sessions belong to the shown profile", chips().all_inner_texts() == ["Mail"] and panes() == 1)
    pg.get_by_role("button", name="Profiles and sessions").click(); pg.get_by_role("menuitemradio", name="Profile 1").click(); pg.wait_for_timeout(500)
    check("switching profile shows its sessions, all closed", chips().count() == 3 and tabview() and pg.locator('.chip[aria-pressed="true"]').count() == 0, (chips().all_inner_texts(), panes()))
    menu("Rename profile…"); pg.fill('input[aria-label="Profile name"]', "Home"); pg.keyboard.press("Enter"); pg.wait_for_timeout(400)
    check("rename is saved", [q["name"] for q in saves()[-1]["profiles"]] == ["Home", "Work"], saves()[-1]["profiles"])
    pg.get_by_role("button", name="Profiles and sessions").click(); pg.get_by_role("menuitemradio", name="Work").click(); pg.wait_for_timeout(400)
    menu("Delete profile…"); pg.get_by_role("button", name="Delete", exact=True).click(); pg.wait_for_timeout(500)
    check("deleting a profile removes its sessions only", chips().count() == 3 and [q["name"] for q in saves()[-1]["isolated"]] == ["Claude", "Docs", "Wiki"])

    # 9. chip menu and reorder
    chips().nth(0).click(); chips().nth(1).click(); pg.wait_for_timeout(300)
    chips().nth(1).click(button="right"); pg.get_by_role("menuitem", name="Edit…").click(); pg.fill('input[aria-label="Name"]', "Handbook"); pg.get_by_role("button", name="Save", exact=True).click(); pg.wait_for_timeout(400)
    check("rename shows on the chip and the pane header", chips().nth(1).inner_text() == "Handbook" and pg.locator('.pn[aria-label="Handbook"]').count() == 1)
    chips().nth(1).focus(); pg.keyboard.press("Alt+ArrowLeft"); pg.wait_for_timeout(400)
    check("Alt+Left moves a chip left", chips().first.inner_text() == "Handbook", chips().all_inner_texts())
    chips().nth(2).click(button="right"); pg.get_by_role("menuitem", name="Remove…").click(); pg.get_by_role("button", name="Remove", exact=True).click(); pg.wait_for_timeout(500)
    check("removing a session removes its chip", chips().count() == 2)

    # 10. limit: 6 panes
    for i in range(5):
        add(f"site{i}.example.com")
    check("at most 6 sessions open", panes() == 6, panes())
    check("the refusal is explained", "At most 6 panes" in (pg.locator(".toast").inner_text() if pg.locator(".toast").count() else ""))
    row = pg.locator(".split").bounding_box()
    check("6 panes fit the row without overflow", abs(sum(widths()) + 5 * 12 - row["width"]) <= 2, widths())
    shot("threadix-panes-6.png")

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
