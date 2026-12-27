"""Tests updating for real, without GitHub: a pretend release server on this PC, a running copy of Snipt, and the real updater.
Usage: python tests/update_test.py   (after bash build.sh test)
       python tests/update_test.py older-snipt.exe   the same, starting from an earlier release, such as the last one written in C++"""
import hashlib, http.server, json, os, shutil, subprocess, sys, tempfile, threading, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP, TESTS = os.path.join(ROOT, "build", "snipt.exe"), os.path.join(ROOT, "build", "snipt-tests.exe")

def patched(data, pairs):
    for a, b in pairs:
        a, b = a.encode("utf-16le"), b.encode("utf-16le")
        assert len(a) == len(b) and a in data, a
        data = data.replace(a, b)
    return data

app = open(APP, "rb").read()
version = next(l.split('"')[1] for l in open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8") if l.startswith("version = "))
# A name of its own, so this copy never talks to one the user is running
APART = [("Snipt.OneInstance", "Snipt.TwoInstance"), ("SniptMain", "SniptMaix")]
# With another exe named, that one is the copy people have, and this build is what it becomes
earlier = len(sys.argv) > 1
old = patched(open(sys.argv[1], "rb").read() if earlier else app, APART)
# Later versions, spelled with as many characters as the real one so they fit in its place inside the exe
LATER = "".join("9" if c.isdigit() else c for c in version)
OTHER = LATER[:-1] + "8"
new = patched(patched(app, APART), [(version, LATER)])
wrong = patched(patched(app, APART), [(version, OTHER)])
sha = lambda d: "sha256:" + hashlib.sha256(d).hexdigest()

class GitHub(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        base = f"http://127.0.0.1:{self.server.server_port}"
        def release(tag, body, digest=None, url="/download/good", size=None, name=""):
            return json.dumps({"tag_name": tag, "name": name, "assets": [{"name": "notes.txt"}, {"name": "snipt.exe", "size": size or len(body), "digest": digest, "browser_download_url": base + url}]}).encode()
        pages = {
            "/same": release("v" + LATER, new, sha(new)), "/older": release("v0.1.0", new, sha(new)), "/broken": b"<html>sign in to the hotel wifi</html>",
            "/elsewhere": release("v" + LATER, new, sha(new), "/other/good"), "/nodigest": release("v" + LATER, new), "/tampered": release("v" + LATER, new, sha(old)),
            "/notsnipt": release("v" + LATER, b"MZ something else", sha(b"MZ something else"), "/download/junk"), "/wrongversion": release("v" + LATER, wrong, sha(wrong), "/download/wrong"),
            "/cutoff": release("v" + LATER, new, sha(new), "/download/cutoff"), "/good": release("v" + LATER, new, sha(new)),
            "/test": release("test", new, sha(new), name="Test version " + LATER), "/oldtest": release("test", wrong, sha(wrong), "/download/wrong", name="Test version 1.0.1-test.1"),
            "/capitals": release("v" + LATER, new, sha(new), "/DownLoad/good"), "/DownLoad/good": new,
            "/download/good": new, "/download/junk": b"MZ something else", "/download/wrong": wrong, "/download/cutoff": new, "/other/good": new,
        }
        body = pages.get(self.path)
        self.send_response(200 if body else 404)
        self.send_header("Content-Length", str(len(body or b"")))
        self.end_headers()
        if body: self.wfile.write(body[: len(body) // 2] if self.path == "/download/cutoff" else body)
        if self.path == "/download/cutoff": self.connection.close()

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), GitHub)
threading.Thread(target=server.serve_forever, daemon=True).start()
folder = tempfile.mkdtemp(prefix="snipt-update-")
exe = os.path.join(folder, "snipt.exe")
open(exe, "wb").write(old)
KEPT = ["arabic=1", "jpg=1", "dark=1", "folder=C:\\Pictures\\\u0635\u0648\u0631"]
ini = os.path.join(folder, "snipt.ini")
open(ini, "w", encoding="utf-16").write("[snipt]\nreplaceSnippingTool=0\nareaKey=0\nwidgetKey=0\nagainKey=0\ncornerButton=0\nautoUpdate=0\n" + "\n".join(KEPT) + "\n")
running = subprocess.Popen([exe, "tray"])
failed = 0
def check(name, ok):
    global failed
    failed += not ok
    print("ok    " if ok else "FAILED", name)
try:
    time.sleep(1.5)
    check("the old version is running while it is replaced", running.poll() is None)
    result = subprocess.run([TESTS, "update", folder, str(server.server_port)], capture_output=True, text=True, timeout=60)
    print(result.stdout.strip())
    failed += result.returncode
    check("snipt.exe is now the new version", open(exe, "rb").read() == new)
    check("the old one stepped aside", open(os.path.join(folder, "snipt-old.exe"), "rb").read() == old)
    check("no half-finished download left", not os.path.exists(os.path.join(folder, "snipt-new.exe")))
    check("the old version never noticed", running.poll() is None)
    # The Restart button. The old version, still running from a file that has been renamed under it, must start the new one.
    subprocess.run([exe, "restart"])
    check("the old version leaves", running.wait(10) == 0)
    time.sleep(2)
    # A copy still running from the old file could not have deleted it
    check("the new version runs and has cleared up the old file", not os.path.exists(os.path.join(folder, "snipt-old.exe")))
    held = False
    try: os.remove(exe)
    except PermissionError: held = True
    check("it really is running from snipt.exe", held)
    # The installer's box "Use Snipt in place of the Snipping Tool": a running copy follows, and writes it down
    def replacing(value):
        for _ in range(50):
            try:
                if f"replaceSnippingTool={value}" in open(ini, encoding="utf-16").read().splitlines(): return True
            except (OSError, UnicodeError): pass  # Snipt is writing it this very moment
            time.sleep(0.1)
        return False
    check("replace on ends at once", subprocess.run([exe, "replace", "on"], timeout=10).returncode == 0)
    check("the running copy takes Print Screen", replacing(1))
    subprocess.run([exe, "replace", "off"], timeout=10)
    check("and gives it back", replacing(0))
    spare = os.path.join(folder, "spare.exe")
    shutil.copy(exe, spare)
    subprocess.run([exe, "quit"])
    for _ in range(50):
        time.sleep(0.1)
        try: os.remove(exe); break
        except PermissionError: pass
    check("and it quits cleanly", not os.path.exists(exe))
    # With nothing running the choice is only written down: no window, no copy left running
    check("replace on with nothing running ends at once", subprocess.run([spare, "replace", "on"], timeout=10).returncode == 0)
    check("it is written down", replacing(1))
    subprocess.run([spare, "replace", "off"], timeout=10)
    subprocess.run([spare, "replace", "off"], timeout=10)
    check("off, also when asked twice", replacing(0))
    os.remove(spare)
    check("no copy stayed running", not os.path.exists(spare))
    settings = open(ini, encoding="utf-16").read().splitlines()
    check("the settings are as they were", all(line in settings for line in KEPT))
finally:
    if running.poll() is None: running.kill()
    if os.path.exists(exe): subprocess.run([exe, "quit"], timeout=10)
    server.shutdown()
    time.sleep(0.5)
    shutil.rmtree(folder, ignore_errors=True)
print("updating:", "all good" if not failed else f"{failed} FAILED")
sys.exit(1 if failed else 0)
