# Screen sharing

Browsers (Firefox, Chrome, Electron apps such as Discord and Slack), OBS and Zoom never talk to the compositor
directly to share a screen. They ask **xdg-desktop-portal** over D-Bus, the portal hands the request to a
**backend**, the backend captures the screen and sends the picture through **PipeWire**. On Oxide the backend for
screen sharing is **xdg-desktop-portal-wlr**: it captures with the wlr-screencopy protocol, which Oxide implements.

So screen sharing needs four things:

| What | Why | Debian / Ubuntu | Fedora | Arch |
|---|---|---|---|---|
| xdg-desktop-portal | the D-Bus service apps call | `xdg-desktop-portal` | `xdg-desktop-portal` | `xdg-desktop-portal` |
| xdg-desktop-portal-wlr | captures the screen (without it: apps show no screens to share, or the share fails at once) | `xdg-desktop-portal-wlr` | `xdg-desktop-portal-wlr` | `xdg-desktop-portal-wlr` |
| xdg-desktop-portal-gtk (or -kde / -gnome) | everything else: file pickers, dark mode for apps | `xdg-desktop-portal-gtk` | `xdg-desktop-portal-gtk` | `xdg-desktop-portal-gtk` |
| PipeWire + WirePlumber, running | carries the picture | `pipewire wireplumber` | `pipewire wireplumber` | `pipewire wireplumber` |

`oxide-ctl doctor` checks all four and says which package is missing.

## What Oxide sets up for you

At every start Oxide:

- sets `XDG_CURRENT_DESKTOP=oxide` (the `oxide-session` wrapper does too) and imports `WAYLAND_DISPLAY`,
  `XDG_CURRENT_DESKTOP` and friends into the D-Bus and systemd user environment
  (`dbus-update-activation-environment --systemd ...`), so the portals, started by D-Bus, find the screen;
- writes `~/.config/xdg-desktop-portal/oxide-portals.conf`: `ScreenCast` and `Screenshot` go to `wlr` when
  xdg-desktop-portal-wlr is installed, the rest to `gtk` (or `kde`, or `gnome`, whichever is installed);
- writes `~/.config/xdg-desktop-portal-wlr/oxide` (xdg-desktop-portal-wlr reads the file named after
  `XDG_CURRENT_DESKTOP` before its `config`, so a Sway or Hyprland login keeps its own), choosing how you pick the
  screen to share:
  - **slurp** installed: click the screen to share;
  - else **wofi**, **fuzzel**, **rofi** or **bemenu**: a menu of the screens;
  - else none of them: the focused screen is shared (`oxide-ctl focused-output` tells the portal which);
- restarts xdg-desktop-portal-wlr if it was still running from an earlier login (it would hold the old display).

Install the portal later and log in again: Oxide rewrites both files. Both start with the line
`# Written by Oxide: delete this line to keep your own edits.`; delete that line and Oxide leaves the file alone.

## Flatpak apps

Oxide hides wlr-screencopy (and its other privileged protocols) from sandboxed clients: a Flatpak app cannot capture
the screen by itself. Sharing from a Flatpak still works, because the Flatpak asks the portal, and
xdg-desktop-portal-wlr is a normal host program started by D-Bus: it connects to `WAYLAND_DISPLAY` directly, not
through a sandbox's security context, so it sees screencopy. The portal shows the chooser, so the app only gets the
screen you picked.

## Checking

```sh
oxide-ctl doctor                                  # portal, portal-wlr, gtk backend, PipeWire
cat ~/.config/xdg-desktop-portal/oxide-portals.conf
systemctl --user status xdg-desktop-portal xdg-desktop-portal-wlr pipewire wireplumber
```

Then open a screen-share test page (for example the WebRTC "getDisplayMedia" samples) in Firefox or Chrome.

## When it still fails

- **No screens listed, or the share stops at once**: xdg-desktop-portal-wlr is missing or not running
  (`systemctl --user status xdg-desktop-portal-wlr`), or it started before Oxide imported `WAYLAND_DISPLAY`:
  `systemctl --user restart xdg-desktop-portal-wlr`.
- **Black picture**: PipeWire is not running (`systemctl --user enable --now pipewire wireplumber`).
- **Chrome / Electron**: older versions need `--enable-features=WebRTCPipeWireCapturer` (on by default since
  Chrome 110).
- **Several portals fight**: another `*-portals.conf` in `~/.config/xdg-desktop-portal/` (for example
  `portals.conf`) is read only when no `oxide-portals.conf` exists; check that the Oxide one is there.
- **Sharing one window instead of a screen**: xdg-desktop-portal-wlr shares whole screens only.
