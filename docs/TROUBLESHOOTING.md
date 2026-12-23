# Troubleshooting

Start with `oxide-ctl doctor` and the logs: `~/.cache/oxide/oxide.log` (compositor, `RUST_LOG=debug` for more) and
`~/.cache/oxide/shell.log` (shell).

| Problem | Try |
|---|---|
| Black screen / back to the login prompt right away | read `oxide.log`. Is `seatd` running or are you in a logind session? Pick another GPU with `OXIDE_DRM_DEVICE=/dev/dri/card1` |
| No bar, panels or wallpaper | Quickshell missing or too old (`quickshell --version`, needs 0.3+). `shell.log` shows QML errors. *Settings → Shell → Restart*, or `oxide-ctl restart-shell` |
| Shortcuts do nothing | the keyboard layout may differ: *Settings → Input → Layout*. Check the bind in *Shortcuts*. For `Super+<digit>` on AZERTY etc. nothing needs changing (position based) |
| Volume / brightness keys do nothing | install `wireplumber` (or `pactl`) and `brightnessctl`; check `oxide-ctl doctor`; your user needs permission for backlight (`video` group or the `brightnessctl` udev rule) |
| Wi-Fi page: "NetworkManager is installed but not running" (quick settings: *Network · NetworkManager is not running*) | `sudo systemctl enable --now NetworkManager`. If another tool owns the network (iwd alone, connman, systemd-networkd) Oxide has no Wi-Fi UI: see [INSTALL.md](INSTALL.md) |
| Wi-Fi page: "NetworkManager (nmcli) is not installed" | install `networkmanager` / `network-manager` / `NetworkManager`, then the command above |
| Wi-Fi page: "This computer has no Wi-Fi adapter" | no wireless device (or no driver: `nmcli dev`, `lspci -k`). On a cable nothing is needed; quick settings show an *Ethernet* tile |
| Wi-Fi is "switched off by a key, a switch or airplane mode" | `rfkill unblock all` (or the Wi-Fi key / BIOS switch); `rfkill list` shows what blocks it |
| Joining Wi-Fi: "Wrong password (or the network asked for one)" | the password prompt opens again: retype it. A saved network whose password changed asks the same way |
| Joining Wi-Fi: "That network is not in range any more" | move closer, press **Scan** (the list refreshes from NetworkManager's last scan, Scan asks for a new one) |
| Joining Wi-Fi: "This network uses a company sign-in (802.1X)" | enterprise networks (eduroam, offices) are set up with `nmtui` or `nm-connection-editor`; after that they join from the list |
| Quick settings: a secured network opens Settings | networks that need a password (not saved yet, or the password failed: *Failed — wrong password?*) are joined in *Settings → Wi-Fi*, which opens with that network's password field |
| The bar shows no network on a wired PC | fixed: a connected cable shows the Ethernet icon and *Wired*. If it still shows nothing, NetworkManager is not running (above) or does not manage the cable (`nmcli dev` shows it *unmanaged*) |
| Bluetooth page: "The Bluetooth service (bluetoothd) is not running" | `sudo systemctl enable --now bluetooth` |
| Bluetooth page: "No Bluetooth adapter was found" | `rfkill unblock all`; check `bluetoothctl list` and that the adapter's driver/firmware is loaded (`dmesg \| grep -i bluetooth`) |
| Bluetooth: "The device did not answer" / pairing refused | put the device in pairing mode, close by; remove it (*Advanced → Remove*) and pair again |
| Sound page: "PipeWire is not running (or WirePlumber is not)" | `systemctl --user enable --now pipewire pipewire-pulse wireplumber` |
| Sound page: "wpctl is not installed" | install `wireplumber` (PulseAudio without PipeWire is not supported by the Sound page) |
| Sound plays on the wrong device | quick settings: the arrow next to the volume lists outputs (the one next to the microphone lists inputs); or *Settings → Sound → Use this* |
| Quick settings: "Brightness: no built-in screen found" | normal on a desktop with external monitors (no backlight). On a laptop install `brightnessctl` and allow your user (`video` group or its udev rule) |
| Screenshots fail | install `grim` and `slurp` |
| X11 app does not start | install `xwayland`; `xwayland = true` in `[general]` |
| Screen sharing or file pickers missing | screen sharing needs `xdg-desktop-portal`, `xdg-desktop-portal-wlr` and PipeWire running; file pickers need the gtk (or kde) backend. `oxide-ctl doctor` checks them; see [SCREEN-SHARING.md](SCREEN-SHARING.md) |
| Wrong colors after switching shells | *Settings → Theme*, pick a palette (an own shell uses *From wallpaper* by default) |
| The theme does not follow my wallpaper | *Theme → Palette → From wallpaper*. With your own shell the background layer must be visible (not covered by a fullscreen window) for a moment after the wallpaper changes |
| A setting reverted | with *Apply instantly* off, press **Save**. `oxide-ctl reload` re-reads the file, discarding unsaved changes |
| Locked out of the lock screen | switch to a text console (`Ctrl+Alt+F3`) and log in. `oxide-ctl unlock` refuses while the screen locker is still alive (a security measure), so first stop the stuck locker: `pkill -x swaylock` (or the locker you use), or restart the shell with `oxide-ctl restart-shell`. Then run `oxide-ctl unlock` |
| High memory use | the shell restarts itself above 600 MB; `OXIDE_SHELL_LIMIT_MB=400` lowers that. Look at `ps -o rss,cmd -C oxide,quickshell` |
| Config broke something | move `~/.config/oxide/oxide.toml` away; Oxide starts with defaults. *Settings → Config → Reset everything* does the same |

## Reporting a bug

Include: `oxide-ctl doctor`, the last lines of `oxide.log` and `shell.log`, your distro and GPU, and what you
did. If a visual glitch: a screenshot, and if you can the frames recorded with the test bed
(`tools/testbed`).
