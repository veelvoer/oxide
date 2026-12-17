#!/bin/sh
# Lists the installed Steam games for the console: "appid|name|cover picture" per line (the picture may be empty).
root=""
for d in "$HOME/.local/share/Steam" "$HOME/.steam/steam" "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam"; do
  [ -d "$d/steamapps" ] && root="$d" && break
done
[ -n "$root" ] || exit 0
{
  echo "$root/steamapps"
  grep -h '"path"' "$root/steamapps/libraryfolders.vdf" 2>/dev/null | sed 's/.*"path"[^"]*"\([^"]*\)".*/\1\/steamapps/'
} | sort -u | while IFS= read -r lib; do
  for f in "$lib"/appmanifest_*.acf; do
    [ -f "$f" ] || continue
    id=$(sed -n 's/.*"appid"[^"]*"\([0-9][0-9]*\)".*/\1/p' "$f" | head -1)
    name=$(sed -n 's/.*"name"[^"]*"\(.*\)".*/\1/p' "$f" | head -1)
    case "$name" in Proton*|"Steam Linux Runtime"*|"Steamworks Common"*|"") continue ;; esac
    cache="$root/appcache/librarycache"
    art=""
    for c in "$cache/${id}_library_600x900.jpg" "$cache/$id/library_600x900.jpg"; do [ -f "$c" ] && art="$c" && break; done
    [ -n "$art" ] || art=$(find "$cache/$id" -name library_600x900.jpg 2>/dev/null | head -1)
    printf '%s|%s|%s\n' "$id" "$name" "$art"
  done
done
