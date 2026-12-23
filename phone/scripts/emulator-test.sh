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
sh_ "am start -W -a android.intent.action.VIEW -d 'oxide-pair:2?h=192.168.1.20:47820\&id=test\&s=ABCDEFGHIJKLMNOPQRSTUVWXYZ' $PKG" >/dev/null; sleep 4
shot 5-pair-link; check_open "pairing link"; check_log "pairing link"
[ $FAIL = 0 ] && say "all good"
exit $FAIL
