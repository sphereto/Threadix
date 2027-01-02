"""WINDOWS-ONLY end-to-end test of a built threadix.exe, driven over the engine's debugging port
against a small web server on this computer. It stands in for trying the app by hand.

    python tests/e2e_windows.py [target/ci/threadix.exe]

Every check is reported on its own, so one failure does not hide the next. In GitHub Actions each
failure is also an annotation on the run's page (readable without signing in), with a summary table
and screenshots.

Needs: pip install -r tests/requirements.txt. On a CI runner (an elevated account, which makes
WebView2 ignore the environment variable) the debugging switch is set by registry policy instead.
"""
import base64
import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

TITLE = "Threadix"
UI_HOST = "tauri.localhost"
EXE_NAME = "threadix-e2e.exe"
PIN = "135790"  # throwaway, for the temp folder only
POLICY = r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
BOX = 'input[aria-label="Search or enter address"]'
# the toolbar is drawn under a lock screen too, but is inert there
UI = f"#root:not([inert]) {BOX}"
LOCK = ".lk-root .lk-hidden"
TABS = ".tab:not([aria-hidden])"
SITE = "stay-signed-in.example"  # only a cookie domain; nothing is loaded from it
FILE_SIZE = 12 * 1024 * 1024
ON_CI = os.environ.get("GITHUB_ACTIONS") == "true"
SHOTS = os.environ.get("THREADIX_SHOTS")


# ---- the test website ------------------------------------------------------------------------

PAGE = """<!doctype html><meta charset="utf-8"><title>{title}</title>
<body style="font:20px sans-serif">
<p>{title}</p>
<p><a id="blank" href="/target" target="_blank">opens in a new tab</a></p>
<p><a id="plain" href="/other">plain link</a></p>
<p><a id="file" href="/slow.bin">download</a></p>
"""

# Opens a link the way Google's sites do: a blank window first, then a redirect written into it...
MAIL = b"""<script>
function openBlank(send) {
  const w = window.open('', '_blank');
  if (!w) return void fetch('/event/no-window');
  w.opener = null;
  send(w, location.origin + '/target');
}
const written = () => openBlank((w, url) => {
  w.document.write('<meta name="referrer" content="no-referrer"><meta http-equiv="refresh" content="0; url=' + url + '">');
  w.document.close();
});
// ...or by setting its address
const located = () => openBlank((w, url) => { w.location = url; });
</script>"""
# tells the server about each key and each scroll, so no debugger is needed while real keys are pressed
WATCHED = b"""<div style="height:5000px"></div><script>
addEventListener('keydown', e => fetch('/event/key-' + e.key));
addEventListener('scroll', () => fetch('/event/scroll' + location.pathname + '/' + Math.round(scrollY)));
</script>"""
# a sign-in window: it reports back to the page that opened it, and closes itself
SIGN_IN = b"""<script>
addEventListener('message', e => fetch('/event/heard-' + e.data));
const signIn = name => { window.child = window.open('/' + name, name, 'width=420,height=320'); if (!child) fetch('/event/no-window'); };
</script>"""
CHILD = b"""<script>
if (opener) opener.postMessage(location.pathname.slice(1), '*');
if (location.pathname === '/child') setTimeout(close, 1500);
</script>"""
events = []  # (path after /event/, when)


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.startswith("/event/"):
            events.append((self.path[len("/event/"):], time.time()))
            self.send_response(204)
            self.end_headers()
            return
        if self.path.startswith("/slow"):
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="threadix-e2e.bin"')
            self.send_header("Content-Length", str(FILE_SIZE))
            self.end_headers()
            try:
                for _ in range(FILE_SIZE // 65536):  # about 100 KB a second
                    self.wfile.write(b"\0" * 65536)
                    time.sleep(0.6)
            except OSError:
                pass
            return
        if self.path == "/ext-blocked.js":
            body = b"window.extBlockedLoaded = true"
            self.send_response(200)
            self.send_header("Content-Type", "text/javascript")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        body = PAGE.format(title=self.path.strip("/") or "home").encode()
        if self.path == "/ext":
            body += b'<script src="/ext-blocked.js"></script>'
        if self.path == "/mail":
            body += MAIL
        if self.path.startswith("/watched"):
            body += WATCHED
        if self.path == "/draft":
            body += b"<script>window.onbeforeunload = () => 'unsaved'</script>"
        if self.path == "/signin":
            body += SIGN_IN
        if self.path == "/framed":  # like Google with a YouTube frame in it, or a page with a captcha
            body += b"<iframe src='/inside'></iframe>"
        if self.path.startswith("/child"):
            body += CHILD
        if self.path == "/find":
            body += b"<p>zebra one</p><p>zebra two</p><p>zebra three</p>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        if self.path.startswith("/strict"):  # like a mail site that forbids almost everything
            self.send_header("Content-Security-Policy", "default-src 'none'")
        self.end_headers()
        self.wfile.write(body)


# ---- reporting -------------------------------------------------------------------------------

results = []  # (name, ok, detail)


class Failed(Exception):
    pass


def escape(text):
    return str(text).replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")


def report(name, ok, detail=""):
    results.append((name, ok, detail))
    print(f"{'PASS' if ok else 'FAIL'} {name}{'' if ok else ': ' + str(detail)}", flush=True)
    if not ok and ON_CI:
        print(f"::error title=E2E {escape(name)}::{escape(detail)[:900]}", flush=True)


def note(message, level="notice"):
    print(f"::{level} title=E2E::{escape(message)}" if ON_CI else message, flush=True)


def summary():
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if not path:
        return
    with open(path, "a", encoding="utf-8") as f:
        f.write("### Windows end-to-end\n\n| Check | Result |\n|---|---|\n")
        for name, ok, detail in results:
            cell = "passed" if ok else "**failed**: " + str(detail).replace("|", "/").replace("\n", " ")[:300]
            f.write(f"| {name} | {cell} |\n")


# ---- the app ---------------------------------------------------------------------------------

class App:
    def __init__(self, playwright, exe, folder):
        self.p, self.folder = playwright, folder
        self.exe = os.path.join(folder, EXE_NAME)
        shutil.copy(exe, self.exe)
        with open(os.path.join(folder, "portable.txt"), "w") as f:
            f.write("end-to-end test\n")
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            self.port = s.getsockname()[1]
        self.env = dict(os.environ)
        if ON_CI:
            self.env.pop("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", None)
            set_policy(self.port)
        else:
            self.env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={self.port}"
        self.proc = None
        self.browser = None
        self.profiles = False  # see attach

    def start(self):
        self.proc = subprocess.Popen([self.exe], cwd=self.folder, env=self.env)

    def stop(self):
        self.detach()
        if self.proc and self.proc.poll() is None:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.proc.pid)], check=False, capture_output=True)

    def alive(self):
        if self.proc.poll() is not None:
            code = self.proc.returncode
            raise Failed(f"Threadix exited by itself, code {code} (0x{code & 0xFFFFFFFF:08X})")

    def detach(self):
        if self.browser:
            try:
                self.browser.close()  # detaches; the app keeps running
            except Exception:
                pass
            self.browser = None

    def attach(self):
        def connect():
            return self.p.chromium.connect_over_cdp(f"http://127.0.0.1:{self.port}", timeout=5000, no_defaults=self.profiles)

        try:
            return connect()
        except Exception as e:
            # Once an AI pane has made a second engine profile, WebView2 refuses the download setting
            # Playwright makes on attaching. From then on, attach without it.
            if self.profiles or "context management" not in str(e):
                raise
            self.profiles = True
            return connect()

    def pages(self):
        """A fresh look at every page: views come and go."""
        self.detach()
        self.browser = self.attach()
        if not self.profiles:  # attaching took downloads over from the app; hand them back
            try:
                self.browser.new_browser_cdp_session().send("Browser.setDownloadBehavior", {"behavior": "default"})
            except Exception as e:
                print(f"(download behaviour not reset: {str(e).splitlines()[0]})")
        return [pg for c in self.browser.contexts for pg in c.pages]

    def wait(self, what, probe, timeout=30):
        """Calls `probe()` until it returns something true. Says what was seen last if it never does."""
        end, last = time.monotonic() + timeout, "nothing yet"
        while time.monotonic() < end:
            self.alive()
            try:
                got = probe()
                if got:
                    return got
                last = f"got {got!r}"
            except Exception as e:  # not there yet, or a page closing under us
                last = str(e).splitlines()[0][:300]
            time.sleep(0.4)
        raise Failed(f"timed out after {timeout} s waiting for {what} ({last})")

    def page(self, what, match, timeout=30):
        def probe():
            pages = self.pages()
            for pg in pages:
                if match(pg):
                    return pg
            raise Failed(f"pages: {[pg.url for pg in pages]}")

        return self.wait(what, probe, timeout)

    def targets(self):
        """Everything the engine is showing, with the kinds Playwright leaves out of its list of pages."""
        self.pages()
        return self.browser.new_browser_cdp_session().send("Target.getTargets", {"filter": [{}]})["targetInfos"]

    def evaluate_in(self, target, expression):
        """Runs `expression` in any target, a page to Playwright or not."""
        cdp, answers = self.browser.new_browser_cdp_session(), []
        cdp.on("Target.receivedMessageFromTarget", lambda e: answers.append(json.loads(e["message"])))
        session = cdp.send("Target.attachToTarget", {"targetId": target["targetId"], "flatten": False})["sessionId"]
        call = {"id": 1, "method": "Runtime.evaluate", "params": {"expression": expression, "awaitPromise": True, "returnByValue": True}}
        cdp.send("Target.sendMessageToTarget", {"sessionId": session, "message": json.dumps(call)})
        end = time.monotonic() + 5
        while time.monotonic() < end:
            cdp.send("Target.getTargets")  # lets the answer in
            for a in answers:
                if a.get("id") == 1:
                    if "error" in a or "exceptionDetails" in a["result"]:
                        raise Failed(f"{expression[:60]}: {str(a)[:300]}")
                    return a["result"]["result"].get("value")
            time.sleep(0.05)
        raise Failed(f"no answer to {expression[:60]}")

    def ui(self, marker=UI, timeout=30):
        return self.page("the interface", lambda pg: UI_HOST in pg.url and pg.locator(marker).count() > 0, timeout)

    def web(self, url, timeout=30):
        return self.page(url, lambda pg: pg.url == url, timeout)

    def invoke(self, command, args=None):
        return self.ui().evaluate("([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a)", [command, args or {}])

    def tab_count(self):
        return self.ui().locator(TABS).count()

    def go(self, url):
        ui = self.ui()
        ui.click(BOX)
        ui.fill(BOX, url)
        ui.press(BOX, "Enter")
        return self.web(url)


def set_policy(port):
    import winreg

    with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, POLICY, 0, winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
        winreg.SetValueEx(key, EXE_NAME, 0, winreg.REG_SZ, f"--remote-debugging-port={port}")


def clear_policy():
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, POLICY, 0, winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
            winreg.DeleteValue(key, EXE_NAME)
    except OSError:
        pass


def windows_of(pid):
    """Threadix's windows that are on screen: the browser itself, and a popout when one is up."""
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.windll.user32
    found = []
    proto = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            text = ctypes.create_unicode_buffer(256)
            user32.GetWindowTextW(hwnd, text, 256)
            if text.value == TITLE:
                found.append(hwnd)
        return True

    user32.EnumWindows(proto(visit), 0)
    return found


def window_of(pid):
    found = windows_of(pid)
    # the browser is the largest; a popout has the same title
    import ctypes
    from ctypes import wintypes

    def width(hwnd):
        r = wintypes.RECT()
        ctypes.windll.user32.GetWindowRect(hwnd, ctypes.byref(r))
        return r.right - r.left

    return max(found, key=width) if found else None


KEYS = {"ctrl": 0x11, "shift": 0x10, "alt": 0x12}


def press_real(app, combo):
    """Presses a key as the keyboard would, through Windows. False if Threadix cannot be brought to the front."""
    import ctypes

    user32 = ctypes.windll.user32
    hwnd = window_of(app.proc.pid)
    for _ in range(10):
        if user32.GetForegroundWindow() == hwnd:
            break
        user32.keybd_event(0x12, 0, 0, 0)  # a tap of Alt lets this process change the front window
        user32.SetForegroundWindow(hwnd)
        user32.keybd_event(0x12, 0, 2, 0)
        time.sleep(0.3)
    else:
        return False
    codes = [KEYS.get(k) or ord(k.upper()) for k in combo.split("+")]
    for code in codes:
        user32.keybd_event(code, 0, 0, 0)
    for code in reversed(codes):
        user32.keybd_event(code, 0, 2, 0)
    return True


def visible_window(pid):
    return window_of(pid) is not None


EXT_KEY = base64.b64encode(b"\x07" * 294).decode()
EXT_ID = "".join(chr(97 + int(c, 16)) for c in hashlib.sha256(b"\x07" * 294).hexdigest()[:32])
STORE_ID = "ddkjiahejlhfcafbddmgiahcphecmpfh"  # uBlock Origin Lite


def add_extension(folder):
    """A tiny extension that marks pages and blocks one script, as an ad blocker would."""
    os.makedirs(folder, exist_ok=True)
    files = {
        "manifest.json": json.dumps({
            "manifest_version": 3, "name": "Threadix test", "version": "1.0",
            "key": EXT_KEY, "action": {"default_popup": "popup.html"},
            "permissions": ["declarativeNetRequest", "storage", "tabs"],
            "options_page": "options.html", "background": {"service_worker": "sw.js"},
            "declarative_net_request": {"rule_resources": [{"id": "r", "enabled": True, "path": "rules.json"}]},
            "content_scripts": [{"matches": ["http://127.0.0.1/*"], "js": ["mark.js"]}],
        }),
        "rules.json": json.dumps([{"id": 1, "priority": 1, "action": {"type": "block"},
                                   "condition": {"urlFilter": "/ext-blocked.js", "resourceTypes": ["script"]}}]),
        "popup.html": "<!doctype html><p id=hi>popup</p><a id=out href='https://example.com/'>out</a>",
        "options.html": "<!doctype html><p id=options>options</p>",
        "mark.js": "document.documentElement.dataset.ext = 'on';"
                   "chrome.runtime.onMessage.addListener((m, s, answer) => { if (m === 'where') answer(location.href) })",
        "sw.js": "chrome.runtime.onMessage.addListener((m, s, answer) => { if (m !== 'current') return;"
                 "chrome.tabs.query({active: true, currentWindow: true}).then((t) => answer(t.map((x) => x.url).join(' '))); return true })",
    }
    for name, text in files.items():
        with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
            f.write(text)


def engine_command_lines():
    done = subprocess.run(["powershell", "-NoProfile", "-Command",
                           "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ForEach-Object CommandLine"],
                          check=False, capture_output=True, text=True, timeout=60)
    return done.stdout


def cookies(app, url_page):
    cdp = url_page.context.new_cdp_session(url_page)
    return cdp, cdp.send("Network.getCookies", {"urls": [f"https://{SITE}/"]})["cookies"]


# ---- checks ----------------------------------------------------------------------------------

def check(app, name, fn):
    try:
        fn()
        report(name, True)
        return True
    except Exception as e:
        report(name, False, str(e).splitlines()[0] if str(e) else repr(e))
        screenshot(app, name)
        return False


def screenshot(app, name):
    if not SHOTS:
        return
    try:
        os.makedirs(SHOTS, exist_ok=True)
        stem = "".join(c if c.isalnum() else "-" for c in name)[:60]
        for i, pg in enumerate(app.pages()):
            pg.screenshot(path=os.path.join(SHOTS, f"{stem}-{i}.png"), timeout=5000)
    except Exception as e:
        print(f"(no screenshot: {str(e).splitlines()[0]})")


def expect_new_tab(app, act, url):
    before = app.tab_count()
    act()
    app.wait("one more tab", lambda: app.tab_count() == before + 1, 20)
    app.web(url)
    app.invoke("ws_get")  # the app still answers
    app.ui().keyboard.press("Control+w")
    app.wait("the tab to close", lambda: app.tab_count() == before, 15)


def run(app, base):
    def boots():
        app.start()
        app.wait("a window", lambda: visible_window(app.proc.pid), 60)
        app.wait("the portable data folder", lambda: os.path.isdir(os.path.join(app.folder, "ThreadixData")))

    if not check(app, "starts and shows a window", boots):
        return
    if not check(app, "a fresh copy opens without a password", lambda: app.ui(timeout=60)):
        return

    check(app, "Enter in the address bar loads the page in the same tab", lambda: same_tab(app, base))

    def tab_name():
        app.go(base + "/framed")
        time.sleep(2)
        name = app.ui().locator(".tab.on").inner_text().strip()
        if name != "framed":
            raise Failed(f"the tab is called {name!r}, not 'framed'")

    check(app, "something embedded in a page does not rename its tab", tab_name)

    def new_tab_link(path):
        def fn():
            app.go(base + path)
            expect_new_tab(app, lambda: app.web(base + path).click("#blank"), base + "/target")
        return fn

    check(app, "a new-tab link opens a tab", new_tab_link("/links"))
    check(app, "a new-tab link opens on a strict site (mail-like)", new_tab_link("/strict"))

    def ctrl_click():
        app.go(base + "/ctrl")
        before = app.tab_count()
        # it opens behind this one, and a tab that was never shown has no page yet
        app.web(base + "/ctrl").click("#plain", modifiers=["Control"])
        app.wait("one more tab", lambda: app.tab_count() == before + 1, 20)

    check(app, "Ctrl+click opens a tab behind the current one", ctrl_click)
    def window_open():
        # with the debugger gone, so only the app and the engine take part
        before = app.tab_count()
        app.go(base + "/opener").evaluate("url => setTimeout(() => window.open(url), 800)", base + "/opened")
        app.detach()
        time.sleep(2.5)
        app.wait("one more tab", lambda: app.tab_count() == before + 1, 15)

    check(app, "a page's window.open opens a tab", window_open)
    check(app, "download shows its size, pauses, resumes and cancels", lambda: download(app, base))

    def handoff():
        before = app.tab_count()
        second = subprocess.Popen([app.exe, base + "/handoff"], cwd=app.folder, env=app.env)
        second.wait(timeout=30)
        app.web(base + "/handoff")
        app.wait("one more tab", lambda: app.tab_count() == before + 1, 15)

    check(app, "a second launch opens its address in the running window", handoff)

    def tabs_speed():
        ui = app.ui()
        times = []
        for _ in range(5):
            before, start = ui.locator(TABS).count(), time.monotonic()
            ui.keyboard.press("Control+t")
            until_tabs(ui, before + 1)
            times.append(time.monotonic() - start)
            ui.keyboard.press("Control+w")
            until_tabs(ui, before)
        worst = max(times) * 1000
        note(f"new tab on screen: {sum(times) / len(times) * 1000:.0f} ms on average, {worst:.0f} ms at worst")
        if worst > 1500:
            raise Failed(f"a new tab took {worst:.0f} ms")

    check(app, "new and close tab are quick", tabs_speed)

    def protection():
        lines = engine_command_lines()
        if not lines.strip():
            raise Failed("no engine process found")
        if "msSmartScreenProtection" in lines:
            raise Failed("the engine was started with SmartScreen switched off")

    check(app, "phishing protection is on", protection)

    def snapshot():
        app.go(base + "/shot")
        label = "tab-" + app.invoke("ws_get")["activeTab"]
        data = app.invoke("view_snapshot", {"label": label})
        if not (data or "").startswith("data:image/jpeg;base64,") or len(data) < 500:
            raise Failed(f"no picture of the page: {str(data)[:60]!r}")

    check(app, "a picture of the page can be taken for the address bar", snapshot)

    def hover_card():
        app.go(base + "/hover")
        ui = app.ui()
        # The address bar leaves its picture lying behind the page, so look for a new one being put up.
        ui.evaluate("""() => { window.__shots = 0; new MutationObserver((l) => { for (const m of l) for (const n of m.addedNodes)
            if (n.matches?.('.page-shot') || n.querySelector?.('.page-shot')) window.__shots++ }).observe(document.body, { childList: true, subtree: true }) }""")
        ui.hover(".tab.on")
        card = lambda: app.page("the tab card", lambda pg: UI_HOST in pg.url and pg.locator(".tab-card").count() > 0, 10)
        shown = lambda n: app.wait(f"{n} window(s) on screen", lambda: len(windows_of(app.proc.pid)) == n, 10)
        card().wait_for_selector(".tab-card img", timeout=5000)
        shown(2)
        if app.ui().evaluate("window.__shots"):
            raise Failed("the page was swapped for a picture, which is what made it flicker")
        app.ui().hover(BOX)
        shown(1)
        # after switching away, the page left behind keeps its picture
        ui = app.ui()
        ui.keyboard.press("Control+t")
        time.sleep(1)
        ui.locator(TABS).nth(active_index(ui) - 1).hover()
        card().wait_for_selector(".tab-card img", timeout=5000)
        ui = app.ui()
        ui.hover(BOX)
        ui.keyboard.press("Control+w")
        ui.hover(BOX)
        shown(1)

    check(app, "resting on a tab shows its card without touching the page", hover_card)

    def history_import():
        import sqlite3

        path = os.path.join(app.folder, "History")
        db = sqlite3.connect(path)
        db.execute("CREATE TABLE urls(id INTEGER PRIMARY KEY, url LONGVARCHAR, title LONGVARCHAR, visit_count INTEGER, "
                   "typed_count INTEGER, last_visit_time INTEGER, hidden INTEGER)")
        now = int((time.time() + 11644473600) * 1_000_000)
        db.execute("INSERT INTO urls VALUES (1, 'https://imported-from-chrome.example/', 'Imported', 40, 9, ?, 0)", (now,))
        db.commit()
        db.close()
        ui = app.ui()
        ui.keyboard.press("Control+,")
        ui.set_input_files('input[aria-label="Import history"]', path)
        ui.get_by_text("Read 1 addresses").wait_for(timeout=10000)
        ui.click(BOX)
        state = ui.evaluate("""box => { const e = document.querySelector(box); return [document.hasFocus(),
            document.activeElement === e, e.selectionStart, e.selectionEnd, e.value.length] }""", BOX)
        if state[2] != 0 or state[3] != state[4]:
            raise Failed(f"a click did not select the address [page focus, box focus, from, to, length] = {state}")
        ui.keyboard.type("impor", delay=30)
        value = ui.input_value(BOX)
        ui.keyboard.press("Escape")
        ui.keyboard.press("Escape")
        if value != "imported-from-chrome.example":
            raise Failed(f"the address bar did not complete it: {value!r}")

    check(app, "history imported from Chrome completes in the address bar", history_import)

    def bookmark_export():
        ui = app.ui()
        ui.keyboard.press("Control+Shift+o")
        button = ui.get_by_role("button", name="Export", exact=True)
        button.scroll_into_view_if_needed()
        # pressed by the page once the debugger has gone, as it would otherwise take the file
        ui.evaluate("setTimeout(() => [...document.querySelectorAll('button')].find(b => b.textContent === 'Export').click(), 800)")
        app.detach()
        time.sleep(2.5)
        app.wait("the exported file", lambda: any(
            d["name"].startswith("threadix-bookmarks") and d["state"] == "done" for d in app.invoke("downloads_list")), 20)

    check(app, "bookmarks export to a file", bookmark_export)

    def find_in_page():
        app.go(base + "/find")
        ui = app.ui()
        ui.keyboard.press("Control+f")
        box = 'input[aria-label="Find in page"]'
        ui.click(box)
        ui.keyboard.type("zebra", delay=40)
        status = ui.locator('.findbar [role="status"]')

        def reads(text):
            app.wait(f"the find bar to say {text!r}", lambda: status.count() and status.inner_text() == text, 10)

        reads("1 of 3")  # found while typing, before Enter
        ui.press(box, "Enter")
        reads("2 of 3")
        ui.press(box, "Escape")

    check(app, "find in page searches while typing and counts the matches", find_in_page)

    def unsaved_work():
        app.go(base + "/draft").click("p")  # a page may only warn once it has been touched
        ui = app.ui()
        before = ui.locator(TABS).count()
        ask = ui.locator(".leave")
        ui.keyboard.press("Control+w")
        ask.wait_for(timeout=5000)
        ui.get_by_role("button", name="Stay", exact=True).click()
        ask.wait_for(state="detached", timeout=5000)
        time.sleep(0.5)
        if ui.locator(TABS).count() != before:
            raise Failed("the tab closed although the answer was Stay")
        ui.keyboard.press("Control+w")
        ask.wait_for(timeout=5000)
        ui.get_by_role("button", name="Leave", exact=True).click()
        until_tabs(ui, before - 1)

    check(app, "closing a tab with unsaved work asks first", unsaved_work)

    def blank_first(how):
        def fn():
            events.clear()
            before = app.tab_count()
            # with the debugger gone, so only the app and the engine take part
            app.go(base + "/mail").evaluate(f"setTimeout({how}, 800)")
            app.detach()
            time.sleep(3)
            if any(name == "no-window" for name, _ in events):
                raise Failed("window.open gave the page nothing")
            app.wait("one more tab", lambda: app.tab_count() == before + 1, 15)
            app.web(base + "/target")
            left = [pg.url for pg in app.pages() if pg.url == "about:blank"]
            if left:
                raise Failed(f"{len(left)} blank windows left behind")
            app.ui().keyboard.press("Control+w")
            app.wait("the tab to close", lambda: app.tab_count() == before, 15)
        return fn

    check(app, "a blank window that redirects becomes a tab (Gmail links)", blank_first("written"))
    check(app, "a blank window sent to an address becomes a tab", blank_first("located"))

    def sign_in():
        before = app.tab_count()
        open_child(app, base, "child")
        app.wait("it to close itself", lambda: not child_pages(app), 15)
        if app.tab_count() != before:
            raise Failed("the sign-in window became a tab")

    check(app, "a sign-in window opens, answers the page that opened it, and closes itself", sign_in)

    def closes_itself():
        # A page of its own: an earlier check left "/opener" open in a hidden tab, and only the page you are
        # looking at may open anything. With the debugger gone, as in the other checks of this kind.
        app.go(base + "/opens-closes").evaluate("url => setTimeout(() => window.open(url), 800)", base + "/closes")
        app.detach()
        time.sleep(2.5)
        before = app.tab_count()
        # looked up last: every look at the app, counting tabs too, makes earlier pages unusable
        app.web(base + "/closes").evaluate("setTimeout(() => window.close(), 800)")
        app.detach()
        app.wait("its tab to close", lambda: app.tab_count() == before - 1, 15)

    check(app, "a page that closes itself closes its tab", closes_itself)
    real_key_checks(app, (("typing reaches the page after it has loaded", lambda: typing(app, base)),
                          ("a new tab opens while the page is busy", lambda: while_busy(app, base))))

    try:  # depends on Google, so only reported
        found = app.invoke("search_suggest", {"query": "how to fix your iph"})
        note(f"Google suggestions returned {len(found)}: {found[:3]}", "notice" if found else "warning")
    except Exception as e:
        note(f"Google suggestions failed: {str(e).splitlines()[0]}", "warning")

    persistence(app)
    # Last: panes give the engine more profiles, which changes how the debugger can attach.
    real_key_checks(app, (("Ctrl+Shift+A in a page opens the AI panes", lambda: panes(app, base)),))
    check(app, "open AI panes scroll together only when asked to", lambda: panes_scroll(app, base))


def child_pages(app):
    return [pg.url for pg in app.pages() if "/child" in pg.url]


def open_child(app, base, name):
    events.clear()
    # with the debugger gone, so only the app and the engine take part
    app.go(base + "/signin").evaluate(f"setTimeout(() => signIn('{name}'), 800)")
    app.detach()

    def heard():
        if any(what == "no-window" for what, _ in events):
            raise Failed("window.open gave the page nothing")
        return any(what == "heard-" + name for what, _ in events)

    app.wait("the page to hear from the window it opened", heard, 20)


class NoKeys(Exception):
    pass


def press(app, combo):
    if not press_real(app, combo):
        raise NoKeys()


def typing(app, base):
    app.go(base + "/watched")
    # another site, so the engine changes the page's process as it does between real sites
    app.go(base.replace("127.0.0.1", "localhost") + "/watched")
    app.detach()
    time.sleep(1.5)
    events.clear()
    press(app, "k")
    app.wait("the page to get the key", lambda: any(name == "key-k" for name, _ in events), 10)


def while_busy(app, base):
    app.go(base + "/busy").evaluate("setTimeout(() => { const t = Date.now(); while (Date.now() - t < 7000); }, 2500)")
    ui = app.ui()
    before = ui.locator(TABS).count()
    ui.evaluate("""([sel, n]) => { window.__grew = 0; const id = setInterval(() => {
        if (document.querySelectorAll(sel).length > n) { window.__grew = Date.now(); clearInterval(id); }
    }, 20); }""", [TABS, before])
    app.detach()
    time.sleep(4)  # the page is busy by now
    pressed = time.time()
    press(app, "ctrl+t")
    time.sleep(6)
    grew = app.ui().evaluate("window.__grew")
    if not grew:
        raise Failed("no tab opened")
    took = grew / 1000 - pressed
    note(f"Ctrl+T over a busy page: {took * 1000:.0f} ms")
    if took > 2:
        raise Failed(f"the tab only opened after {took:.1f} s, when the page was free again")
    app.ui().keyboard.press("Control+w")


def panes(app, base):
    for n in (1, 2):
        app.invoke("isolated_add", {"name": f"Pane {n}", "input": f"{base}/watched/{n}"})
    app.go(base + "/watched")
    ui = app.ui()  # any tab command makes the interface read the new sessions
    before = ui.locator(TABS).count()
    ui.keyboard.press("Control+t")
    until_tabs(ui, before + 1)
    ui.keyboard.press("Control+w")
    until_tabs(ui, before)
    app.go(base + "/watched")
    app.detach()
    time.sleep(1.5)
    press(app, "ctrl+shift+a")
    app.wait("two open panes", lambda: len(app.invoke("ws_get")["panes"]) == 2, 15)


def real_key_checks(app, checks):
    """Real key presses while a page has the keyboard."""
    for name, fn in checks:
        try:
            fn()
            report(name, True)
        except NoKeys:
            note(f"NOT CHECKED: {name} (Windows would not bring Threadix to the front)", "warning")
        except Exception as e:
            report(name, False, str(e).splitlines()[0] if str(e) else repr(e))
            screenshot(app, name)


def panes_scroll(app, base):
    ws = app.invoke("ws_get")
    mine = [s["id"] for s in ws["isolated"] if s["url"].startswith(base)]
    if len(mine) != 2:
        raise Failed(f"expected the two test sessions, found {len(mine)}")
    if len(ws["panes"]) != 2:  # when real keys could not be pressed
        app.ui().keyboard.press("Control+Shift+A")
        app.wait("two open panes", lambda: len(app.invoke("ws_get")["panes"]) == 2, 15)
    time.sleep(3)  # both pages load

    def second_after_first_scrolls():
        for id in mine:
            app.invoke("view_eval", {"label": f"pane-iso-{id}", "js": "scrollTo(0, 0)"})
        time.sleep(1)
        events.clear()
        app.invoke("view_eval", {"label": f"pane-iso-{mine[0]}", "js": "scrollTo(0, 1500)"})
        time.sleep(1.5)
        seen = [name for name, _ in events]
        if not any(name.startswith("scroll/watched/1/") for name in seen):
            raise Failed(f"the first pane did not scroll: {seen}")
        return [int(name.rsplit("/", 1)[1]) for name in seen if name.startswith("scroll/watched/2/")]

    if second_after_first_scrolls():
        raise Failed("the second pane moved with the setting off")
    app.invoke("settings_patch", {"patch": {"syncScroll": True}})
    time.sleep(0.5)
    moved = second_after_first_scrolls()
    if not moved or abs(moved[-1] - 1500) > 60:
        raise Failed(f"the second pane went to {moved[-3:]}, expected about 1500")


def until_tabs(ui, n):
    # polled from here: the interface's content policy forbids the in-page kind of wait
    end = time.monotonic() + 5
    while ui.locator(TABS).count() != n:
        if time.monotonic() > end:
            raise Failed(f"the tab strip did not reach {n} tabs within 5 s")
        time.sleep(0.02)


def active_index(ui):
    tabs = ui.locator(TABS)
    return next(i for i in range(tabs.count()) if "on" in (tabs.nth(i).get_attribute("class") or "").split())


def same_tab(app, base):
    before = app.tab_count()
    app.go(base + "/first")
    if app.tab_count() != before:
        raise Failed(f"tabs went from {before} to {app.tab_count()}")


def download(app, base):
    # clicked by the page itself once the debugger has gone, as it would otherwise take the file
    app.go(base + "/download").evaluate("setTimeout(() => document.querySelector('#file').click(), 800)")
    app.detach()
    time.sleep(2.5)

    def mine():
        return next((d for d in app.invoke("downloads_list") if d["url"].endswith("/slow.bin")), None)

    d = app.wait("the download with its full size", lambda: (x := mine()) and x["total"] == FILE_SIZE and x, 20)
    app.invoke("download_control", {"id": d["id"], "action": "pause"})
    time.sleep(1.5)
    paused = mine()
    if paused["state"] != "progress" or not paused["paused"]:
        raise Failed(f"after pause: {paused['state']}, paused={paused['paused']}, {paused['error']}")
    time.sleep(1.5)
    if mine()["bytes"] > paused["bytes"] + 65536:
        raise Failed("bytes kept arriving while paused")
    app.invoke("download_control", {"id": d["id"], "action": "resume"})
    app.wait("more bytes after resume", lambda: mine()["bytes"] > paused["bytes"] + 65536, 20)
    app.invoke("download_control", {"id": d["id"], "action": "cancel"})
    time.sleep(1)
    end = mine()
    if end["state"] != "failed" or end["error"] != "Cancelled":
        raise Failed(f"after cancel: {end['state']}, {end['error']}")


def persistence(app):
    def prepare():
        ui = app.ui()
        cdp = ui.context.new_cdp_session(ui)
        later = int(time.time()) + 86400
        for name, extra in (("kept", {"expires": later}), ("session", {})):
            ok = cdp.send("Network.setCookie", {"name": name, "value": "1", "domain": SITE, "path": "/", "secure": True, **extra})
            if not ok.get("success"):
                raise Failed(f"could not set the {name} cookie")
        app.invoke("security_change_secret", {"old": "", "new": PIN})

    if not check(app, "a password can be set", prepare):
        return

    def lock_closes_windows():
        open_child(app, app.url_base, "child-stays")
        app.wait("the sign-in window", lambda: child_pages(app), 10)
        app.ui().evaluate("() => void window.__TAURI_INTERNALS__.invoke('security_lock')")
        app.ui(LOCK, timeout=15)
        app.wait("the sign-in window to go", lambda: not child_pages(app), 15)
        app.ui(LOCK).keyboard.type(PIN)
        app.ui()

    check(app, "locking closes a sign-in window", lock_closes_windows)

    def updates():
        app.invoke("update_check")
        now = app.wait("an answer about updates", lambda: (lambda s: s["step"] not in ("idle", "checking", "downloading") and s)(app.invoke("update_status")), 60)
        if now["step"] == "failed" and "reach" in now["message"]:
            note(f"NOT CHECKED: looking for updates, {now['message']}", "warning")
        elif now["step"] not in ("current", "available") or now["automatic"]:
            raise Failed(f"this copy was not installed, but: {now}")
        else:
            note(f"updates: {now['step']} {now['version'] or ''}")

    check(app, "looks for updates, and never installs one over a copy that was not installed", updates)

    def quits():
        ui = app.ui()
        try:
            ui.click('button[aria-label="Close window"]', no_wait_after=True, timeout=5000)
        except Exception as e:  # the page can go before the click is confirmed
            print(f"(close click: {str(e).splitlines()[0]})")
        app.detach()
        try:
            app.proc.wait(timeout=30)
        except subprocess.TimeoutExpired:
            raise Failed("did not quit within 30 s of closing its window")
        if app.proc.returncode != 0:
            raise Failed(f"quit with code {app.proc.returncode}")
        time.sleep(3)  # the engine finishes writing after the app has gone

    check(app, "quits cleanly", quits)
    app.stop()
    # added while the app is closed, so everything above ran the default way
    add_extension(os.path.join(app.folder, "ThreadixData", "extensions", "e2e"))

    def asks():
        app.start()
        app.ui(LOCK, timeout=60).keyboard.type(PIN)
        app.ui()

    if not check(app, "asks for the password after a restart, and it opens", asks):
        return

    def still_signed_in():
        ui = app.ui()
        names = sorted(c["name"] for c in cookies(app, ui)[1])
        if names != ["kept", "session"]:
            raise Failed(f"cookies after a restart: {names}, expected ['kept', 'session']")

    check(app, "still signed in after quitting", still_signed_in)

    def extension():
        url = app.url_base + "/ext"

        def working():
            page = app.go(url)  # it may still be starting on the first load
            if page.evaluate("document.documentElement.dataset.ext") != "on":
                raise Failed("its content script did not run")
            if page.evaluate("window.extBlockedLoaded === true"):
                raise Failed("its blocking rule did not apply")
            return True

        app.wait("the extension to work", working, 30)

    check(app, "an unpacked extension runs and can block requests", extension)

    def listed(name):
        return next((x for x in app.invoke("extensions_info")["items"] if x["name"] == name), None)

    def open_popup(title, ext_id):
        old = {t["targetId"] for t in app.targets()}  # one that is still open makes way for the new one
        app.ui().click(".ext-btn")
        menu = app.page("the extensions menu", lambda pg: UI_HOST in pg.url and pg.get_by_role("menuitem", name=title).count() > 0, 10)
        menu.get_by_role("menuitem", name=title).click()

        def there():
            seen = app.targets()
            mine = [t for t in seen if t["targetId"] not in old and t["url"].startswith(f"chrome-extension://{ext_id}/") and t["type"] not in ("service_worker", "background_page")]
            if mine:
                return mine[0]
            said = app.ui().locator(".toast").all_inner_texts()
            raise Failed(f"windows: {len(windows_of(app.proc.pid))}, message: {said}, showing: {[(t['type'], t['url'][:60]) for t in seen]}")

        found = app.wait("its popup", there, 15)
        time.sleep(1.5)  # past the moment when menus and windows pass the keyboard around
        if len(windows_of(app.proc.pid)) != 2:
            raise Failed(f"the popup did not stay on screen: {len(windows_of(app.proc.pid))} window(s)")
        return found

    def popup():
        item = listed("e2e")
        if not item or not item["running"] or not item["popup"]:
            raise Failed(f"not listed as running with a popup: {item}")
        found = open_popup("Threadix test", EXT_ID)
        app.wait("the popup's own page", lambda: app.evaluate_in(found, "!!document.querySelector('#hi')"), 5)
        if app.evaluate_in(found, "typeof chrome.storage?.local?.get") != "function":
            raise Failed("its page has no extension functions")

    check(app, "an extension's popup opens from the toolbar", popup)

    ASK = "chrome.tabs.query({active: true, currentWindow: true}).then(t => t.map(x => x.url).join(' '))"

    def right_tab():
        first, second = app.url_base + "/ext-first", app.url_base + "/ext-second"
        app.go(first)
        app.ui().keyboard.press("Control+t")
        app.wait("a new tab", lambda: app.ui().locator(".tab.on", has_text="New Tab").count() == 1, 10)
        found = open_popup("Threadix test", EXT_ID)
        got = app.evaluate_in(found, ASK)
        if got != "chrome://newtab/":
            raise Failed(f"on the New Tab page it was told: {got}")
        app.go(second)
        found = open_popup("Threadix test", EXT_ID)
        got = app.evaluate_in(found, ASK)
        if got != second:
            raise Failed(f"told {got}, expected {second}")
        # the way a password manager reaches the page it fills in
        got = app.evaluate_in(found, "chrome.tabs.query({active: true, currentWindow: true}).then(t => chrome.tabs.sendMessage(t[0].id, 'where'))")
        if got != second:
            raise Failed(f"its message reached {got}, expected {second}")
        every = app.evaluate_in(found, "chrome.tabs.query({}).then(t => t.map(x => x.url).join(' '))")
        if first not in every or "tauri.localhost" in every:
            raise Failed(f"all tabs: {every}")

    check(app, "an extension acts on the page you are looking at", right_tab)

    def background():
        first, second = app.url_base + "/ext-first", app.url_base + "/ext-second"
        found = open_popup("Threadix test", EXT_ID)
        asks = "Promise.race([chrome.runtime.sendMessage('current'), new Promise(r => setTimeout(r, 5000, 'no answer'))])"
        got = app.evaluate_in(found, asks)
        if got != second:
            raise Failed(f"told {got}, expected {second}")
        # does the engine notice when you go back to an older tab? For information, not a pass or a fail
        app.ui().keyboard.press("Control+1")
        time.sleep(1.5)
        found = open_popup("Threadix test", EXT_ID)
        here, got = app.evaluate_in(found, ASK), app.evaluate_in(found, asks)
        note(f"after going back to {here}, an extension's background part is told: {got}", "notice" if here == got else "warning")

    check(app, "an extension's background part is told the page, not its own popup", background)

    def popup_does():
        made = app.url_base + "/ext-made"
        found = open_popup("Threadix test", EXT_ID)
        app.evaluate_in(found, f"void chrome.tabs.create({{url: '{made}'}})")
        app.web(made)
        app.wait("the popup to go", lambda: len(windows_of(app.proc.pid)) == 1, 10)
        found = open_popup("Threadix test", EXT_ID)
        app.evaluate_in(found, "void setTimeout(() => window.close(), 100)")
        app.wait("the popup to close itself", lambda: len(windows_of(app.proc.pid)) == 1, 10)
        found = open_popup("Threadix test", EXT_ID)
        app.evaluate_in(found, "void chrome.runtime.openOptionsPage()")
        shown = lambda: [t for t in app.targets() if t["url"] == f"chrome-extension://{EXT_ID}/options.html"]
        page = app.wait("its settings window", shown, 10)[0]
        app.evaluate_in(page, "void setTimeout(() => window.close(), 100)")
        app.wait("its settings window to close", lambda: len(windows_of(app.proc.pid)) == 1, 10)

    check(app, "a popup can open a tab, open its settings and close itself", popup_does)

    store = {"tried": False}

    def from_store():
        try:
            app.invoke("extension_add", {"from": f"https://chromewebstore.google.com/detail/x/{STORE_ID}"})
        except Exception as e:
            if "Could not reach" in str(e):
                note("NOT CHECKED: adding from the Chrome Web Store, which this machine could not reach", "warning")
                return
            raise
        item = listed(STORE_ID)
        if not item or item["on"] or item["running"] or "uBlock" not in item["title"]:
            raise Failed(f"should be listed, turned off until you allow it: {item}")
        app.invoke("extension_set", {"name": STORE_ID, "on": True})
        store["tried"] = True

    check(app, "an extension can be added from the Chrome Web Store", from_store)

    def after_restart():
        app.invoke("extension_set", {"name": "e2e", "on": False})
        app.stop()
        time.sleep(2)  # the engine lets go of its files
        asks()
        item = listed("e2e")
        if not item or item["running"] or item["on"]:
            raise Failed(f"turned off, but: {item}")
        page = app.go(app.url_base + "/ext")
        time.sleep(1)
        if page.evaluate("document.documentElement.dataset.ext") == "on":
            raise Failed("an extension that was turned off still ran")
        if store["tried"]:
            item = listed(STORE_ID)
            if not item or not item["running"]:
                raise Failed(f"turned on, but: {item}")
            open_popup(item["title"], STORE_ID)

    check(app, "turning extensions on and off takes effect after a restart", after_restart)


def main():
    if sys.platform != "win32":
        sys.exit("e2e_windows.py runs on Windows only")
    from playwright.sync_api import sync_playwright

    exe = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/ci/threadix.exe")
    if not os.path.isfile(exe):
        sys.exit(f"not found: {exe}")

    server = ThreadingHTTPServer(("127.0.0.1", 0), Site)
    server.daemon_threads = True
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_address[1]}"

    folder = tempfile.mkdtemp(prefix="threadix-e2e-")
    app = None
    try:
        with sync_playwright() as p:
            app = App(p, exe, folder)
            app.url_base = base
            try:
                run(app, base)
            except Exception as e:
                report("the test itself", False, repr(e))
            finally:
                if any(not ok for _, ok, _ in results):
                    print("--- engine processes:\n" + engine_command_lines()[:3000])
                app.stop()
    finally:
        if ON_CI:
            clear_policy()
        summary()
        time.sleep(2)  # the engine releases its files a moment after exit
        shutil.rmtree(folder, ignore_errors=True)
    failed = [name for name, ok, _ in results if not ok]
    print(f"{len(results) - len(failed)} passed, {len(failed)} failed")
    sys.exit(1 if failed or not results else 0)


if __name__ == "__main__":
    main()
