#!/usr/bin/env python3
"""YouTube Music for the console (Music.qml): one JSON command per line on stdin, one JSON event per line on stdout.

It uses your Google login (cmd "login" opens a browser window to sign in, see ytlogin.py) or, without that, the one of ytmusic-tui
(~/.config/ytmusic-tui/browser.json); the cookie is sent to music.youtube.com and to yt-dlp (for the best sound), nowhere else.
Without a login the home page and search still work, the library does not. mpv (with yt-dlp) plays the sound.

commands: {"cmd":"login"|"logout"|"status"} {"cmd":"home"|"library"|"liked"} {"cmd":"search","q":..} {"cmd":"open","id":..,"title":..}
          {"cmd":"play","items":[..],"index":0} {"cmd":"toggle"|"next"|"prev"|"stop"} {"cmd":"seek","by":10}
events:   {"ev":"login","state":"in"|"out"|"waiting"|"failed","text":..} {"ev":"list","key":..,"title":..,"items":[{kind,id,title,sub,art}]} {"ev":"state",..} {"ev":"error","key":..,"text":..}
"""
import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from collections.abc import Iterator
from typing import Any

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ytlogin  # noqa: E402  (next to this file; python is run with -I, which leaves the script folder out)

Json = dict[str, Any]
ORIGIN = "https://music.youtube.com"
OUT = threading.Lock()
SIGNING = threading.Lock()


def emit(**ev: Any) -> None:
    with OUT:
        sys.stdout.write(json.dumps(ev) + "\n")
        sys.stdout.flush()


# ---------------------------------------------------------------- YouTube Music


class NeedLogin(Exception):
    pass


class NoRedirect(urllib.request.HTTPRedirectHandler):
    """The login cookie goes to music.youtube.com and nowhere else."""

    def redirect_request(self, *a: Any, **k: Any) -> None:
        return None


OPENER = urllib.request.build_opener(NoRedirect)


def login_cookie() -> str:
    mine = ytlogin.saved_cookie()
    if mine:
        return mine
    base = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    try:
        with open(os.path.join(base, "ytmusic-tui", "browser.json"), encoding="utf-8") as f:
            c = json.load(f).get("cookie", "")
    except (OSError, ValueError, AttributeError):
        return ""
    return c if isinstance(c, str) and "\n" not in c and "\r" not in c else ""


COOKIE_FILE = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}", f"oxide-music-cookies-{os.getpid()}.txt")


def cookie_file() -> str:
    """The login as a cookie file for yt-dlp (what Premium needs for its best sound), in the runtime folder, for you only."""
    jar = [p.strip().split("=", 1) for p in login_cookie().split(";") if "=" in p]
    if not jar:
        return ""
    try:
        fd = os.open(COOKIE_FILE, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write("# Netscape HTTP Cookie File\n")
            for k, v in jar:
                f.write(f".youtube.com\tTRUE\t/\tTRUE\t2147483647\t{k}\t{v}\n")
    except OSError:
        return ""
    return COOKIE_FILE


def call(endpoint: str, body: Json, login: bool = False) -> Json:
    headers = {"Content-Type": "application/json", "Origin": ORIGIN, "User-Agent": "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0"}
    cookie = login_cookie()
    jar = dict(p.strip().split("=", 1) for p in cookie.split(";") if "=" in p)
    sid = jar.get("__Secure-3PAPISID") or jar.get("SAPISID")
    if sid:
        now = str(int(time.time()))
        digest = hashlib.sha1(f"{now} {sid} {ORIGIN}".encode()).hexdigest()
        headers.update({"Cookie": cookie, "Authorization": f"SAPISIDHASH {now}_{digest}", "X-Goog-AuthUser": "0"})
    elif login:
        raise NeedLogin
    version = time.strftime("1.%Y%m%d.01.00", time.gmtime(time.time() - 86400))
    body = dict(body, context={"client": {"clientName": "WEB_REMIX", "clientVersion": version, "hl": "en"}})
    req = urllib.request.Request(f"{ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false", json.dumps(body).encode(), headers)
    try:
        with OPENER.open(req, timeout=20) as r:
            return json.load(r)
    except urllib.error.HTTPError as e:
        if e.code in (401, 403) and login:
            raise NeedLogin from None
        raise


def walk(o: Any, names: set[str]) -> Iterator[tuple[str, Any]]:
    """Every renderer with one of these names, in order (not looking inside one that was found)."""
    if isinstance(o, dict):
        for k, v in o.items():
            if k in names:
                yield k, v
            else:
                yield from walk(v, names)
    elif isinstance(o, list):
        for x in o:
            yield from walk(x, names)


def text(o: Json | None) -> str:
    return "".join(r.get("text", "") for r in (o or {}).get("runs", []))


def dig(o: Any, *path: str | int) -> Any:
    for p in path:
        if isinstance(o, dict):
            o = o.get(p)
        elif isinstance(o, list) and isinstance(p, int) and p < len(o):
            o = o[p]
        else:
            return None
    return o


def picture(o: Any) -> str:
    for _, t in walk(o, {"thumbnails"}):
        if t:
            url = t[-1].get("url", "")
            return url if url.startswith("https://") else ""
    return ""


def kind_of(browse_id: str) -> str:
    if browse_id.startswith("UC"):
        return "artist"
    return "album" if browse_id.startswith("MPRE") else "playlist"


def card(name: str, r: Json) -> Json | None:
    if name == "musicTwoRowItemRenderer":
        title, sub = text(r.get("title")), text(r.get("subtitle"))
        nav = r.get("navigationEndpoint") or {}
        video = dig(nav, "watchEndpoint", "videoId")
    else:
        cols = [text(dig(c, "musicResponsiveListItemFlexColumnRenderer", "text")) for c in r.get("flexColumns", [])]
        title, sub = (cols + [""])[0], " · ".join(c for c in cols[1:3] if c)
        nav = r.get("navigationEndpoint") or {}
        video = dig(r, "playlistItemData", "videoId")
        if not video and not dig(nav, "browseEndpoint", "browseId"):
            for _, w in walk(r.get("overlay"), {"watchEndpoint"}):
                video = w.get("videoId")
                break
    browse = dig(nav, "browseEndpoint", "browseId")
    if not title or not (video or browse):
        return None
    if video:
        return {"kind": "song", "id": video, "title": title, "sub": sub, "art": picture(r.get("thumbnail") or r.get("thumbnailRenderer"))}
    # podcasts and channels of other kinds have nothing to play here
    if not browse.startswith(("VL", "MPRE", "UC", "RD")):
        return None
    return {"kind": kind_of(browse), "id": browse, "title": title, "sub": sub, "art": picture(r.get("thumbnail") or r.get("thumbnailRenderer"))}


def cards(data: Json) -> list[Json]:
    seen, out = set(), []
    for name, r in walk(data.get("contents", data), {"musicTwoRowItemRenderer", "musicResponsiveListItemRenderer"}):
        c = card(name, r)
        if c and (c["kind"], c["id"]) not in seen:
            seen.add((c["kind"], c["id"]))
            out.append(c)
    return out


def album_look(data: Json, items: list[Json]) -> list[Json]:
    """The songs of an album carry no cover (and sometimes no artist) of their own: they get the album's."""
    head = next((r for _, r in walk(data, {"musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer"})), None)
    if head:
        art, by = picture(head.get("thumbnail")), text(head.get("straplineTextOne"))
        for i in items:
            i["art"] = i["art"] or art
            i["sub"] = i["sub"] or by
    return items


def fetch(key: str, title: str, endpoint: str, body: Json, login: bool = False) -> None:
    try:
        data = call(endpoint, body, login)
        emit(ev="list", key=key, title=title, items=album_look(data, cards(data)))
    except NeedLogin:
        emit(ev="error", key=key, text="Sign in with your Google account to see your playlists here. Press A.", login=True)
    except (OSError, ValueError) as e:
        why = f"YouTube Music answered {e.code}" if isinstance(e, urllib.error.HTTPError) else "No answer from YouTube Music. Is the internet working?"
        emit(ev="error", key=key, text=why)


# ---------------------------------------------------------------- mpv


class Player:
    def __init__(self) -> None:
        self.lock = threading.RLock()
        self.proc: subprocess.Popen[bytes] | None = None
        self.sock: socket.socket | None = None
        self.queue: list[Json] = []
        self.st: Json = {"pos": 0.0, "dur": 0.0, "paused": False, "index": -1, "idle": True, "loading": False}
        self.path = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}", f"oxide-music-{os.getpid()}.sock")

    def start(self) -> bool:
        if self.proc and self.proc.poll() is None and self.sock:
            return True
        for tool in ("mpv", "yt-dlp"):
            if not shutil.which(tool):
                emit(ev="error", key="player", text=f"{tool} is not installed: it is needed to play music.")
                return False
        jar = cookie_file()
        args = ["mpv", "--no-config", "--no-video", "--idle=yes", "--no-terminal", "--ytdl-format=bestaudio/best", "--prefetch-playlist=yes",
                "--audio-client-name=YouTube Music", *([f"--ytdl-raw-options=cookies={jar}"] if jar else []), "--title=YouTube Music", f"--input-ipc-server={self.path}"]
        # media keys and the media card of the bar, when the mpris plugin is installed
        for p in ("/usr/lib/mpv-mpris/mpris.so", "/usr/share/mpv/scripts/mpris.so", "/etc/mpv/scripts/mpris.so"):
            if os.path.exists(p):
                args.append(f"--script={p}")
                break
        self.proc = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(100):
            try:
                s = socket.socket(socket.AF_UNIX)
                s.connect(self.path)
                break
            except OSError:
                s.close()
                time.sleep(0.05)
        else:
            emit(ev="error", key="player", text="mpv did not start.")
            return False
        self.sock = s
        threading.Thread(target=self.listen, args=(s,), daemon=True).start()
        for n, prop in enumerate(("time-pos", "duration", "pause", "playlist-pos", "idle-active", "core-idle"), 1):
            self.send("observe_property", n, prop)
        return True

    def send(self, *cmd: Any) -> None:
        with self.lock:
            if self.sock:
                try:
                    self.sock.sendall((json.dumps({"command": list(cmd)}) + "\n").encode())
                except OSError:
                    self.sock = None

    def listen(self, s: socket.socket) -> None:
        last = 0.0
        for line in s.makefile("r", encoding="utf-8", errors="replace"):
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("event") == "end-file" and m.get("reason") == "error":
                i = self.st["index"]
                name = self.queue[i]["title"] if 0 <= i < len(self.queue) else "This song"
                emit(ev="error", key="player", text=f"{name} cannot be played.")
                continue
            if m.get("event") == "file-loaded":
                self.st["loading"] = False
                self.state()
                continue
            if m.get("event") == "start-file":
                self.st.update(loading=True, pos=0.0, dur=0.0)
                self.state()
                continue
            if m.get("event") != "property-change":
                continue
            name, v = m.get("name"), m.get("data")
            if name == "time-pos":
                self.st["pos"] = v or 0.0
                if time.monotonic() - last < 1:
                    continue
                last = time.monotonic()
            elif name == "duration":
                self.st["dur"] = v or 0.0
            elif name == "pause":
                self.st["paused"] = bool(v)
            elif name == "playlist-pos":
                self.st["index"] = -1 if v is None else v
            elif name == "idle-active":
                self.st["idle"] = bool(v)
            else:
                continue
            self.state()
        with self.lock:
            if self.sock is s:
                self.sock = None
        self.st.update(idle=True, index=-1, loading=False)
        self.state()

    def state(self) -> None:
        i = self.st["index"]
        song = self.queue[i] if 0 <= i < len(self.queue) and not self.st["idle"] else None
        emit(ev="state", active=bool(song), song=song, pos=self.st["pos"], dur=self.st["dur"], paused=self.st["paused"],
             loading=self.st["loading"], index=i, count=len(self.queue))

    def play(self, items: list[Json], index: int) -> None:
        songs = [i for i in items if i.get("kind") == "song" and isinstance(i.get("id"), str) and i["id"].replace("-", "").replace("_", "").isalnum()]
        if not songs or not self.start():
            return
        wanted = items[index].get("id") if 0 <= index < len(items) else None
        index = next((n for n, s in enumerate(songs) if s["id"] == wanted), 0)
        self.send("stop")
        self.queue = songs
        # added without playing, then the wanted one starts: mpv would load the first one for nothing
        for s in songs:
            self.send("loadfile", f"https://music.youtube.com/watch?v={s['id']}", "append")
        self.send("set_property", "pause", False)
        self.send("playlist-play-index", index)

    def quit(self) -> None:
        self.send("quit")
        if self.proc:
            try:
                self.proc.wait(2)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        for f in (self.path, COOKIE_FILE):
            try:
                os.unlink(f)
            except OSError:
                pass


# ----------------------------------------------------------------


def login_state() -> None:
    emit(ev="login", state="in" if login_cookie() else "out", text="")


def sign_in(player: Player) -> None:
    done = ytlogin.sign_in(lambda st, text: emit(ev="login", state=st, text=text))
    if done:
        player.send("stop")     # the next song starts with the new login
        player.quit()
        player.proc = None
        player.sock = None
        login_state()


def handle(player: Player, m: Json) -> None:
    c = m.get("cmd")
    if c == "login":
        if not SIGNING.acquire(blocking=False):
            return
        try:
            sign_in(player)
        finally:
            SIGNING.release()
    elif c == "status":
        login_state()
    elif c == "logout":
        ytlogin.logout()
        login_state()
    elif c == "home":
        fetch("home", "For you", "browse", {"browseId": "FEmusic_home"})
    elif c == "library":
        fetch("library", "Your playlists", "browse", {"browseId": "FEmusic_liked_playlists"}, login=True)
    elif c == "liked":
        fetch("liked", "Liked songs", "browse", {"browseId": "VLLM"}, login=True)
    elif c == "search":
        # songs only: what somebody with a controller searches for
        fetch("search", m.get("q", ""), "search", {"query": m.get("q", ""), "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA=="})
    elif c == "open":
        fetch("open", m.get("title", ""), "browse", {"browseId": m.get("id", "")})
    elif c == "play":
        player.play(m.get("items", []), m.get("index", 0))
    elif c == "toggle":
        player.send("cycle", "pause")
    elif c == "next":
        player.send("playlist-next")
    elif c == "prev":
        # like every player: back to the start first, the song before after that
        player.send("playlist-prev") if player.st["pos"] < 4 else player.send("seek", 0, "absolute")
    elif c == "seek":
        player.send("seek", m.get("by", 10), "relative")
    elif c == "stop":
        player.send("stop")


def main() -> None:
    player = Player()
    login_state()
    try:
        for line in sys.stdin:
            try:
                m = json.loads(line)
            except ValueError:
                continue
            if m.get("cmd") in ("home", "library", "liked", "search", "open", "login"):
                threading.Thread(target=handle, args=(player, m), daemon=True).start()
            else:
                handle(player, m)
    finally:
        player.quit()


if __name__ == "__main__":
    main()
