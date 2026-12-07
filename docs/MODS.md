# Mods

A mod is a small QML file that adds something to the Oxide shell: a bar widget, a panel, a tweak. You do not write them by hand (you can): ask the assistant (Super+A) for something Settings cannot do, and it makes one.

* Where: `~/.config/oxide/mods/<id>/mod.qml` and `mod.json` (name, description). Which are on: `~/.config/oxide/mods.json`.
* Settings > Mods lists them with a switch and a Delete button. `oxide-ctl mods [list|enable <id>|disable <id>|remove <id>]` does the same.
* The shell loads and unloads them while it runs: nothing reloads, and the assistant stays on screen.
* In a mod: `import Quickshell`, `import QtQuick`, `import Oxide`. `OxideState` (workspaces, windows, focus, dispatch), `OxideTheme` (colors, shape, motion) and `Sys` (cpu, memory, battery, network). The root is usually a `Scope` with a `PanelWindow`, or an `Item`.
* A mod that has an error shows it in `~/.cache/oxide/shell.log` (lines starting `mod <id>:`); fix it by asking again.
* A mod is code that runs with your rights: switch off what you did not ask for.
