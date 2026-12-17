#!/bin/sh
# Lists the installed Steam games for the console, one per line:
#   appid|name|cover|hero|logo|last played (unix time)|size on disk (bytes)
# (the pictures come from Steam's own cache and may be empty)
root=""
for d in "$HOME/.local/share/Steam" "$HOME/.steam/steam" "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam"; do
  [ -d "$d/steamapps" ] && root="$d" && break
done
[ -n "$root" ] || exit 0
cache="$root/appcache/librarycache"
pic() { # appid, file name(s)...
  id="$1"; shift
  for n in "$@"; do
    [ -f "$cache/${id}_$n" ] && { echo "$cache/${id}_$n"; return; }
    f=$(find "$cache/$id" -name "$n" 2>/dev/null | head -1)
    [ -n "$f" ] && { echo "$f"; return; }
  done
}
{
  echo "$root/steamapps"
  grep -h '"path"' "$root/steamapps/libraryfolders.vdf" 2>/dev/null | sed 's/.*"path"[^"]*"\([^"]*\)".*/\1\/steamapps/'
} | sort -u | while IFS= read -r lib; do
  for f in "$lib"/appmanifest_*.acf; do
    [ -f "$f" ] || continue
    val() { sed -n "s/.*\"$1\"[^\"]*\"\(.*\)\".*/\1/p" "$f" | head -1; }
    id=$(sed -n 's/.*"appid"[^"]*"\([0-9][0-9]*\)".*/\1/p' "$f" | head -1)
    name=$(val name)
    case "$name" in Proton*|"Steam Linux Runtime"*|"Steamworks Common"*|"") continue ;; esac
    printf '%s|%s|%s|%s|%s|%s|%s\n' "$id" "$name" \
      "$(pic "$id" library_600x900.jpg library_capsule.jpg library_header.jpg)" \
      "$(pic "$id" library_hero.jpg)" "$(pic "$id" logo.png)" "$(val LastPlayed)" "$(val SizeOnDisk)"
  done
done
