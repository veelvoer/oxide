# Oxide Remote (phone app)

See your PC's screen with very little delay, read its numbers, and control it from your phone. Works with several
PCs, and wakes the ones that are off with Wake-on-LAN.

| | |
|---|---|
| **Screen** | the PC's screen live (JPEG stream, up to 30 fps; only the newest frame is ever on its way, so there is no lag build-up). Control it as a touchpad (drag moves the pointer, tap clicks, long press right-clicks, two fingers scroll) or tap directly where you want to click. Type with the phone keyboard; Esc, Tab, Enter, arrows, Super and Alt+Tab are one tap away. |
| **Music** | YouTube Music on the phone itself, without a PC (see below), or on a PC: *Play on* moves what plays. |
| **Apps** | the PC's open windows (tap: to the front, ✕: close) and every installed program to start. Needs Oxide 0.46 on the PC. |
| **Stats** | CPU (total and per core, with a one-minute graph), memory and swap, network speed, temperatures (CPU, GPU, SSD), GPU load, battery, disks, the busiest programs, uptime. |
| **Control** | play/pause/next/previous and volume, switch workspaces, send text to the PC's clipboard or fetch it, open an app or a web address on the PC, show a notification, lock, sleep, restart, shut down. |
| **Full screen** | the expand button shows the PC's screen on the whole phone, in landscape, without the phone's bars. Pinch to zoom, two fingers move the zoomed picture. A touch on the little handle at the top shows the toolbar: exit, keyboard, touchpad or tap, Super, Alt+Tab, Esc. |
| **Several PCs** | each paired once; the list shows which are online, and whether at home or over the internet. |
| **Away from home** | with *Reach this PC from anywhere* on, the phone finds the PC over the internet too (see below). |
| **Wake-on-LAN** | a PC that is off shows **Wake up**: the phone sends the magic packet itself (at home), and asks every other paired PC that is on to send it too, so it also works away from home when one of your PCs is running. |
| **Looks like your phone** | the app follows the phone's dark or light mode and its Material You colors (Android 12+). In the app's settings it can use your PC's Oxide colors or Oxide's own instead. |
| **Updates** | the app checks GitHub for a newer version; **Update** downloads it and Android asks you to confirm. |

## Set up the PC

1. Install Oxide (it includes `oxide-remoted`).
2. *Settings → Phone*: switch **Let my phone connect** on.
3. If the phone does not find the PC, open the firewall: TCP 47820 and UDP 47821
   (`sudo firewall-cmd --permanent --add-port=47820/tcp --add-port=47821/udp && sudo firewall-cmd --reload`, or
   `sudo ufw allow 47820/tcp && sudo ufw allow 47821/udp`).
4. For Wake-on-LAN: enable it in the BIOS/UEFI ("Wake on LAN", "Power on by PCI-E"), and for the network card:
   `nmcli connection modify "<your wired connection>" 802-3-ethernet.wake-on-lan magic` (or `sudo ethtool -s eth0 wol g`).
   Wake-on-LAN normally works over a cable; over Wi-Fi only on few laptops.

A PC without Oxide (another distro or desktop) can run `oxide-remoted` too: stats, actions and the screen work on
any wlroots-based compositor (Sway, Hyprland, …); mouse and keyboard control need Oxide.

## Install the app

Build the APK (needs the Android SDK and NDK, and `cargo install cargo-ndk`; `rustup target add aarch64-linux-android`):

```sh
cd phone
scripts/build-apk.sh          # → OxideRemote-<version>.apk (also needs a JDK for the small Java part)
adb install OxideRemote-*.apk
```

`scripts/release.sh` builds it and publishes it as a GitHub release, where the app's **Update** button finds it.
An update installs only over an app signed with the same key, so keep the key you build with.

## Your phone on the PC

**Super+P** (or *Settings → Phone → Show my phone*) opens your phone's screen in a window, with very little delay
(scrcpy: the phone's own video encoder, typically 35–70 ms on good Wi-Fi). You can use it with mouse and keyboard
while the phone stays locked in your pocket: its own screen stays dark, a locked phone shows its lock screen. Android hides its PIN pad from screen mirrors (the picture goes black there), so unlock with **Super+Shift+P** (or *Settings → Phone → Unlock the phone*): a small prompt asks for the PIN, which is typed on the phone and never stored. Typing the PIN blind on the keyboard in the phone window works too. Closing the window turns the phone's screen off again. Super+P again closes it.

Setup, once (install `scrcpy` and `android-tools` first):

1. On the phone, turn on USB debugging (Developer options), connect it with USB and press
   *Settings → Phone → Set up phone screen*. This only lets the Oxide Remote app switch wireless debugging on and off.
2. In the app's settings, switch **Show this phone on my PCs** on.
3. *Settings → Phone → Pair over Wi-Fi → Show code*, and on the phone *Developer options → Wireless debugging →
   Pair device with QR code*: scan it. Done, no cable needed from then on.

Only Android's own wireless debugging is used (Android 11+): encrypted, only for computers the phone paired with,
and it switches itself off on another network (the app switches it back on when it starts). The old unencrypted
`adb tcpip` mode is never used. Android 10 and older work over USB only.

`[remote] phone_max_size` (1600), `phone_bitrate` (12, Mbit/s), `phone_audio` (false: the phone's sound stays on the phone).

## Files, photos, text and links

**Phone to PC.** In any app press *Share* and choose **Oxide Remote**: a small sheet asks which PC, shows how far it is, and
says when it is done. Files and photos (also several at once) go to the PC's Downloads folder; a notification there has an
*Open folder* button, nothing opens by itself. Text goes to the PC's clipboard; for a link you can also choose to open it on
the PC. The app does not have to be connected first. Keep it open while it sends: Android can stop an app that is not shown.

**PC to phone.** `oxide-ctl phone send photo.jpg report.pdf`, while Oxide Remote is open on the phone and connected to this
PC: the files appear in the phone's Downloads (Android 10 or newer). When no phone is connected it says so. With several
phones connected: `--to "Phone name"`.

**The clipboard, without opening the app.** Add the tile **Clipboard to PC** to the phone's Quick Settings: one tap puts the
phone's clipboard on the PC you used last. In the share sheet, *Send clipboard to PC* does the same with selected text (it asks
first, because any app can open it). Android 10 and newer let only an app in front read the clipboard; that is why the tile
opens something invisible for a moment. A clip marked as private (a password) is not sent.

Both sides need this version (app 0.11): otherwise the app says that the PC needs an update, and `oxide-ctl` that the app does.
The Windows host takes files too (no notification).

How a file travels: over the encrypted session, 128 KB at a time, with at most 2 MB on its way (the PC confirms what it has
written), so it is never in memory as a whole. The PC writes to `.oxide-….part` in the Downloads folder (from
`user-dirs.dirs`) and gives it its name when all of it has arrived; an unfinished one is deleted. Names lose their folders,
leading dots, control and direction characters; a name that exists gets a number and is never replaced. At most 8 GB per
file, and 256 MB always stays free.

## My watch

Settings > My watch > *Let my watch connect*: the Wear OS app (docs/WEAR.md) then uses this phone as its connection to
your PCs, over Bluetooth, so the watch needs no Wi-Fi. *Pair a watch* shows a 6-digit code for the watch.

## Music

The *Music* page needs no PC. Press the person at the top and **Sign in** with your Google account; without it you can search and get
recommendations, but there are no playlists, and YouTube may refuse to play.

* **How it works:** YouTube Music's own web page runs hidden in the app and plays; the app only has its own screens and buttons for
  it. The sign-in is on Google's page, the app does not see your password, and the login stays in the app's own storage on the phone.
* **Ads** are YouTube's: none with YouTube Premium, otherwise there are some. The app shows them as what they are, with *Skip ad* when
  YouTube allows it.
* **Internet** is needed; songs are not kept on the phone.
* It goes on when the app is closed. Pause or stop it in the notification or on the lock screen.
* **Play on** (at the bottom of the big player): this phone, or a PC that is on. What plays goes along. The PC plays it with its own
  player and its own login (the console's Music page).
* When YouTube changes its page it can stop working until an update of the app.

## Assistant

The Assistant tab talks to the PC's assistant (see ASSISTANT.md): "open Firefox", "lock the screen", "save battery".
Needs the assistant set up on the PC (Settings > Assistant).

## Other networks (school, work, a friend's)

The phone remembers each PC for good. When a PC is not at its last address (it is on another network, or got a new
address), the app looks for it by its id on the network the phone is on, tries the local addresses it was last
seen with, and reads the PC's encrypted note on ntfy for where it is now. The home screen shows the PC as
online and the saved address is updated. *Settings → Phone → Find this PC on any network* (on by default) controls the
note; it needs no port forwarding. Networks that isolate devices from each other (some schools) can still block it:
then use *Reach this PC from anywhere* or Tailscale.

## Away from home

*Settings → Phone → Reach this PC from anywhere* (off by default):

1. The PC asks your router to forward one TCP port to it (UPnP; most home routers have it on, otherwise switch it
   on in the router or forward TCP 47820 to the PC yourself). The settings page shows the public address it got.
2. Connect once at home: the phone learns where the PC can be reached.
3. When the address changes (most home connections get a new one now and then), the PC leaves an encrypted note
   for each paired phone on a [ntfy](https://ntfy.sh) server: the topic name comes from the pairing key, the content
   is sealed with it, so only that phone can find and read it. `[remote] rendezvous` points to your own ntfy server
   if you prefer.

Also used when present: the PC's global IPv6 addresses and VPN addresses (Tailscale, ZeroTier). If your provider
gives no public IPv4 address (CGNAT), IPv6 or a VPN is the way.

From the internet the PC only accepts paired phones (the phone must prove the pairing key right after the PC did,
before the PC does anything for it), never pairing, at most six handshakes at a time.

## Pair

On the PC: *Settings → Phone → Pair a phone* shows a QR code and a 6-digit code for two minutes. In the app:
**Add PC**, then either pick the PC from the list (or type its address) and type the code, or paste the pairing link
from the QR code (*Paste a pairing link*; scan the code with the camera app and copy its text, or paste it into the
address field). The PC appears on the home screen from then on.

The QR code holds `oxide-pair:2?h=<ip:port>&id=<pc_id>&s=<secret>`: a 128-bit secret instead of the 6 digits, and the
PC's id, so the phone refuses any other device answering at that address. Scanned with the phone's camera app it opens
Oxide Remote with the link filled in; pairing starts when you press *Pair* (a web page could open such a link too).

Closing the app ends its process. The watch connection (`BridgeService`) runs in a process of its own, `:bridge`, so it
goes on; it also comes back by itself after a restart of the phone and after an update of the app.
 `phone/scripts/emulator-test.sh` opens, closes and reopens the app on an emulator and CI runs it.

## Security

**Pairing (v2).** Phone and PC run CPace, a password-authenticated key exchange over ristretto255, with the code (or
the QR secret) as the password:

1. Phone → PC: `PairHello2` (phone id and name, a random nonce, mode `code` or `qr`). Discovery answers are not
   trusted for anything: whoever answers still has to know the code.
2. PC → phone: `PairChallenge2` (PC id and name, its nonce, `Y_c = y_c·G`). `G` is derived from the password, both
   nonces and both ids. `Y_c` is a random point whatever the code is.
3. Phone → PC: `PairProof2` (`Y_p`, and an HMAC over the whole transcript with a key derived from `K = y_p·Y_c`).
4. The PC computes `K = y_c·Y_p`, checks the HMAC in constant time, stores the phone, voids the code, and answers
   `PairOk2` with its own HMAC; the phone checks it **before** it stores the PC.

Someone in the middle (for example a fake discovery answer) can test exactly one guess per run, and nothing recorded
can be used to test codes offline. Limits on the PC: local network only, three failed proofs void the code, 120 s,
one phone per code, 20 s from the challenge to the proof, at most 16 unfinished handshakes from the local network,
hello messages at most 4 KiB, 10 s to send one. Settings → Phone shows failures ("someone typed a wrong code",
locked out after three, expired).

**Old phone apps.** Pairing v1 (X25519 with the code only in the key derivation) let an attacker in the middle get
the phone's proof and crack the 6 digits offline in about a second. The PC refuses it ("This phone app is too old for
secure pairing. Update Oxide Remote.") unless *Allow pairing from old phone apps* (`allow_legacy_pairing` in
`remote.json`, `oxide-remoted legacy on|off`) is on. Phones paired before keep working: the long-term key and the
session keys did not change.

**Sessions.** The phone sends a nonce; the PC answers with its nonce and `HMAC(kc, "pc")`, `kc` derived from the
long-term key and both nonces. The phone checks it before it shows *Connected* (otherwise: "Another device answered
at this PC's address"), then sends `HMAC(kc, "phone")`. Only after checking that the PC does anything for the phone
(store, clipboard, addresses). Every frame after that is ChaCha20-Poly1305 with fresh keys per direction. The phone
pings every 10 s and reconnects by itself (1, 2, 4, 8, 16, 30 s) when the link drops. Another
device that has the address of the PC now does not end it: the phone tries the other addresses and looks for the PC on the
network. Only the PC itself can (it does not know this phone any more).

**Permissions.** Each paired phone has its own, in *Settings → Phone → Paired phones* (or
`oxide-remoted perm <id> <name> on|off`):

| permission | allows | default |
|---|---|---|
| input (Control) | the screen, pointer, keys, text, workspaces and other window actions | on |
| media | play/pause, volume, brightness | on |
| power | lock, suspend, reboot, shut down, log out, wake other PCs | on |
| clipboard | read and set the clipboard, clipboard sync | on |
| files (Send files) | send files to the Downloads folder; a phone paired before this existed gets it when it has Control | on |
| unlock | unlock the PC (also needs *Let my phone unlock this PC*) | on |
| run (Run commands) | `run`, compositor actions that start programs, opening non-web addresses, the assistant | **off** |

While the PC is locked, `run` and compositor actions are refused unless this phone may unlock it (otherwise `run`
could start `oxide-ctl unlock`). The compositor says whether it is locked; when it does not answer, it counts as locked. Permissions are checked on every message, so a change counts at once. A watch
(through the phone) can only send pointer, keys, media and a few safe actions; never files, the clipboard, unlocking or the
screen, and it cannot ask for a command to be run.

*Control* is as much as sitting at the PC: who can press keys and click can also open a terminal and type a command in
it. Turning *Run commands* off stops the direct way, not that one. For a phone or watch you do not fully trust, turn
*Control* off too.

**Forget** (*Settings → Phone → Paired phones*) deletes the phone's key and closes its open sessions at once. The PC
keeps the keys in `~/.config/oxide/remote.json`, created readable only by you.

**Clipboard.** Clips a password manager marks as secret (`x-kde-passwordManagerHint` on the PC,
`EXTRA_IS_SENSITIVE` on Android) are never sent, by the sync or when asked for; text from the PC is marked sensitive on the phone. The clipboard
never goes to a watch.

**What counts as the local network.** Pairing is allowed from private addresses (10/8, 172.16/12, 192.168/16),
link-local, IPv6 ULA, and also 100.64/10, which is where Tailscale (and carrier-grade NAT) puts its peers. So any
device on your tailnet counts as local and can try to pair while a code is shown (it still needs the code). If you
share a tailnet or VPN with people you do not trust, only press *Pair a phone* when you are about to pair, and cancel
it afterwards.

* Without *Reach this PC from anywhere*, oxide-remoted is only reachable on your local network. With it, only
  the TCP port is forwarded, and only paired phones get past the first message.

## Command line

`oxide-remoted pair | status | cancel | forget <id> | rename <name> | perm <id> <name> on|off | legacy on|off`.


## Unlocking, clipboard, other PCs

* **Unlock from the phone:** Settings > Phone > "Let my phone unlock this PC" (off by default), and the phone's own *Unlock* permission. The app's PC tab has an Unlock tile; the phone asks for its fingerprint, face, PIN or pattern first and only then tells the PC.
* **Clipboard sync:** Settings > Phone > "Share the clipboard" on the PC, and "Share the clipboard with my PCs" in the app. Text only; it goes through the encrypted link. The phone can only read its clipboard while the app is open (an Android rule).
* **PC to PC:** `oxide-remote-desktop` is the same app in a window. On the PC you want to reach switch on "Let my phone connect" and press "Show code"; in Oxide Remote on the other PC pair with that code, like a phone. Then connect to see its screen, control it and use the quick actions. Both PCs run Oxide (or the Windows host).

* **How fast is PC to PC:** the screen is H.264 (ffmpeg on both PCs), pointer and keys go on a separate, immediate path. `cargo run --release -p oxide-remote --example video_probe` shows the delay of capture, encoding and decoding on your machine (add the network on top).
