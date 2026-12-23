# Accessibility

*Settings → Theme → Accessibility* gathers the settings that make the desktop easier to see and calmer to use.

| Setting | What it does | Stored as |
|---|---|---|
| High contrast | Switches to the high-contrast palette (dark or light, following *Mode*). Turning it off brings back the palette you had before. | `[theme] preset = "high-contrast"`, the previous one in `contrast_return` |
| Text size | 80 % to 160 % for the text in the bar, launcher and panels (text that uses the shell's type tokens; some older labels keep a fixed size for now). | `[theme] text_scale` (0.8 to 1.6), written to `theme.json` as `text_scale` |
| Reduce motion | Windows, panels and workspaces change without moving or zooming. The same switch as *Animations → Enabled*, inverted. | `[animations] enabled = false` |
| Sticky keys | Shift, Ctrl, Alt or Super pressed and let go on its own stays on for the next key. | `[accessibility] sticky_keys` |
| Slow keys | A key counts only after it was held this long (0 = off). | `[accessibility] slow_keys_ms` |
| Bounce keys | A key pressed again this soon after it was let go is ignored (0 = off). | `[accessibility] bounce_keys_ms` |
| Middle-click paste | Off: the middle button no longer pastes the last selected text. | `[accessibility] middle_click_paste` |
| Zoom step | How much the screen magnifier zooms per key press or wheel notch. | `[accessibility] zoom_step` |

## High contrast

Pure black and white backgrounds, one strong accent (yellow on dark, deep blue on light), and plain colours instead
of blended tones. A unit test (`high_contrast_meets_wcag_aa` in `crates/oxide-config/src/theme.rs`) checks every
pair the shell draws, in both modes and both styles, against WCAG 2 AA: 4.5:1 for text, 3:1 for borders and other
UI marks.

| Pair | Dark | Light |
|---|---|---|
| text on bg | 21.0 | 21.0 |
| text on surface | 19.4 | 18.8 |
| text on raised | 16.5 | 16.4 |
| muted on surface | 12.6 | 11.3 |
| ink on accent | 14.5 | 10.0 |
| line on raised (border) | 6.2 | 5.2 |

The status colours (good, warn, bad, blue), the accent and the container pairs are checked against 4.5:1 too.

* A custom accent is ignored while high contrast is on: an arbitrary colour could not be guaranteed readable.
* With the *Material Expressive* style the colours stay as they are (Expressive normally rebuilds them from the
  accent); only the big round shapes are taken over.

## Keyboard

* Esc closes every popup (quick settings, notification centre, calendar, launcher).
* In quick settings and panels, Tab moves between buttons, switches and sliders, a 2 px ring in the accent colour
  shows which one has the focus, Space or Enter presses it, and arrows (Home/End) move a slider. Disabled controls
  are dimmed.
* Notification centre: Up/Down choose, Enter opens the whole message, Delete dismisses. Calendar: Left/Right change
  the month, Home goes back to today.
* Icon-only buttons in the bar and tray items show a tooltip after half a second.
* `Super+/` lists every shortcut, searchable. The lock screen warns when Caps Lock is on.

## Sticky, slow and bounce keys

```toml
[accessibility]
sticky_keys = true
slow_keys_ms = 300     # 0 = off
bounce_keys_ms = 300   # 0 = off
```

* **Sticky keys.** Tap Shift, Ctrl, Alt or Super (press and let go with nothing else): it stays on for the next key,
  so Ctrl, then C is Ctrl+C. Several can be on together (Ctrl, Shift, T). Tap it a second time to lock it on for every
  key; a third tap turns it off. A mouse click uses up the modifiers that are on for one key, so Shift then click is
  Shift+click and Super then drag moves a window. Holding a modifier and pressing a key works as always.
  The bar shows a pill before the quick-settings button with the modifiers that are on: outlined for one key, filled
  when locked (the `sticky` module; IPC state fields `sticky` and `sticky_locked`).
* **Slow keys.** A key has to be held `slow_keys_ms` before it counts; a shorter press is dropped. The key then
  repeats as usual if it is held longer.
* **Bounce keys.** The same key pressed again within `bounce_keys_ms` after it was let go is ignored (other keys are
  not affected).

How it works: every key from the physical keyboard goes through a small filter (`crates/oxide-config/src/a11y_keys.rs`,
unit tested) before Oxide's shortcuts and the app see it, in the order bounce, slow, sticky. A tapped modifier is kept
*pressed* rather than imitated: its release is held back until the next key (or click) is let go, so apps, the keyboard
layout and Oxide's own shortcuts (Super, then Return) all see an ordinary held modifier. Notes:

* Keys sent by `oxide-ctl input`, the phone app and send-key binds are not filtered.
* While Super is on for the next key the shortcut overlay (Super held) shows, which lists what the next key does.
* Turning sticky keys off lets go of every modifier it was holding.

## Screen magnifier

| Keys | Action | Bind action |
|---|---|---|
| `Super+Alt+=` | Zoom in by one step | `zoom_in` |
| `Super+Alt+-` | Zoom out by one step | `zoom_out` |
| `Super+Ctrl+scroll` | Zoom in (wheel up) or out, one step per notch | |
| `Super+0` | Zoom off (every screen) | `zoom_reset` |

```toml
[accessibility]
zoom_step = 0.5   # per press; the factor goes from 1x (off) to 8x
```

(`Super+=` and `Super+-` already make the main area bigger or smaller, so the magnifier uses `Super+Alt`, as GNOME
does.) The whole screen under the pointer is magnified, the bar and the cursor included, and the view follows the
pointer the way GNOME's *proportional* mode does: the pointer stays where it is on the screen and the picture is
scaled around it, so pointing at the left edge shows the left edge of the desktop, the middle shows the middle, and
everything under the pointer is exactly what a click hits. Each screen has its own factor; the keys act on the screen
under the pointer. The zoom changes smoothly (like windows moving) and at once when animations are off (*Reduce
motion*). The IPC state's `zoom` field has the focused screen's factor, for a shell that wants to show it
(`OxideState.zoom`).

Notes:

* It is drawn by scaling every element of the frame around the pointer (no extra copy of the screen per frame), so
  an app that redraws only redraws its magnified area; moving the pointer while zoomed redraws the whole screen.
  Magnified pictures are scaled up from their normal size, so text gets soft at high factors (apps are not asked to
  draw at a higher resolution).
* Screenshots and screen sharing taken through Oxide show the magnified picture.
* The pure math (focus point, the part of the screen shown, clamping) is in `crates/oxide-config/src/zoom.rs`, with
  unit tests.

## Middle-click paste

On Linux, selecting text puts it in the *primary selection*, and a middle click pastes it. Apps do the pasting
themselves, so the compositor cannot just swallow middle clicks (that would also break middle-click to open a link in a
new tab, or to close a tab). With `middle_click_paste = false` Oxide stops handing the primary selection out instead:

* apps that start afterwards do not see the primary-selection protocol at all (`zwp_primary_selection_device_manager_v1`
  is hidden from them), so they have nothing to paste from other apps;
* apps already running keep the protocol but are offered no selection any more, and the current one is cleared.
  Turning the switch back on helps those right away; apps started while it was off need a restart to get it back.

What it does not cover: a middle click still pastes text selected *in the same app* in toolkits that keep their own copy
(GTK and Qt do this when the protocol is missing; Firefox has its own `middlemouse.paste` setting), and X11 apps under
XWayland keep X11's own primary selection between them. The normal clipboard (Ctrl+C / Ctrl+V) is not affected.

## Own shells

Read `text_scale` from `~/.config/oxide/theme.json` and multiply font sizes by it. Use the colour pairs above
(`text`/`muted` on `bg`/`surface`/`raised`, `ink` on `accent`) to keep the contrast.
