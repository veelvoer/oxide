"""Signing in to YouTube Music with a Google account, for ytmusic.py.

Google's own sign-in page opens in a browser. This program never sees the password: when you are signed in it takes the YouTube
cookies from that browser and saves them (readable by you only) in ~/.config/oxide/ytmusic-login.json. `logout` deletes them.
* With Chrome, Chromium, Brave, Edge or Vivaldi: a window with a profile of its own opens (your everyday browser is not touched);
  its cookies are read through the browser's debugging port, which listens on this computer only.
* Otherwise with Firefox: your Firefox opens the page; if you are signed in to YouTube there already it is taken at once. The
  cookies are read from Firefox's cookie file (a copy of it).
"""
import base64
import json
import os
import shutil
import socket
import sqlite3
import struct
import subprocess
import tempfile
import time
import urllib.request
from typing import Any

Json = dict[str, Any]
BROWSERS = ("google-chrome-stable", "google-chrome", "chromium", "chromium-browser", "brave", "brave-browser", "microsoft-edge-stable", "vivaldi")
START = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F"


def config_dir() -> str:
    return os.path.join(os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config"), "oxide")


def login_file() -> str:
    return os.path.join(config_dir(), "ytmusic-login.json")


def profile_dir() -> str:
    return os.path.join(os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share"), "oxide", "ytmusic-profile")


def find_browser() -> str | None:
    return next((b for b in BROWSERS if shutil.which(b)), None)


# ---------------------------------------------------------------- a small websocket (the browser's debugging port, on this computer only)


def ws_open(host: str, port: int, path: str) -> socket.socket:
    s = socket.create_connection((host, port), timeout=10)
    key = base64.b64encode(os.urandom(16)).decode()
    s.sendall(f"GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
    head = b""
    while b"\r\n\r\n" not in head:
        c = s.recv(1)
        if not c:
            raise OSError("closed")
        head += c
    if b" 101 " not in head.split(b"\r\n")[0]:
        raise OSError("the browser did not accept the connection")
    return s


def ws_send(s: socket.socket, text: str) -> None:
    data = text.encode()
    n = len(data)
    head = bytes([0x81]) + (bytes([0x80 | n]) if n < 126 else bytes([0x80 | 126]) + struct.pack(">H", n) if n < 65536 else bytes([0x80 | 127]) + struct.pack(">Q", n))
    mask = os.urandom(4)
    s.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))


def read_n(s: socket.socket, n: int) -> bytes:
    buf = b""
    while len(buf) < n:
        c = s.recv(n - len(buf))
        if not c:
            raise OSError("closed")
        buf += c
    return buf


def ws_recv(s: socket.socket) -> str:
    out = b""
    while True:
        b0, b1 = read_n(s, 2)
        n = b1 & 0x7F
        if n == 126:
            n = struct.unpack(">H", read_n(s, 2))[0]
        elif n == 127:
            n = struct.unpack(">Q", read_n(s, 8))[0]
        if n > 64 * 1024 * 1024:
            raise OSError("too much data")
        data = read_n(s, n)
        op = b0 & 0x0F
        if op == 8:
            raise OSError("closed")
        if op in (0, 1, 2):
            out += data
            if b0 & 0x80:
                return out.decode("utf-8", "replace")


def cdp(s: socket.socket, method: str, params: Json | None = None) -> Json:
    ws_send(s, json.dumps({"id": 1, "method": method, "params": params or {}}))
    while True:
        m = json.loads(ws_recv(s))
        if m.get("id") == 1:
            return m.get("result", {})


# ---------------------------------------------------------------- cookies


def keep(c: Json) -> bool:
    d = str(c.get("domain", "")).lstrip(".")
    return d == "youtube.com" or d.endswith(".youtube.com") or d == "google.com" or d.endswith(".google.com")


def header_for_music(cookies: list[Json]) -> str:
    """What a browser sends to music.youtube.com: the cookies of youtube.com (and music.youtube.com)."""
    out: dict[str, str] = {}
    for c in cookies:
        d = str(c.get("domain", "")).lstrip(".")
        if d in ("youtube.com", "music.youtube.com") and "\n" not in str(c.get("value", "")) and ";" not in str(c.get("value", "")):
            out[str(c["name"])] = str(c["value"])
    return "; ".join(f"{k}={v}" for k, v in out.items())


def signed_in(cookies: list[Json]) -> bool:
    names = {str(c["name"]) for c in cookies if str(c.get("domain", "")).lstrip(".") in ("youtube.com", "music.youtube.com")}
    return "__Secure-3PAPISID" in names or "SAPISID" in names


def save(cookie: str) -> None:
    os.makedirs(config_dir(), mode=0o700, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=config_dir(), prefix=".ytmusic-login-")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump({"cookie": cookie, "saved": int(time.time())}, f)
    os.chmod(tmp, 0o600)
    os.replace(tmp, login_file())


def saved_cookie() -> str:
    try:
        with open(login_file(), encoding="utf-8") as f:
            c = json.load(f).get("cookie", "")
    except (OSError, ValueError, AttributeError):
        return ""
    return c if isinstance(c, str) and "\n" not in c and "\r" not in c else ""


def logout() -> None:
    try:
        os.unlink(login_file())
    except OSError:
        pass
    shutil.rmtree(profile_dir(), ignore_errors=True)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


# ---------------------------------------------------------------- Firefox: its cookie file


def firefox_roots() -> list[str]:
    home = os.path.expanduser("~")
    xdg = os.environ.get("XDG_CONFIG_HOME") or os.path.join(home, ".config")
    return [os.path.join(home, ".mozilla", "firefox"), os.path.join(xdg, "mozilla", "firefox"), os.path.join(home, ".var", "app", "org.mozilla.firefox", ".mozilla", "firefox")]


def firefox_dbs() -> list[str]:
    out: list[str] = []
    for root in firefox_roots():
        try:
            for name in os.listdir(root):
                db = os.path.join(root, name, "cookies.sqlite")
                if os.path.isfile(db):
                    out.append(db)
        except OSError:
            continue
    return out


def firefox_cookies(db: str) -> list[Json]:
    """The youtube.com and google.com cookies of one Firefox profile, from a copy (Firefox has the file open)."""
    with tempfile.TemporaryDirectory(prefix="oxide-ff-") as tmp:
        for ext in ("", "-wal", "-shm"):
            if os.path.exists(db + ext):
                shutil.copy2(db + ext, os.path.join(tmp, "cookies.sqlite" + ext))
        con = sqlite3.connect(os.path.join(tmp, "cookies.sqlite"))
        try:
            rows = con.execute("SELECT name, value, host, lastAccessed FROM moz_cookies WHERE host LIKE '%youtube.com' OR host LIKE '%google.com'").fetchall()
        finally:
            con.close()
    return [{"name": n, "value": v, "domain": h, "last": a} for n, v, h, a in rows]


def firefox_login() -> list[Json]:
    """The cookies of the profile that is signed in to YouTube (the one used last when several are)."""
    best: list[Json] = []
    for db in firefox_dbs():
        try:
            c = firefox_cookies(db)
        except (OSError, sqlite3.Error):
            continue
        if signed_in(c) and (not best or max(x["last"] for x in c) > max(x["last"] for x in best)):
            best = c
    return best


def sign_in_firefox(say: Any, minutes: int) -> bool:
    found = firefox_login()
    if found:
        save(header_for_music(found))
        return True
    try:
        subprocess.Popen(["firefox", "--new-tab", START], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    except OSError:
        say("failed", "Could not open Firefox.")
        return False
    say("waiting", "Firefox opened: sign in there with your Google account. You can close the tab afterwards.")
    end = time.time() + minutes * 60
    while time.time() < end:
        time.sleep(3)
        found = firefox_login()
        if found:
            save(header_for_music(found))
            return True
    say("failed", "Signing in took too long. Try again.")
    return False


def sign_in(say: Any, minutes: int = 10) -> bool:
    """Opens the browser and waits. `say(state, text)` tells how it goes. True when the cookies are saved."""
    browser = find_browser()
    if not browser:
        if shutil.which("firefox") or firefox_dbs():
            return sign_in_firefox(say, minutes)
        say("failed", "Install Firefox, Chrome or Chromium to sign in.")
        return False
    port = free_port()
    prof = profile_dir()
    os.makedirs(prof, mode=0o700, exist_ok=True)
    proc = subprocess.Popen([browser, f"--user-data-dir={prof}", f"--remote-debugging-port={port}", "--remote-debugging-address=127.0.0.1", "--no-first-run",
                             "--no-default-browser-check", "--password-store=basic", START], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    say("waiting", "A browser window opened: sign in there with your Google account. It closes by itself.")
    end = time.time() + minutes * 60
    ok = False
    try:
        while time.time() < end:
            time.sleep(2)
            if proc.poll() is not None:
                say("failed", "The sign-in window was closed before you were signed in.")
                return False
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/version", timeout=3) as r:
                    url = json.load(r)["webSocketDebuggerUrl"]
                s = ws_open("127.0.0.1", port, url.split(str(port), 1)[1])
            except (OSError, ValueError, KeyError):
                continue
            try:
                cookies = [c for c in cdp(s, "Storage.getCookies").get("cookies", []) if keep(c)]
                if signed_in(cookies):
                    save(header_for_music(cookies))
                    cdp(s, "Browser.close")
                    ok = True
                    break
            except OSError:
                continue
            finally:
                s.close()
        if not ok:
            say("failed", "Signing in took too long. Try again.")
        return ok
    finally:
        try:
            proc.wait(5 if ok else 0.1)
        except subprocess.TimeoutExpired:
            proc.terminate()
    return ok


if __name__ == "__main__":
    import sys
    if sys.argv[1:] == ["logout"]:
        logout()
        print("signed out")
    else:
        done = sign_in(lambda st, t: print(st, t, flush=True))
        print("signed in" if done else "not signed in")
        sys.exit(0 if done else 1)
