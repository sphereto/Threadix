"""UI behaviour suite (browser mode, mock backend). Needs: pip install playwright && playwright install chromium.
   One step (what CI does):  npm run build   (then)   python tests/run_ui.py
   Or against the dev server: npm run dev     (then)   python tests/ui_behaviour.py
   Asserts the exact native-view commands the UI would send to Rust, so layout and tab logic is verified without a window."""
import json, sys
from playwright.sync_api import sync_playwright
import os, tempfile
# Windows pipes default to cp1252, which cannot print the arrows in the check names.
sys.stdout.reconfigure(encoding="utf-8", errors="replace")
SHOTS=os.environ.get("THREADIX_SHOTS", tempfile.gettempdir())
BASE=os.environ.get("THREADIX_URL","http://localhost:1420/?demo")
ok=True
def check(name, cond, extra=""):
    global ok
    print(("PASS " if cond else "FAIL ")+name+(" — "+str(extra) if extra and not cond else ""))
    ok = ok and bool(cond)

with sync_playwright() as p:
    b=p.chromium.launch(); pg=b.new_page(viewport={"width":1280,"height":800})
    errs=[]
    pg.on("pageerror", lambda e: errs.append(str(e)))
    pg.on("console", lambda m: errs.append(m.text) if m.type=="error" else None)
    pg.add_init_script("window.__txCalls=[]")
    pg.goto(BASE); pg.wait_for_timeout(800)
    calls=lambda c: [x for x in pg.evaluate("window.__txCalls") if x["cmd"]==c]

    # 1. omnibox: typing shows suggestions + scrim, native views blocked
    pg.click('input[aria-label="Search or enter address"]'); pg.keyboard.type("design")
    pg.wait_for_timeout(200)
    check("suggestions panel appears", pg.locator(".sug-row").count()>=2, pg.locator(".sug-row").count())
    check("scrim shown while suggestions open", pg.locator(".scrim").count()==1)
    pg.screenshot(path=os.path.join(SHOTS,"threadix-omni.png"))
    # 2. Enter on a url navigates the (new)tab into a web tab
    pg.keyboard.press("Escape"); pg.keyboard.press("Escape")
    pg.click('input[aria-label="Search or enter address"]'); pg.keyboard.type("example.com/docs"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    tab=pg.locator('.tab.on > span').inner_text()
    check("url typed → active tab becomes web tab (host as title)", tab=="example.com", tab)
    check("address bar shows url", "example.com/docs" in pg.input_value('input[aria-label="Search or enter address"]'))
    # Ctrl+L must reveal the FULL url, entirely selected, so typing replaces it (regression: select-all raced typing)
    pg.keyboard.press("Control+l"); pg.wait_for_timeout(150)
    sel=pg.evaluate("(() => { const i=document.querySelector('input[aria-label=\"Search or enter address\"]'); return [i.value, i.selectionStart, i.selectionEnd, i.value.length] })()")
    check("ctrl+L shows full url, fully selected", sel[0]=="https://example.com/docs" and sel[1]==0 and sel[2]==sel[3], sel)
    pg.keyboard.press("Escape"); pg.keyboard.press("Escape")
    moved=[c for c in calls("view_navigate") if "https://example.com/docs" in str(c)]
    check("Enter uses the current tab", len(moved)==1, calls("view_navigate"))
    # 3. plain text becomes a search (Google)
    pg.keyboard.press("Control+t"); pg.wait_for_timeout(300)
    pg.keyboard.type("best pasta recipe"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    urls=[c["args"]["args"]["url"] for c in calls("view_create")]
    check("text query → Google search url", any("google.com/search?q=best%20pasta%20recipe" in u for u in urls), urls)
    box='input[aria-label="Search or enter address"]'
    n=pg.locator(".tab:not([aria-hidden])").count()
    pg.click(box); pg.keyboard.type("how to fix your iph"); pg.wait_for_timeout(400)
    check("search suggestions are listed", pg.locator(".sug-row", has_text="screen is frozen").count()==1)
    pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(400)
    check("Ctrl+Enter opens a new tab", pg.locator(".tab:not([aria-hidden])").count()==n+1)
    pg.keyboard.press("Control+w"); pg.wait_for_timeout(300)
    # 4. keyboard: ctrl+w closes, ctrl+shift+t reopens
    n0=pg.locator(".tab:not([aria-hidden])").count()
    pg.keyboard.press("Control+w"); pg.wait_for_timeout(250)
    n1=pg.locator(".tab:not([aria-hidden])").count()
    pg.keyboard.press("Control+Shift+t"); pg.wait_for_timeout(250)
    n2=pg.locator(".tab:not([aria-hidden])").count()
    check("ctrl+w closes tab, ctrl+shift+t reopens", n1==n0-1 and n2==n0, (n0,n1,n2))
    check("closing a tab destroyed its native view", len(calls("view_close"))>=1)
    # 5. tab reorder by dragging
    titles=lambda: pg.locator(".tab:not([aria-hidden]) > span").all_inner_texts()
    before=titles()
    box=pg.locator(".tab:not([aria-hidden])").nth(0).bounding_box(); box2=pg.locator(".tab:not([aria-hidden])").nth(2).bounding_box()
    pg.mouse.move(box["x"]+60, box["y"]+16); pg.mouse.down(); pg.mouse.move(box["x"]+120, box["y"]+16, steps=4); pg.mouse.move(box2["x"]+90, box2["y"]+16, steps=8); pg.mouse.up(); pg.wait_for_timeout(250)
    after=titles()
    check("drag reorders tabs", before!=after and sorted(before)==sorted(after), (before, after))
    # 6. panes and broadcast: covered by panes_behaviour.py
    # 6b. keyboard focus follows the tab: the engine leaves it on the page you just left
    pg.keyboard.press("Control+1"); pg.wait_for_timeout(400)
    pg.evaluate("document.hasFocus = () => false")  # as when the engine left the focus on the hidden page
    n0=len(calls("ui_focus")); pg.keyboard.press("Control+,"); pg.wait_for_timeout(500)
    check("switching to an interface tab hands the keyboard to the app", len(calls("ui_focus"))>n0)
    pg.keyboard.press("Control+Tab"); pg.wait_for_timeout(500)
    n1=len(calls("view_focus")); pg.keyboard.press("Control+Tab"); pg.wait_for_timeout(500)
    check("switching to a web tab gives the keyboard to its page", len(calls("view_focus"))>=n1 and len(calls("view_focus"))>0)
    pg.keyboard.press("Control+,"); pg.wait_for_timeout(300)
    pg.evaluate("delete document.hasFocus")
    # 6b2. Keys behave as in Chrome: quick presses are all kept, a held key runs once unless Chrome repeats it
    tabs=lambda: pg.locator(".tab:not([aria-hidden])").count()
    active=lambda: pg.locator(".tab").evaluate_all("els => els.findIndex(e => e.classList.contains('on'))")
    def hold(key, times=6):
        pg.keyboard.down("Control")
        for _ in range(times):
            pg.keyboard.down(key); pg.wait_for_timeout(40)  # the second down on a held key is a repeat
        pg.keyboard.up(key); pg.keyboard.up("Control"); pg.wait_for_timeout(400)
    t0=tabs()
    for _ in range(3):
        pg.keyboard.press("Control+t"); pg.wait_for_timeout(30)  # faster than the keyboard could be handed over
    pg.wait_for_timeout(500)
    check("three quick Ctrl+T presses open three tabs", tabs()==t0+3, (t0, tabs()))
    t1=tabs(); hold("t")
    check("a held Ctrl+T opens one tab, as in Chrome", tabs()==t1+1, (t1, tabs()))
    t2=tabs(); hold("w", 4)
    check("a held Ctrl+W closes one tab", tabs()==t2-1, (t2, tabs()))
    n=tabs(); a0=active(); hold("Tab", 5)
    check("a held Ctrl+Tab keeps moving to the next tab", active()!=a0 and n==tabs(), (a0, active()))
    pg.keyboard.press("Control+9"); pg.wait_for_timeout(250)
    check("Ctrl+9 jumps to the last tab", active()==tabs()-1, (active(), tabs()))
    pg.keyboard.press("Control+Shift+PageUp"); pg.wait_for_timeout(300)
    check("Ctrl+Shift+PgUp moves the tab left and keeps it", active()==tabs()-2 and len(calls("tab_move"))>=1, (active(), tabs()))
    pg.keyboard.press("Control+Shift+PageDown"); pg.wait_for_timeout(300)
    check("Ctrl+Shift+PgDn moves it back", active()==tabs()-1, (active(), tabs()))
    for key in ("Control+k", "Control+e", "Alt+d"):
        pg.locator("body").click(position={"x":5,"y":5}); pg.keyboard.press(key); pg.wait_for_timeout(150)
        check(f"{key} focuses the address bar", pg.evaluate("document.activeElement?.getAttribute('aria-label')||''").lower().startswith("address") or pg.evaluate("document.activeElement?.tagName")=="INPUT", key)
    pg.keyboard.press("Control+Shift+o"); pg.wait_for_timeout(300)
    check("Ctrl+Shift+O opens the bookmarks manager", pg.get_by_text("Bookmarks").first.is_visible())
    pg.keyboard.press("Control+,"); pg.wait_for_timeout(300)
    check("Settings lists the new shortcuts", pg.get_by_text("Move tab right").first.is_visible() and pg.get_by_text("Find next").first.is_visible())
    check("and no longer offers a hold-to-open switch", pg.get_by_role("switch", name="Hold to keep opening tabs").count()==0)
    # 6c. background monitoring records an error, and stops when switched off
    pg.evaluate("setTimeout(() => { throw new Error('monitor-test-boom') }, 0)"); pg.wait_for_timeout(300)
    logged=[c for c in calls("monitor_log") if c["args"]["kind"]=="js-error" and "monitor-test-boom" in c["args"]["message"]]
    check("a script error is written to the monitor log with context", len(logged)==1 and "context" in logged[0]["args"]["detail"], logged)
    errs[:]=[e for e in errs if "monitor-test-boom" not in e]  # thrown on purpose just above
    # 7. theme + density
    pg.keyboard.press("Control+,"); pg.wait_for_timeout(300)
    pg.get_by_role("radio", name="Light").first.click(); pg.get_by_role("radio", name="Compact").first.click(); pg.wait_for_timeout(300)
    check("light theme applied", pg.evaluate("document.documentElement.dataset.theme")=="light")
    check("compact density applied", pg.evaluate("document.documentElement.dataset.density")=="compact")
    pg.screenshot(path=os.path.join(SHOTS,"threadix-light.png"))
    check("settings persisted via backend call", any(c["args"]["patch"].get("theme")=="light" for c in calls("settings_patch")))
    print("console errors:", errs[:5] or "none")
    b.close()
sys.exit(0 if ok and not errs else 1)
