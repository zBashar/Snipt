"""Presses Save, Restore and Reset in the menu of a running copy of Snipt, with a real mouse.
Usage: python tests/backup_test.py   (after bash build.sh test)"""
import ctypes, glob, os, shutil, subprocess, sys, tempfile, time
from ctypes import wintypes

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
data = open(os.path.join(ROOT, "build", "snipt.exe"), "rb").read()
# A name of its own, so this copy never talks to one the user is running, and a name of its own for the backups
for a, b in [("Snipt.OneInstance", "Snipt.TwoInstance"), ("SniptMain", "SniptMaix")]:
    a, b = a.encode("utf-16le"), b.encode("utf-16le")
    assert a in data, a
    data = data.replace(a, b)
folder = tempfile.mkdtemp(prefix="snipt-backup-")
exe, ini, shared = (os.path.join(folder, n) for n in ("snipt.exe", "snipt.ini", "shared"))
open(exe, "wb").write(data)
os.mkdir(shared)
OWN = b"name=Dune;base=Aero;round=6\r\n"
open(os.path.join(shared, "own.txt"), "wb").write(OWN)
os.environ["KASHKOOL_STYLE"] = shared
STYLE = "kit_style_made=name=Dune;base=Aero;round=6"
open(ini, "w", encoding="utf-16").write("[snipt]\nreplaceSnippingTool=0\nareaKey=0\nwidgetKey=0\nagainKey=0\nautoUpdate=0\narabic=0\njpg=1\ntips=9\nkit_style=Aero\nkit_style_follow=0\n" + STYLE + "\n")

user = ctypes.windll.user32
user.SetProcessDPIAware()
user.FindWindowExW.restype = user.FindWindowW.restype = wintypes.HWND
user.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
user.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user.IsWindowVisible.argtypes = [wintypes.HWND]
user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
documents = ctypes.create_unicode_buffer(260)
ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, documents)
failed = 0

def check(name, ok):
    global failed
    failed += not ok
    print("ok    " if ok else "FAILED", name, flush=True)

def until(what, seconds=10):
    for _ in range(seconds * 10):
        found = what()
        if found: return found
        time.sleep(0.1)
    return what()

def settings(path=ini):
    try: return open(path, encoding="utf-16").read().splitlines()
    except (OSError, UnicodeError): return []  # Snipt is writing it this very moment

def main():
    return user.FindWindowW("SniptMaix", None)

def process():
    number = wintypes.DWORD()
    user.GetWindowThreadProcessId(main(), ctypes.byref(number))
    return number.value

def menu():
    """The one window of the running copy that is as wide as the menu."""
    last, me = None, process()
    while last := user.FindWindowExW(None, last, "SniptWindow", None):
        owner, r = wintypes.DWORD(), wintypes.RECT()
        user.GetWindowThreadProcessId(last, ctypes.byref(owner))
        user.GetWindowRect(last, ctypes.byref(r))
        if owner.value == me and user.IsWindowVisible(last) and r.right - r.left > 150 and r.bottom - r.top > 150: return r

def press(x, y, wait=0.8):
    """At this place of the menu, in its own points: it is 360 of them wide."""
    r = menu()
    scale = (r.right - r.left) / 360
    user.SetCursorPos(int(r.left + x * scale), int(r.top + y * scale))
    user.mouse_event(1, 1, 0, 0, 0)
    time.sleep(0.3)
    user.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    user.mouse_event(4, 0, 0, 0, 0)
    time.sleep(wait)

def unfold():
    subprocess.Popen([exe])
    check("the menu opens", until(menu) is not None)
    time.sleep(1)
    press(331 - 38, 26, 1.5)

def picture(name):
    try:
        from PIL import ImageGrab
        os.makedirs(os.path.join(ROOT, "build", "shots"), exist_ok=True)
        r = menu()
        ImageGrab.grab((r.left, r.top, r.right, r.bottom)).save(os.path.join(ROOT, "build", "shots", name + ".png"))
    except Exception as e: print("no picture:", e)

def backups():
    return sorted(p for p in glob.glob(os.path.join(documents.value, "Snipt backup *.ini")) if p not in before)

before = set(glob.glob(os.path.join(documents.value, "Snipt backup *.ini")))
SAVE, BRING, RESET, ROW = 210, 265, 321, 850  # the row of the backup is the last but one
subprocess.Popen([exe, "tray"])
try:
    check("Snipt runs", until(main))
    time.sleep(1.5)
    unfold()
    press(SAVE, ROW)
    check("Save makes one file in Documents", len(until(backups) or []) == 1)
    saved = settings(backups()[0]) if backups() else []
    check("it holds the settings and the style someone made", "jpg=1" in saved and any(l.startswith("kit_style_made=name=Dune;base=Aero") for l in saved))
    check("and nothing that belongs to this PC", not any(l.split("=")[0] in ("exe", "ran", "tips", "lastCheck", "historyFrom") for l in saved))
    first = process()
    press(RESET, ROW)
    picture("backup-1-reset-again")
    check("one press on Reset changes nothing", process() == first and "jpg=1" in settings() and len(backups()) == 1)
    time.sleep(1)
    press(RESET, ROW)
    check("the second starts Snipt again", until(lambda: process() not in (0, first)))
    time.sleep(1.5)
    now = settings()
    check("with the settings of the beginning", bool(now) and "jpg=1" not in now and not any("Dune" in l for l in now))
    check("the language and what is counted stay", "arabic=0" in now and "tips=9" in now)
    check("a backup was made before", len(backups()) == 2)
    check("the saved styles of all apps are untouched", open(os.path.join(shared, "own.txt"), "rb").read() == OWN)
    unfold()
    second = process()
    press(BRING, ROW)
    check("one press on Restore changes nothing", process() == second and "jpg=1" not in settings())
    press(BRING, ROW)
    check("the second starts Snipt again", until(lambda: process() not in (0, second)))
    time.sleep(1.5)
    now = settings()
    check("with the settings of the backup and the style someone made", "jpg=1" in now and any(l.startswith("kit_style_made=name=Dune;base=Aero") for l in now))
    unfold()
    picture("backup-2-restored")
finally:
    subprocess.run([exe, "quit"], timeout=10)
    for p in backups(): os.remove(p)
    time.sleep(1)
    shutil.rmtree(folder, ignore_errors=True)
print(failed, "failed")
sys.exit(1 if failed else 0)
