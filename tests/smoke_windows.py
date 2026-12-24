"""WINDOWS-ONLY smoke test of a built Threadix.exe. A fresh copy opens straight into the browser (no
password). Cookies are put into its profile and a password is set; after quitting and starting it
again, it asks for the password, and the cookies are still there.

    python tests/smoke_windows.py [target/release/threadix.exe]

Needs: pip install -r tests/requirements.txt (no browser download: it attaches to WebView2).

It runs a copy of the exe in portable mode inside a temp folder, so your own data is not touched.
The interface is read through WebView2's debugging port, switched on from outside for this copy only:
by environment variable, or on CI (where the runner is elevated and WebView2 ignores the variable)
by a machine policy for `threadix-smoke.exe` that is removed afterwards. The product is unchanged.

Why not stop at "a window appears": lib.rs shows the window after 4 s even if the interface is dead.
"""
import os, shutil, socket, subprocess, sys, tempfile, time

EXE_NAME = "threadix-smoke.exe"
TITLE = "Threadix"
UI_HOST = "tauri.localhost"
LOCK_MARKER = ".lk-root .lk-hidden"  # the PIN field, drawn once it can be typed into
# the toolbar is drawn under a lock screen too, but is inert there
UI_MARKER = '#root:not([inert]) input[aria-label="Search or enter address"]'
PIN = "135790"  # throwaway, for the temp folder only
POLICY = r"SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments"
SITE = "https://stay-signed-in.example/"  # nothing is loaded from it
START_TIMEOUT = 60
SETTLE = 10


class Failed(Exception):
    pass


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def visible_window(pid):
    """True if the process owns a visible top-level window titled TITLE."""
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
    return bool(found)


def alive(proc):
    if proc.poll() is not None:
        raise Failed(f"Threadix exited by itself, code {proc.returncode} (0x{proc.returncode & 0xFFFFFFFF:08X})")


def wait_until(proc, what, probe, timeout=START_TIMEOUT):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        alive(proc)
        if probe():
            print(f"PASS {what}", flush=True)
            return
        time.sleep(0.5)
    raise Failed(f"timed out after {timeout} s waiting for: {what}")


def ui_shows(playwright, port, marker, act=None):
    """The interface webview exists and has drawn `marker`. With `act`, then runs it on that page."""
    try:
        browser = playwright.chromium.connect_over_cdp(f"http://127.0.0.1:{port}", timeout=3000)
    except Exception as e:  # port not open yet
        ui_shows.last = f"cannot attach: {str(e).splitlines()[0]}"
        return False
    try:
        pages = [p for c in browser.contexts for p in c.pages]
        ui_shows.last = f"pages: {[p.url for p in pages]}"
        for page in pages:
            # the popout shares the host; only the main interface draws these
            if UI_HOST in page.url and page.locator(marker).count():
                if act:
                    act(page)
                return True
        return False
    except Exception as e:  # page navigating or closing under us
        ui_shows.last = str(e).splitlines()[0]
        return False
    finally:
        browser.close()  # detaches; the app keeps running


def sign_in_and_set_password(page):
    """One cookie with an expiry date and one without (a "session" cookie), then a password."""
    page.context.add_cookies([
        {"name": "kept", "value": "1", "url": SITE, "expires": int(time.time()) + 86400},
        {"name": "session", "value": "1", "url": SITE},
    ])
    page.evaluate("pin => window.__TAURI_INTERNALS__.invoke('security_change_secret', {old: '', new: pin})", PIN)


def type_pin(page):
    page.keyboard.type(PIN)
    page.wait_for_timeout(500)


def check_cookies(page):
    names = sorted(c["name"] for c in page.context.cookies(SITE))
    if names != ["kept", "session"]:
        raise_later.append(f"cookies after a restart: {names}, expected ['kept', 'session']")


raise_later = []  # ui_shows swallows exceptions, so a failed check is noted here


ui_shows.last = "never tried"


def set_policy(port):
    import winreg

    with winreg.CreateKeyEx(winreg.HKEY_LOCAL_MACHINE, POLICY, 0,
                            winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
        winreg.SetValueEx(key, EXE_NAME, 0, winreg.REG_SZ, f"--remote-debugging-port={port}")


def clear_policy():
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, POLICY, 0,
                            winreg.KEY_SET_VALUE | winreg.KEY_WOW64_64KEY) as key:
            winreg.DeleteValue(key, EXE_NAME)
    except OSError:
        pass


def warn(message):
    prefix = "::warning title=Threadix smoke test::" if os.environ.get("GITHUB_ACTIONS") else "WARN "
    print(prefix + message, flush=True)


def quit_app(proc, port):
    """Closes the window the way a person does and waits for the process to end by itself."""
    from playwright.sync_api import sync_playwright

    with sync_playwright() as p:
        ui_shows(p, port, 'button[aria-label="Close window"]',
                 act=lambda page: page.click('button[aria-label="Close window"]', no_wait_after=True))
    try:
        proc.wait(timeout=30)
    except subprocess.TimeoutExpired:
        raise Failed("Threadix did not quit within 30 s of closing its window")
    if proc.returncode != 0:
        raise Failed(f"quit with code {proc.returncode}")
    print("PASS quits cleanly")
    time.sleep(3)  # the engine finishes writing after the app has gone


def report_profile_location(folder):
    """A portable copy keeps the web engine's folder, and so the sign-ins, beside the exe."""
    if os.path.isdir(os.path.join(folder, "ThreadixData", "engine", "EBWebView")):
        print("PASS web profile is beside the exe (portable)")
        return
    raise Failed("the web engine's folder is not in ThreadixData/engine")


def report_sealed_files(folder):
    """T05: user data is sealed files (*.bin). A plain data/*.json file would mean private data in clear text."""
    root = os.path.join(folder, "ThreadixData")
    sealed = sorted(n for n in os.listdir(root) if n.endswith(".bin")) if os.path.isdir(root) else []
    plain = os.path.join(root, "data")
    leaked = [n for n in os.listdir(plain) if n.endswith(".json")] if os.path.isdir(plain) else []
    if leaked:
        raise Failed(f"plain-text data files were written: {', '.join(leaked)}")
    if sealed:
        print(f"PASS data is kept in sealed files ({', '.join(sealed)}) and no plain data/*.json exists")
    else:
        warn("no sealed *.bin file in ThreadixData after start-up; nothing was saved yet")


def diagnostics():
    print("--- last interface probe:", ui_shows.last)
    print("--- WebView2 processes:")
    sys.stdout.flush()
    subprocess.run(["powershell", "-NoProfile", "-Command",
                    "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" "
                    "| ForEach-Object CommandLine"], check=False, timeout=60)


def main():
    if sys.platform != "win32":
        sys.exit("smoke_windows.py runs on Windows only")
    from playwright.sync_api import sync_playwright

    exe = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/release/threadix.exe")
    if not os.path.isfile(exe):
        sys.exit(f"not found: {exe} (build with: npm run tauri -- build --no-bundle)")

    folder = tempfile.mkdtemp(prefix="threadix-smoke-")
    shutil.copy(exe, os.path.join(folder, EXE_NAME))
    with open(os.path.join(folder, "portable.txt"), "w") as f:
        f.write("smoke test\n")

    port = free_port()
    env = dict(os.environ)
    on_ci = os.environ.get("GITHUB_ACTIONS") == "true"
    proc = None
    code = 1
    try:
        if on_ci:
            env.pop("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", None)
            set_policy(port)
        else:
            env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={port}"
        def start():
            return subprocess.Popen([os.path.join(folder, EXE_NAME)], cwd=folder, env=env)

        proc = start()
        wait_until(proc, "window appears", lambda: visible_window(proc.pid))
        # T05: the store no longer creates a plain "data" folder (that name is only read, to import
        # files from older builds); its sealed files appear later. The folder itself is the marker.
        wait_until(proc, "portable data folder is created",
                   lambda: os.path.isdir(os.path.join(folder, "ThreadixData")))
        with sync_playwright() as p:
            wait_until(proc, "a fresh copy opens without a password",
                       lambda: ui_shows(p, port, UI_MARKER, act=sign_in_and_set_password))
        time.sleep(2)
        quit_app(proc, port)

        proc = start()
        wait_until(proc, "window appears again", lambda: visible_window(proc.pid))
        with sync_playwright() as p:
            wait_until(proc, "the password is asked for", lambda: ui_shows(p, port, LOCK_MARKER, act=type_pin))
            wait_until(proc, "the password opens the interface",
                       lambda: ui_shows(p, port, UI_MARKER, act=check_cookies))
        if raise_later:
            raise Failed(raise_later[0])
        print("PASS still signed in after quitting")
        time.sleep(SETTLE)
        alive(proc)
        if not visible_window(proc.pid):
            raise Failed("the window disappeared")
        print(f"PASS still running after {SETTLE} s")
        report_profile_location(folder)
        report_sealed_files(folder)
        code = 0
    except Failed as e:
        print(f"FAIL {e}", flush=True)
        diagnostics()
    finally:
        if proc and proc.poll() is None:
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(proc.pid)],
                           check=False, capture_output=True)
        if on_ci:
            clear_policy()
        time.sleep(2)  # WebView2 releases its profile files a moment after exit
        shutil.rmtree(folder, ignore_errors=True)
    sys.exit(code)


if __name__ == "__main__":
    main()
