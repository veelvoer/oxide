# Accessibility

*Settings → Theme → Accessibility* gathers the settings that make the desktop easier to see and calmer to use.

| Setting | What it does | Stored as |
|---|---|---|
| High contrast | Switches to the high-contrast palette (dark or light, following *Mode*). Turning it off brings back the palette you had before. | `[theme] preset = "high-contrast"`, the previous one in `contrast_return` |
| Text size | 80 % to 160 % for the text in the bar, launcher and panels (text that uses the shell's type tokens; some older labels keep a fixed size for now). | `[theme] text_scale` (0.8 to 1.6), written to `theme.json` as `text_scale` |
| Reduce motion | Windows, panels and workspaces change without moving or zooming. The same switch as *Animations → Enabled*, inverted. | `[animations] enabled = false` |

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

## Own shells

Read `text_scale` from `~/.config/oxide/theme.json` and multiply font sizes by it. Use the colour pairs above
(`text`/`muted` on `bg`/`surface`/`raised`, `ink` on `accent`) to keep the contrast.
