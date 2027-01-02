"""Serves the built UI (dist/) and runs ui_behaviour.py against it,
then panes_behaviour.py, lock_behaviour.py, flows_behaviour.py, pages_behaviour.py, home_behaviour.py, depth_behaviour.py and safety_behaviour.py.
Needs: npm ci && npm run build, pip install -r tests/requirements.txt, playwright install chromium."""
import os, subprocess, sys, time, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PORT = int(os.environ.get("THREADIX_PORT", "4173"))
URL = f"http://127.0.0.1:{PORT}/"


def wait_for(server):
    for _ in range(60):
        if server.poll() is not None:
            sys.exit(f"UI server exited with code {server.returncode} (is port {PORT} taken?)")
        try:
            urllib.request.urlopen(URL, timeout=1).close()
            return
        except OSError:
            time.sleep(0.5)
    sys.exit("UI server did not answer within 30 s")


def main():
    if not os.path.isfile(os.path.join(ROOT, "dist", "index.html")):
        sys.exit("dist/ is missing: run `npm run build` first")
    # node directly, not npm/npx: one process, so stopping it leaves nothing behind on Windows.
    server = subprocess.Popen(
        ["node", "node_modules/vite/bin/vite.js", "preview",
         "--host", "127.0.0.1", "--port", str(PORT), "--strictPort"],
        cwd=ROOT,
    )
    try:
        wait_for(server)
        code = 0
        for name, query in (("ui_behaviour.py", "?demo"), ("panes_behaviour.py", "?demo"), ("lock_behaviour.py", ""), ("flows_behaviour.py", "?demo"), ("pages_behaviour.py", "?demo&ext"), ("home_behaviour.py", "?demo&many"), ("depth_behaviour.py", "?demo"), ("safety_behaviour.py", "?demo")):
            suite = os.path.join(ROOT, "tests", name)
            env = {**os.environ, "THREADIX_URL": URL + query}
            code |= subprocess.call([sys.executable, suite], env=env, timeout=300)
    finally:
        server.terminate()
        server.wait(timeout=10)
    sys.exit(code)


if __name__ == "__main__":
    main()
