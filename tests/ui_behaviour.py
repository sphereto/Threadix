"""UI behaviour suite (browser mode, mock backend). Needs: pip install playwright && playwright install chromium.
   One step (what CI does):  npm run build   (then)   python tests/run_ui.py
   Or against the dev server: npm run dev     (then)   python tests/ui_behaviour.py
   Asserts the exact native-view commands the UI would send to Rust, so layout/tab/broadcast logic is verified without a window."""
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
    created=calls("view_create")
    check("view_create issued with https url + visible", len(created)==1 and created[0]["args"]["args"]["url"]=="https://example.com/docs" and created[0]["args"]["args"]["w"]>800, created)
    # 3. plain text becomes a search (duckduckgo)
    pg.keyboard.press("Control+t"); pg.wait_for_timeout(300)
    pg.keyboard.type("best pasta recipe"); pg.keyboard.press("Enter"); pg.wait_for_timeout(500)
    urls=[c["args"]["args"]["url"] for c in calls("view_create")]
    check("text query → DuckDuckGo search url", any("duckduckgo.com/?q=best%20pasta%20recipe" in u for u in urls), urls)
    # 4. keyboard: ctrl+w closes, ctrl+shift+t reopens
    n0=pg.locator(".tab").count()
    pg.keyboard.press("Control+w"); pg.wait_for_timeout(250)
    n1=pg.locator(".tab").count()
    pg.keyboard.press("Control+Shift+t"); pg.wait_for_timeout(250)
    n2=pg.locator(".tab").count()
    check("ctrl+w closes tab, ctrl+shift+t reopens", n1==n0-1 and n2==n0, (n0,n1,n2))
    check("closing a tab destroyed its native view", len(calls("view_close"))>=1)
    # 5. tab reorder by dragging
    titles=lambda: pg.locator(".tab > span").all_inner_texts()
    before=titles()
    box=pg.locator(".tab").nth(0).bounding_box(); box2=pg.locator(".tab").nth(2).bounding_box()
    pg.mouse.move(box["x"]+60, box["y"]+16); pg.mouse.down(); pg.mouse.move(box["x"]+120, box["y"]+16, steps=4); pg.mouse.move(box2["x"]+90, box2["y"]+16, steps=8); pg.mouse.up(); pg.wait_for_timeout(250)
    after=titles()
    check("drag reorders tabs", before!=after and sorted(before)==sorted(after), (before, after))
    # 6. workstation: open, divider drag, broadcast
    pg.keyboard.press("Control+Shift+a"); pg.wait_for_timeout(500)
    check("workstation shows 3 panes", pg.locator(".pn").count()==3, pg.locator(".pn").count())
    w0=[pg.locator(".pn").nth(i).bounding_box()["width"] for i in range(3)]
    dv=pg.locator(".dv").nth(0).bounding_box()
    pg.mouse.move(dv["x"]+6, dv["y"]+200); pg.mouse.down(); pg.mouse.move(dv["x"]+86, dv["y"]+200, steps=6); pg.mouse.up(); pg.wait_for_timeout(200)
    w1=[pg.locator(".pn").nth(i).bounding_box()["width"] for i in range(3)]
    check("divider drag widens left pane, shrinks right neighbour", w1[0]>w0[0]+50 and w1[1]<w0[1]-50 and abs(sum(w1)-sum(w0))<3, (w0,w1))
    pg.locator(".dv").nth(0).dblclick(); pg.wait_for_timeout(200)
    w2=[pg.locator(".pn").nth(i).bounding_box()["width"] for i in range(3)]
    check("double-click divider resets widths", max(w2)-min(w2)<3, w2)
    pg.fill('textarea[aria-label="Prompt for all panes"]', "Compare Rust and Go for CLI tools")
    pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(300)
    ev=calls("view_eval")
    check("ctrl+enter broadcasts to all 3 panes", len(ev)==3 and all("Compare Rust and Go" in e["args"]["js"] for e in ev), len(ev))
    check("each pane got its own provider adapter", any("ProseMirror" in e["args"]["js"] for e in ev) and any("ql-editor" in e["args"]["js"] for e in ev))
    check("draft cleared after send", pg.input_value('textarea[aria-label="Prompt for all panes"]')=="")
    # exclude one pane then send
    pg.locator(".tog").nth(1).click()
    pg.fill('textarea[aria-label="Prompt for all panes"]', "second"); pg.keyboard.press("Control+Enter"); pg.wait_for_timeout(200)
    check("excluded pane is skipped (2 more evals)", len(calls("view_eval"))==5, len(calls("view_eval")))
    # 7. theme + density
    pg.keyboard.press("Control+,"); pg.wait_for_timeout(300)
    pg.get_by_role("radio", name="Light").first.click(); pg.get_by_role("radio", name="Compact").first.click(); pg.wait_for_timeout(300)
    check("light theme applied", pg.evaluate("document.documentElement.dataset.theme")=="light")
    check("compact density applied", pg.evaluate("document.documentElement.dataset.density")=="compact")
    pg.screenshot(path=os.path.join(SHOTS,"threadix-light.png"))
    check("settings persisted via backend call", any(c["args"]["patch"].get("theme")=="light" for c in calls("settings_patch")))
    pg.keyboard.press("Control+Shift+a"); pg.wait_for_timeout(400)
    pg.screenshot(path=os.path.join(SHOTS,"threadix-light-ws.png"))
    print("console errors:", errs[:5] or "none")
    b.close()
sys.exit(0 if ok and not errs else 1)
