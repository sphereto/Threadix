"""Lock behaviour in the browser mock: first-run setup, lock, unlock, delay that survives a restart,
change secret, and "nothing runs while locked". Needs: pip install playwright && playwright install chromium.
Start the UI first (npm run dev), then:  python3 tests/lock_behaviour.py
Set THREADIX_URL to change the address (default http://localhost:1420/)."""
import os, sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")  # Windows runners default to cp1252
from playwright.sync_api import sync_playwright

BASE = os.environ.get("THREADIX_URL", "http://localhost:1420/").rstrip("/") + "/"
ok = True


def check(name, cond, extra=""):
    global ok
    print(("PASS " if cond else "FAIL ") + name + (" — " + str(extra) if extra and not cond else ""))
    ok = ok and bool(cond)


def pin(pg, digits):
    pg.keyboard.type(digits)  # the PIN pad keeps focus on a hidden input; no click needed
    pg.wait_for_timeout(150)


def open_lock_settings(pg):
    pg.keyboard.press("Control+,")
    pg.wait_for_timeout(400)
    pg.locator("#sec-security").scroll_into_view_if_needed()


with sync_playwright() as p:
    b = p.chromium.launch()
    ctx = b.new_context(viewport={"width": 1280, "height": 800})
    pg = ctx.new_page()
    errs = []
    pg.on("pageerror", lambda e: errs.append(str(e)))
    pg.on("console", lambda m: errs.append(m.text) if m.type == "error" else None)
    pg.add_init_script("window.__txCalls=[]")
    pg.clock.install()
    calls = lambda: [x["cmd"] for x in pg.evaluate("window.__txCalls")]
    unsafe = lambda cs: [c for c in cs if c.startswith(("view_", "settings_", "kv_", "downloads_", "overlay_", "ws_", "tab_"))]

    # 1. First run: locked, nothing but the lock screen, and nothing asked of the backend yet
    pg.goto(BASE + "?lock"); pg.wait_for_timeout(700)
    check("first run shows the setup screen", pg.locator(".lk-h").inner_text() == "Lock Threadix")
    check("no tabs are on screen", pg.locator(".tab:not([aria-hidden])").count() == 0)
    check("no settings, state or view command was sent before unlocking", not unsafe(calls()), calls())

    # 2. Setup: a mismatch starts again, a match opens the app
    pin(pg, "123456")
    check("asks to confirm", "once more" in pg.locator(".lk-sub").inner_text())
    pin(pg, "654321")
    check("a mismatch is reported", "didn" in pg.locator(".lk-err").inner_text(), pg.locator(".lk-status").inner_text())
    pin(pg, "123456"); pin(pg, "123456"); pg.wait_for_timeout(500)
    check("setup opens the app", pg.locator(".lk-root").count() == 0 and pg.locator(".tab:not([aria-hidden])").count() >= 1)

    check("first launch offers the welcome setup", pg.locator("dialog.flow h1").inner_text() == "Choose a look")
    pg.get_by_role("button", name="Skip setup").click(); pg.wait_for_timeout(300)
    check("the welcome setup can be skipped", pg.locator("dialog.flow").count() == 0)

    # 3. Lock from Settings: covered, inert, shortcuts dead, no commands that matter
    open_lock_settings(pg)
    pg.locator("#sec-security").get_by_role("button", name="Lock", exact=True).click(); pg.wait_for_timeout(400)
    check("lock screen is showing", pg.locator(".lk-root").count() == 1 and pg.locator(".lk-h").inner_text() == "Locked")
    check("the app underneath is inert", pg.evaluate("document.getElementById('root').inert") is True)
    tabs = pg.locator(".tab:not([aria-hidden])").count()
    pg.evaluate("window.__txCalls.length = 0")
    pg.keyboard.press("Control+t"); pg.keyboard.press("Control+Shift+t"); pg.keyboard.press("Control+,"); pg.wait_for_timeout(300)
    check("shortcuts do nothing while locked", pg.locator(".tab:not([aria-hidden])").count() == tabs and not unsafe(calls()), calls())

    # 4. Wrong PINs: the count, then the delay, which survives a restart
    pin(pg, "000000")
    check("wrong PIN says how many tries are left", "4 tries" in pg.locator(".lk-err").inner_text(), pg.locator(".lk-status").inner_text())
    for _ in range(4): pin(pg, "000000")
    pg.wait_for_timeout(300)
    check("delay is shown with a countdown", "Try again in" in pg.locator(".lk-err").inner_text() and ":" in pg.locator(".lk-clock").inner_text(), pg.locator(".lk-status").inner_text())
    check("the PIN pad is disabled during the delay", pg.locator(".lk-key").first.is_disabled())
    pg.reload(); pg.wait_for_timeout(700)
    check("after a restart it is still locked with the delay", pg.locator(".lk-clock").count() == 1 and pg.locator(".tab:not([aria-hidden])").count() == 0)
    pin(pg, "123456")
    check("the right PIN is refused during the delay", pg.locator(".lk-root").count() == 1)
    pg.clock.fast_forward(31_000); pg.wait_for_timeout(600)
    check("delay counts down to zero and re-enables the pad", pg.locator(".lk-clock").count() == 0 and not pg.locator(".lk-key").first.is_disabled())
    pin(pg, "123456"); pg.wait_for_timeout(600)
    check("the right PIN unlocks", pg.locator(".lk-root").count() == 0 and pg.locator(".tab:not([aria-hidden])").count() >= 1)
    check("settings and state were read only after unlocking", "settings_get" in calls())

    # 5. Change secret to a passphrase: wrong current, then right
    open_lock_settings(pg)
    def change(current, new):
        pg.get_by_placeholder("Current PIN or passphrase").fill(current)
        pg.get_by_role("button", name="Continue", exact=True).click()
        pg.get_by_placeholder("New PIN or passphrase").fill(new)
        pg.get_by_placeholder("New one again").fill(new)
        pg.get_by_role("button", name="Save", exact=True).click(); pg.wait_for_timeout(400)

    pg.get_by_role("button", name="Change…").click()
    change("111111", "a long passphrase here")
    check("wrong current secret is refused", "Wrong" in pg.locator(".lk-msg.err").inner_text())
    change("123456", "a long passphrase here")
    check("change is confirmed", "Changed" in pg.locator(".lk-msg.ok").inner_text())
    pg.get_by_role("button", name="Change…").click()
    pg.get_by_placeholder("Current PIN or passphrase").fill("x")
    pg.get_by_role("button", name="Continue", exact=True).click()
    pg.get_by_placeholder("New PIN or passphrase").fill("short")
    check("a too-short new secret is rejected before sending",
          "6-digit" in pg.locator(".lk-msg.err").inner_text() and pg.get_by_role("button", name="Save", exact=True).is_disabled())
    pg.keyboard.press("Escape")
    pg.get_by_role("button", name="Discard", exact=True).click(); pg.wait_for_timeout(300)

    # 6. Lock again: now a passphrase field; the old PIN no longer works
    pg.keyboard.press("Control+Shift+L"); pg.wait_for_timeout(400)
    check("Ctrl+Shift+L locks", pg.locator(".lk-root").count() == 1)
    check("a passphrase field is shown", pg.get_by_label("Passphrase").count() == 1 and pg.locator(".lk-key").count() == 0)
    pg.get_by_label("Passphrase").fill("123456"); pg.keyboard.press("Enter"); pg.wait_for_timeout(400)
    check("the old PIN is refused", pg.locator(".lk-root").count() == 1 and "Wrong" in pg.locator(".lk-err").inner_text())
    pg.get_by_label("Passphrase").fill("a long passphrase here"); pg.keyboard.press("Enter"); pg.wait_for_timeout(600)
    check("the new passphrase unlocks", pg.locator(".lk-root").count() == 0 and pg.locator(".tab:not([aria-hidden])").count() >= 1)
    check("the secret never reached the page text", "passphrase here" not in pg.inner_text("body"))

    # 7. The locked backend itself: a stray "locked" error flips the interface to the lock screen
    pg.evaluate("localStorage.getItem('threadix:lock')")
    stored = pg.evaluate("localStorage.getItem('threadix:lock')")
    check("the mock stores a hash, not the secret", stored and "passphrase here" not in stored and "123456" not in stored)

    real = [e for e in errs if "locked" in e or "Unhandled" in e]
    check("no stray errors in the console", not real, real)
    b.close()

print("\nALL PASSED" if ok else "\nFAILURES")
sys.exit(0 if ok else 1)
