// Runs inside music.youtube.com in the app's hidden page (MusicService): YouTube Music's own player plays, signed in with the
// user's account; this asks the site for lists the way the site itself does, and tells the app what happens. Everything that goes to
// the app is one JSON text: OxideMusic.post(text). The login (cookies) stays in this page.
(() => {
  if (window.ox) return;
  const post = o => { try { OxideMusic.post(JSON.stringify(o)); } catch (e) { /* the app is gone */ } };
  const cfg = k => { try { return window.ytcfg && ytcfg.get(k); } catch (e) { return undefined; } };
  const mp = () => { const m = document.querySelector("#movie_player"); return m && typeof m.loadVideoById === "function" ? m : null; };

  // ------------------------------------------------------------ asking the site
  async function sid() {
    const jar = Object.fromEntries(document.cookie.split("; ").map(c => [c.slice(0, c.indexOf("=")), c.slice(c.indexOf("=") + 1)]));
    const s = jar.SAPISID || jar["__Secure-3PAPISID"];
    if (!s) return null;
    const now = Math.floor(Date.now() / 1000), h = await crypto.subtle.digest("SHA-1", new TextEncoder().encode(`${now} ${s} ${location.origin}`));
    return `SAPISIDHASH ${now}_${[...new Uint8Array(h)].map(b => b.toString(16).padStart(2, "0")).join("")}`;
  }
  async function api(endpoint, body, query) {
    const ctx = cfg("INNERTUBE_CONTEXT"); if (!ctx) throw new Error("not ready");
    const h = { "Content-Type": "application/json" }, a = await sid();
    if (a) { h.Authorization = a; h["X-Goog-AuthUser"] = String(cfg("SESSION_INDEX") || 0); h["X-Origin"] = location.origin; }
    const r = await fetch(`/youtubei/v1/${endpoint}?prettyPrint=false${query || ""}`, { method: "POST", headers: h, body: JSON.stringify(Object.assign({ context: ctx }, body)) });
    if (!r.ok) throw new Error(r.status === 401 || r.status === 403 ? "login" : `YouTube Music answered ${r.status}`);
    return r.json();
  }

  // ------------------------------------------------------------ reading the answers
  function* walk(o, names) {
    if (Array.isArray(o)) for (const x of o) yield* walk(x, names);
    else if (o && typeof o === "object") for (const k in o) { if (names.includes(k)) yield [k, o[k]]; else yield* walk(o[k], names); }
  }
  const first = (o, name) => { for (const [, v] of walk(o, [name])) return v; return undefined; };
  const text = o => ((o && o.runs) || []).map(r => r.text || "").join("") || (o && o.simpleText) || "";
  const picture = o => { for (const [, t] of walk(o, ["thumbnails"])) if (t.length) { const u = t[t.length - 1].url || ""; return u.startsWith("//") ? "https:" + u : u.startsWith("https://") ? u : ""; } return ""; };
  const kindOf = id => id.startsWith("UC") ? "artist" : id.startsWith("MPRE") ? "album" : "playlist";
  function card(name, r) {
    let title, sub, video, len = "";
    const nav = r.navigationEndpoint || {};
    if (name === "musicTwoRowItemRenderer") { title = text(r.title); sub = text(r.subtitle); video = nav.watchEndpoint && nav.watchEndpoint.videoId; }
    else {
      const cols = (r.flexColumns || []).map(c => text(c.musicResponsiveListItemFlexColumnRenderer && c.musicResponsiveListItemFlexColumnRenderer.text));
      title = cols[0] || ""; sub = cols.slice(1, 3).filter(Boolean).join(" · ");
      len = ((r.fixedColumns || []).map(c => text(c.musicResponsiveListItemFixedColumnRenderer && c.musicResponsiveListItemFixedColumnRenderer.text))[0]) || "";
      video = r.playlistItemData && r.playlistItemData.videoId;
      if (!video && !(nav.browseEndpoint && nav.browseEndpoint.browseId)) { const w = first(r.overlay, "watchEndpoint"); video = w && w.videoId; }
      if (r.musicItemRendererDisplayPolicy === "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT") return null;   // not available
    }
    const browse = nav.browseEndpoint && nav.browseEndpoint.browseId;
    if (!title || !(video || browse)) return null;
    const art = picture(r.thumbnail || r.thumbnailRenderer);
    if (video) {
      const c = { kind: "song", id: video, title, sub, art }; if (len) c.len = len;
      // the artist's page, for the menu
      for (const [, b] of walk(r.flexColumns || r.subtitle, ["browseEndpoint"])) if (String(b.browseId).startsWith("UC")) { c.artist = b.browseId; break; }
      const like = first(r.menu, "likeButtonRenderer"); if (like) c.like = like.likeStatus === "LIKE";
      return c;
    }
    if (!/^(VL|MPRE|UC|RD)/.test(browse)) return null;
    return { kind: kindOf(browse), id: browse, title, sub, art };
  }
  const ITEMS = ["musicTwoRowItemRenderer", "musicResponsiveListItemRenderer"];
  function cards(d, seen) {
    seen = seen || new Set(); const out = [];
    for (const [n, r] of walk(d, ITEMS)) { const c = card(n, r); if (c && !seen.has(c.kind + c.id)) { seen.add(c.kind + c.id); out.push(c); } }
    return out;
  }
  const more = d => { const a = first(d, "nextContinuationData"); if (a) return a.continuation; for (const [, c] of walk(d, ["continuationItemRenderer"])) { const t = first(c, "continuationCommand"); if (t) return t.token; } return ""; };
  function shelves(d) {
    const out = [], seen = new Set();
    for (const [n, s] of walk(d, ["musicCarouselShelfRenderer", "musicShelfRenderer", "gridRenderer", "musicCardShelfRenderer"])) {
      const head = s.header || {}, title = n === "musicShelfRenderer" || n === "musicCardShelfRenderer" ? text(s.title) : text((first(head, "title")) || {});
      const items = cards(s.contents || s.items || s);
      if (items.length && !seen.has(title + items[0].id)) { seen.add(title + items[0].id); out.push({ title, items }); }
    }
    return out;
  }
  function header(d) {
    for (const [, h] of walk(d, ["musicResponsiveHeaderRenderer", "musicDetailHeaderRenderer", "musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer", "musicEditablePlaylistDetailHeaderRenderer"])) {
      const x = h.header ? first(h.header, "musicResponsiveHeaderRenderer") || h : h;
      return { title: text(x.title), sub: [text(x.straplineTextOne), text(x.subtitle), text(x.secondSubtitle)].filter(Boolean).join(" · "), art: picture(x.thumbnail || x.foregroundThumbnail) };
    }
    return null;
  }
  const signedIn = d => { for (const [, p] of walk(d.responseContext, ["params"])) for (const kv of p) if (kv.key === "logged_in") return kv.value === "1"; return !!cfg("LOGGED_IN"); };

  const PARAMS = { songs: "EgWKAQIIAWoKEAkQBRAKEAMQBA==", albums: "EgWKAQIYAWoKEAkQChAFEAMQBA==", artists: "EgWKAQIgAWoKEAkQChAFEAMQBA==", playlists: "EgeKAQQoAEABagoQAxAEEAoQCRAF" };
  async function list(key, arg, arg2) {
    switch (key) {
      case "home": { const d = await api("browse", { browseId: "FEmusic_home" }); const s = shelves(d.contents); let c = more(d.contents);
        // a second helping: the first answer has only three rows
        for (let i = 0; i < 2 && c; i++) { const e = await api("browse", {}, `&ctoken=${encodeURIComponent(c)}&continuation=${encodeURIComponent(c)}&type=next`).catch(() => null); if (!e) break; s.push(...shelves(e.continuationContents || e)); c = more(e.continuationContents || {}); }
        return { shelves: s }; }
      case "library": { const d = await api("browse", { browseId: "FEmusic_liked_playlists" }); if (!signedIn(d)) throw new Error("login"); return { items: cards(d.contents) }; }
      case "albums": { const d = await api("browse", { browseId: "FEmusic_liked_albums" }); if (!signedIn(d)) throw new Error("login"); return { items: cards(d.contents) }; }
      case "history": { const d = await api("browse", { browseId: "FEmusic_history" }); if (!signedIn(d)) throw new Error("login"); return { items: cards(d.contents) }; }
      case "liked": { const r = await open("VLLM"); if (!r.signed) throw new Error("login"); return r; }
      case "search": { const d = await api("search", { query: arg, params: PARAMS[arg2] || undefined }); return arg2 && PARAMS[arg2] ? { items: cards(d.contents) } : { shelves: shelves(d.contents) }; }
      case "suggest": { const d = await api("music/get_search_suggestions", { input: arg }); const w = []; for (const [, s] of walk(d, ["searchSuggestionRenderer", "historySuggestionRenderer"])) w.push(text(s.suggestion)); return { words: w.slice(0, 8) }; }
      case "open": return open(arg);
      case "radio": { const d = await api("next", { videoId: arg, playlistId: "RDAMVM" + arg, isAudioOnly: true, params: "wAEB" }); return { items: queueOf(d) }; }
      case "lyrics": {
        const d = await api("next", { videoId: arg, isAudioOnly: true }); let id = "";
        for (const [, b] of walk(d, ["browseEndpoint"])) if (String(b.browseId).startsWith("MPLY")) { id = b.browseId; break; }
        if (!id) return { text: "" };
        const l = first(await api("browse", { browseId: id }), "musicDescriptionShelfRenderer"); return { text: l ? text(l.description) : "", source: l ? text(l.footer) : "" };
      }
    }
    throw new Error("unknown list");
  }
  function queueOf(d) {
    const out = [];
    for (const [, r] of walk(d, ["playlistPanelVideoRenderer"])) if (r.videoId) out.push({ kind: "song", id: r.videoId, title: text(r.title), sub: text(r.longBylineText) || text(r.shortBylineText), art: picture(r.thumbnail), len: text(r.lengthText) });
    return out;
  }
  async function open(id) {
    const d = await api("browse", { browseId: id }), h = header(d), signed = signedIn(d);
    if (id.startsWith("UC")) return { header: h, shelves: shelves(d.contents), signed };
    const seen = new Set(), side = first(d.contents, "secondaryContents") || d.contents;
    // only the list itself, not the "you may also like" under it
    const body = first(side, "musicPlaylistShelfRenderer") || first(side, "musicShelfRenderer") || side, items = cards(body, seen).filter(i => i.kind === "song");
    let c = more(body);
    for (let i = 0; i < 8 && c && items.length < 800; i++) {
      const e = await api("browse", { continuation: c }, `&ctoken=${encodeURIComponent(c)}&continuation=${encodeURIComponent(c)}&type=next`).catch(() => null);
      if (!e) break;
      const src = e.continuationContents || e.onResponseReceivedActions || {}, n = cards(src, seen).filter(i => i.kind === "song"); if (!n.length) break; items.push(...n); c = more(src);
    }
    // the songs of an album have no cover or artist of their own
    if (h) for (const i of items) { i.art = i.art || h.art; i.sub = i.sub || h.sub.split(" · ")[0]; }
    return { header: h, items, signed };
  }
  const shape = r => JSON.parse(JSON.stringify(r));

  // ------------------------------------------------------------ the player
  let want = "", wantAt = 0, ended = false, last = "", nudge = 0, failed = "";
  function load(id, at) {
    want = id; wantAt = at || 0; ended = false; failed = ""; nudge = 0;
    const m = mp(); if (!m) return;      // tick() tries again when the player is there
    if (m.isMuted && m.isMuted()) m.unMute();
    m.loadVideoById(id, wantAt); m.playVideo();
  }
  const isAd = () => { const m = document.querySelector("#movie_player"); return !!m && (m.classList.contains("ad-showing") || m.classList.contains("ad-interrupting")); };
  const skipper = () => { const b = document.querySelector(".ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern"); return b && b.offsetParent !== null ? b : null; };
  function tick() {
    const m = mp(), page = /consent\./.test(location.hostname) ? "consent" : /accounts\.google/.test(location.hostname) ? "login" : m ? "ready" : "loading";
    const o = { t: "tick", page, login: !!cfg("LOGGED_IN") };
    if (m && want) {
      const ad = isAd(), st = m.getPlayerState(), vid = ((m.getVideoData && m.getVideoData()) || {}).video_id || "";
      o.ad = ad; o.id = want;
      if (!ad && vid && vid !== want && !ended) { load(want, wantAt); }      // the site went on with something of its own
      const v = ad && document.querySelector("video"), skip = ad && skipper();
      o.pos = ad ? (v ? v.currentTime : 0) : m.getCurrentTime() || 0; o.dur = ad ? (v && isFinite(v.duration) ? v.duration : 0) : m.getDuration() || 0;
      if (skip) o.skip = true;
      o.playing = ad ? !!v && !v.paused : st === 1; o.buffering = !ad && (st === 3 || st === -1 || st === 5);
      if (!ad && (st === -1 || st === 5)) { nudge++; if (nudge % 3 === 2 && nudge < 30) m.playVideo(); } else if (st === 1) nudge = 0;
      if (!ad && o.dur > 3 && (st === 0 || (o.playing && o.pos > o.dur - 0.6)) && !ended && vid === want) { ended = true; m.pauseVideo(); post({ t: "ended", id: want }); }
      const pr = m.getPlayerResponse && m.getPlayerResponse(), ps = pr && pr.playabilityStatus;
      if (ps && ps.status && ps.status !== "OK" && pr.videoDetails === undefined || (ps && ps.status && ps.status !== "OK" && ((pr.videoDetails || {}).videoId || want) === want)) {
        if (failed !== want) { failed = want; post({ t: "error", id: want, text: ps.reason || text(ps.errorScreen && first(ps.errorScreen, "reason")) || "This song cannot be played", status: ps.status }); }
      }
      const q = document.querySelector("ytmusic-you-there-renderer"); o.there = !!(q && q.offsetParent !== null);
    } else if (!m && want) { /* wait for the page */ }
    if (page === "ready" && want && m && !((m.getVideoData && m.getVideoData()) || {}).video_id && !ended) load(want, wantAt);
    const s = JSON.stringify(o); if (s !== last) { last = s; post(o); }
  }
  setInterval(tick, 500);

  window.ox = {
    async list(req, key, arg, arg2) {
      try { post(Object.assign({ t: "list", req, key, arg: arg || "", arg2: arg2 || "" }, shape(await list(key, arg, arg2)))); }
      catch (e) { const login = e.message === "login"; post({ t: "fail", req, key, arg: arg || "", arg2: arg2 || "", login, text: login ? "Sign in to see this" : e.message === "not ready" ? "YouTube Music is not ready yet" : /fetch/i.test(e.message) ? "No internet" : e.message }); }
    },
    load,
    play() { const m = mp(); const q = document.querySelector("ytmusic-you-there-renderer button"); if (q) q.click(); if (m) m.playVideo(); },
    pause() { const m = mp(); if (m) m.pauseVideo(); },
    stop() { want = ""; ended = true; const m = mp(); if (m) m.pauseVideo(); last = ""; },
    skip() { const b = skipper(); if (b) b.click(); },
    seek(s) { const m = mp(); if (m) { ended = false; m.seekTo(s, true); } },
    async like(id, on) { try { await api(on ? "like/like" : "like/removelike", { target: { videoId: id } }); post({ t: "liked", id, on }); } catch (e) { post({ t: "say", text: e.message === "login" ? "Sign in to like songs" : e.message }); } },
    async add(list, id, name) { try { await api("browse/edit_playlist", { playlistId: list.replace(/^VL/, ""), actions: [{ action: "ACTION_ADD_VIDEO", addedVideoId: id }] }); post({ t: "say", text: "Added to " + name }); } catch (e) { post({ t: "say", text: "Not added: " + e.message }); } },
    async create(name, id) { try { await api("playlist/create", { title: name, privacyStatus: "PRIVATE", videoIds: id ? [id] : [] }); post({ t: "say", text: "Made " + name }); } catch (e) { post({ t: "say", text: "Not made: " + e.message }); } },
  };
  post({ t: "hello" });
})();
