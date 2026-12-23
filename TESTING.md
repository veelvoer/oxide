# Testing

* Unit tests: `cargo test --release`.
* Nested, scripted, frame-recorded UI tests: [tools/testbed](tools/testbed/README.md) and
  [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md).
* Real hardware: run `oxide-session` from a TTY. If the screen stays black, `~/.cache/oxide/oxide.log` says why;
  `RUST_LOG=debug` and `OXIDE_DRM_DEVICE=/dev/dri/cardN` help. Please include `oxide-ctl doctor`.

Note: CI (`.github/workflows/ci.yml`, read-only token) builds the workspace and runs the unit tests, and runs
`shellcheck` (errors only) on the session scripts and a QML syntax check on the shell. It does not build the Android
or Wear OS apps, and nothing in CI starts the compositor on a GPU or a real session. The testbed (nested compositor under kwin_wayland) needs a graphical session and is run by hand.

## Manual connectivity checklist

Run on real hardware before a release (each line: what to do, what you should see). Use a phone hotspot for the
Wi-Fi steps.

* **Wi-Fi, wrong password.** *Settings → Wi-Fi*, pick a secured network, type a wrong password, **Join**. The row
  shows *Connecting…* with its button disabled, then the toast says *Wrong password…* and the password field opens
  again. `ps aux | grep nmcli` while it connects must not show the password. No half-made profile is left
  (`nmcli connection show`).
* **Wi-Fi, right password.** Same network, the right password: *Connected to …*; the network is marked *Saved*
  (also when the profile's name differs from the SSID: `nmcli connection modify <uuid> connection.id Other`).
* **Quick settings, secured network.** Open quick settings, unfold Wi-Fi: lock icons on secured networks, connected
  first, then by signal (%). Click a secured network that is not saved: Settings opens on Wi-Fi with its password
  field. Change a saved network's password on the hotspot and click it: *Failed — wrong password?*.
* **Ethernet only.** Wi-Fi off or no Wi-Fi adapter, cable in: the bar shows the Ethernet icon, quick settings say
  *Wired* (or show an *Ethernet* tile); unplug: *Cable unplugged*.
* **NetworkManager stopped.** `sudo systemctl stop NetworkManager`: the Wi-Fi page says it is not running and shows
  `sudo systemctl enable --now NetworkManager` with **Copy**; quick settings show *Network · NetworkManager is not
  running*; nothing spins. Start it again: everything comes back within a few seconds.
* **bluetoothd stopped.** `sudo systemctl stop bluetooth`: the Bluetooth page says so at once (no endless spinner)
  and shows `sudo systemctl enable --now bluetooth`. `rfkill block bluetooth`: the page shows `rfkill unblock all`.
* **Sound.** Quick settings: the arrow next to the volume lists outputs; pick another (HDMI, headset): sound moves,
  *Settings → Sound* shows it *in use*. Mute with the speaker icon: the Sound page shows *Mute* on. Microphone row:
  mute and pick another input. `systemctl --user stop pipewire wireplumber`: the Sound page and quick settings
  explain instead of showing dead sliders.
* **VPN and airplane mode.** With a VPN/WireGuard profile: the VPN tile switches it (`nmcli connection show
  --active`). Airplane mode: Wi-Fi and Bluetooth go off; off again: both come back.
* **Monitor hot-plug.** Plug and unplug a second screen while windows are open: windows move to the remaining
  screen, the bar appears on the new one, *Settings → Displays* lists it, and its settings come back on re-plug.
* **Keyboard.** Open quick settings with the keyboard focused: Tab / arrows move between tiles (focus ring), Space
  switches, Enter opens, Escape closes.
