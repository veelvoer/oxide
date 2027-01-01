#!/usr/bin/env bash
# Opens, closes and reopens the app on a running emulator (or phone) and fails on any crash or "isn't responding".
# Usage: emulator-test.sh <apk> [screenshot dir]     (needs adb; `adb root` works on google_apis images)
set -uo pipefail
APK="$1"; OUT="${2:-/tmp/oxide-phone-shots}"; mkdir -p "$OUT"
PKG=dev.oxide.remote; FAIL=0
say() { echo "== $*"; }
bad() { echo "FAIL: $*"; FAIL=1; }
sh_() { adb shell "$@" </dev/null | tr -d '\r'; }
shot() { adb exec-out screencap -p > "$OUT/$1.png" </dev/null; }
app_pid() { sh_ pidof $PKG; }
top() { sh_ dumpsys activity activities | grep -m1 -E "topResumedActivity|ResumedActivity" ; }
task_id() { sh_ dumpsys activity activities | grep -oE "Task\{[^}]*$PKG[^}]*\}" | grep -m1 -oE "#[0-9]+" | tr -d '#'; }
open_app() { sh_ am start -W -n $PKG/.OxideActivity >/dev/null; sleep 6; }
# what swiping the app away in Recents does
close_app() { local t; t=$(task_id); [ -n "$t" ] || { bad "no task to close"; return; }; sh_ am stack remove "$t"; sleep 14; }
check_log() {
  local l; l=$(adb logcat -d -b main,system,crash,events </dev/null | tr -d '\r' | grep -E "ANR in $PKG|am_anr.*$PKG|am_crash.*$PKG|FATAL EXCEPTION|Fatal signal|has died.*unexpected" | grep -v "com\.google\|com\.android" | head -5)
  [ -z "$l" ] || { echo "$l"; bad "$1: crash or not responding"; }
  adb logcat -b all -c </dev/null
}
check_open() { case "$(top)" in *$PKG*) ;; *) bad "$1: the app is not in front ($(top))";; esac; [ -n "$(app_pid)" ] || bad "$1: no process"; }

adb root >/dev/null; sleep 3; adb wait-for-device
sh_ settings put global hide_error_dialogs 0
adb install -r -g "$APK" >/dev/null || { echo "install failed"; exit 1; }
adb logcat -b all -c </dev/null

say "open and close, no watch connection"
open_app; shot 1-open; check_open "first start"
close_app; check_log "close"
open_app; shot 2-reopened; check_open "start after close"; check_log "reopen"

say "new wallpaper colors while the app is open: Android makes its window anew"
OLD=$(app_pid)
sh_ "settings put secure theme_customization_overlay_packages '{\"android.theme.customization.system_palette\":\"FF5722\",\"android.theme.customization.accent_color\":\"FF5722\",\"android.theme.customization.color_source\":\"preset\"}'"; sleep 12
echo "process before: $OLD, after: $(app_pid)"; shot 2b-new-colors; check_open "after new colors"; check_log "new colors"

say "back on the first screen, then open again"
sh_ input keyevent KEYCODE_BACK; sleep 3
case "$(top)" in *$PKG*) bad "back did not leave the app";; esac
open_app; check_open "start after back"; check_log "back"

say "with the watch connection on: it survives the close"
close_app; sh_ am force-stop $PKG
U=$(sh_ stat -c %u:%g /data/data/$PKG)
sh_ "mkdir -p /data/data/$PKG/shared_prefs; echo '<?xml version=\"1.0\" encoding=\"utf-8\"?><map><boolean name=\"on\" value=\"true\" /></map>' > /data/data/$PKG/shared_prefs/bridge.xml; chown -R $U /data/data/$PKG/shared_prefs; restorecon -R /data/data/$PKG/shared_prefs"
open_app; check_open "start with bridge"
sh_ dumpsys activity services $PKG | grep -q BridgeService && B=1 || B=0
echo "bridge service running: $B, process: $(sh_ pidof $PKG:bridge)"
[ $B = 1 ] || bad "the watch service did not start"
close_app; shot 3-closed; check_log "close with bridge"
sh_ dumpsys activity services $PKG | grep -q BridgeService || bad "closing the app stopped the watch service"
open_app; shot 4-reopened-bridge; check_open "start after close with bridge"; check_log "reopen with bridge"

say "pairing link from the camera app"
sh_ "am start -W -a android.intent.action.VIEW -d 'oxide-pair:2?h=192.168.1.20:47820&id=test&s=ABCDEFGHIJKLMNOPQRSTUVWXYZ' $PKG" >/dev/null; sleep 4
shot 5-pair-link; check_open "pairing link"; check_log "pairing link"

say "an update of the app: the watch connection comes back"
close_app
sh_ dumpsys activity services $PKG | grep -q BridgeService || bad "no watch service before the update"
adb install -r -g "$APK" >/dev/null || bad "update failed"
B=0; for _ in 1 2 3 4 5 6 7 8 9 10; do sleep 2; sh_ dumpsys activity services $PKG | grep -q BridgeService && { B=1; break; }; done
[ $B = 1 ] || bad "the watch service did not come back after the update"
check_log "update"

say "shared by another app: text, a photo, several, and nonsense"
SEND="am start -W -n $PKG/.OxideActivity"
sh_ "$SEND -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT 'A page https://example.org/x'" >/dev/null; sleep 4
shot 6-share-text; check_open "share text"; check_log "share text"
# while the app runs (onNewIntent); a picture in the media store
adb push "$OUT/1-open.png" /sdcard/Pictures/oxide-share.png >/dev/null </dev/null
sh_ "content call --uri content://media/ --method scan_file --arg /storage/emulated/0/Pictures/oxide-share.png" >/dev/null; sleep 3
ID=$(sh_ "content query --uri content://media/external/images/media --projection _id" | grep -oE "_id=[0-9]+" | tail -1 | cut -d= -f2)
echo "picture in the media store: ${ID:-none}"
U=content://media/external/images/media/${ID:-1}
sh_ "$SEND -a android.intent.action.SEND -t image/png --grant-read-uri-permission --eu android.intent.extra.STREAM $U" >/dev/null; sleep 4
shot 7-share-photo; check_open "share a photo"; check_log "share a photo"
# from a cold start, a file that is not there and one that is a path (never taken)
close_app
sh_ "$SEND -a android.intent.action.SEND -t '*/*' --eu android.intent.extra.STREAM content://nobody/1" >/dev/null; sleep 6
shot 8-share-gone; check_open "share something that is gone"; check_log "share something that is gone"
sh_ "$SEND -a android.intent.action.SEND -t '*/*' --eu android.intent.extra.STREAM file:///data/data/$PKG/files/pcs.json" >/dev/null; sleep 3
shot 9-share-path; check_open "share a path"
sh_ "$SEND -a android.intent.action.SEND_MULTIPLE -t '*/*'" >/dev/null; sleep 3
check_open "share nothing"; check_log "share nonsense"
# Android finds the app for the share sheet
for T in text/plain image/jpeg application/pdf; do
  sh_ "cmd package query-activities --brief -a android.intent.action.SEND -t $T" | grep -q "$PKG/.OxideActivity" || bad "not in the share sheet for $T"
done

say "the clipboard to the PC, without the app"
sh_ "am start -W -n $PKG/.ClipShareActivity -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT hello" >/dev/null; sleep 3
shot 10-clip-share; [ -n "$(sh_ pidof $PKG:clip)" ] || bad "no clipboard process"
sh_ input keyevent KEYCODE_BACK; sleep 1
sh_ "am start -W -n $PKG/.ClipActivity" >/dev/null; sleep 4
shot 11-clip-tile; case "$(top)" in *ClipActivity*) bad "the clipboard activity stays in front";; esac
sh_ "cmd statusbar add-tile $PKG/.ClipTileService"; sleep 1
sh_ "cmd statusbar click-tile $PKG/.ClipTileService"; sleep 4
shot 12-tile; check_log "clipboard"

say "music on the phone itself: YouTube Music's page in the background, without a PC"
MCMD() { sh_ "am start-foreground-service -n $PKG/.MusicService -a cmd --es j '$1'" >/dev/null; }
MLOG() { adb logcat -d -s oxide-music:I </dev/null | tr -d '\r' | grep -v "^-"; }
adb logcat -c </dev/null
MCMD '{"do":"list","key":"search","arg":"queen","arg2":"songs"}'
for _ in $(seq 1 30); do sleep 3; MLOG | grep -qE "list search|no search|page=consent" && break; done
MCMD '{"do":"play","items":[{"kind":"song","id":"fJ9rUzIMcZQ","title":"Bohemian Rhapsody","sub":"Queen"},{"kind":"song","id":"HgzGwKwLmgM","title":"Do Not Stop Me Now","sub":"Queen"}]}'
for _ in $(seq 1 20); do sleep 3; MLOG | grep -qE "playing=true|ad=true|cannot play" && break; done
MLOG | tail -25 | cut -c1-200
MLOG | grep -q "loaded music.youtube.com" || bad "YouTube Music's page did not load"
MLOG | grep -q "page=ready" || bad "the player in the page was not found"
MLOG | grep -q "list search" || bad "the search gave no list"
MLOG | grep -q "playing=true" || echo "NOTE: YouTube itself played nothing here (it does not trust a data centre without a sign-in), see the log above"
say "the player itself, with a stand-in for YouTube's page: it goes on without the app, to the next song, and the lock screen steers it"
(cd "$(dirname "$0")/testpage" && exec python3 -m http.server 8099 >/dev/null 2>&1) & WEB=$!
adb reverse tcp:8099 tcp:8099 >/dev/null; adb logcat -c </dev/null
state_() { sh_ dumpsys media_session | grep -A25 "package=$PKG" | grep -m1 -oE "state=(PLAYING|PAUSED|BUFFERING|[A-Z]+)\(?[0-9]*"; }
song_() { sh_ dumpsys media_session | grep -A30 "package=$PKG" | grep -m1 "description="; }
MCMD '{"do":"stop"}'; sleep 2; MCMD '{"do":"test_page","url":"http://localhost:8099/"}'; sleep 6
MCMD '{"do":"endless","on":false}'
MCMD '{"do":"play","items":[{"kind":"song","id":"aaaaaaaaaaa","title":"First song","sub":"Test"},{"kind":"song","id":"bbbbbbbbbbb","title":"Second song","sub":"Test"}]}'
open_app; sh_ "am start -W -n $PKG/.OxideActivity -a dev.oxide.remote.MUSIC" >/dev/null; sleep 4; shot 13-playing; echo "$(state_) $(song_)"
MLOG | grep -q "playing=true" || bad "the player page does not play"
close_app
[ -n "$(sh_ pidof $PKG:music)" ] || bad "the music ended with the app"
echo "after closing the app: $(state_) $(song_)"
song_ | grep -q "Second song" || bad "it did not go on to the next song with the app closed"
MCMD '{"do":"jump","index":0}'; sleep 3; sh_ input keyevent KEYCODE_MEDIA_PAUSE; sleep 3; echo "pause key: $(state_)"; state_ | grep -q PAUSED || bad "the pause key does not pause"
sh_ input keyevent KEYCODE_MEDIA_PLAY; sleep 3; echo "play key: $(state_)"; state_ | grep -q PLAYING || bad "the play key does not play"
sh_ input keyevent KEYCODE_MEDIA_NEXT; sleep 3; song_ | grep -q "Second song" || bad "the next key does not skip"
sh_ input keyevent KEYCODE_SLEEP; sleep 5; state_ | grep -q PLAYING || bad "it stops when the screen goes off"
sh_ input keyevent KEYCODE_WAKEUP; sleep 2; shot 13-lock-screen; sh_ wm dismiss-keyguard; sleep 2
sh_ cmd statusbar expand-notifications; sleep 3; shot 13-notification; sh_ cmd statusbar collapse; sleep 1
MLOG | tail -20 | cut -c1-160; kill $WEB 2>/dev/null
open_app; sh_ "am start -W -n $PKG/.OxideActivity -a dev.oxide.remote.MUSIC" >/dev/null; sleep 12; shot 14-music; check_open "music page"
sh_ "am start -W -n $PKG/.MusicLoginActivity" >/dev/null; sleep 12; shot 15-music-login; sh_ input keyevent KEYCODE_BACK; sleep 2
MCMD '{"do":"stop"}'; check_log "music"
[ $FAIL = 0 ] && say "all good" || { say "log"; adb logcat -d -b system,main,events </dev/null | tr -d '\r' | grep -E "$PKG|am_(kill|proc|crash|anr|relaunch|destroy|finish)|wm_(relaunch|destroy|finish)" | grep -v "chatty" | tail -40 | cut -c1-220; }
exit $FAIL
