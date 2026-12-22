#!/bin/sh
# Build in release mode and install:
#   binaries      -> ~/.local/bin
#   shells        -> ~/.local/share/oxide/shells (bundled) and ~/.config/oxide/shells (yours, never overwritten)
set -e
cd "$(dirname "$0")/.."
cargo build --release
# Oxide Remote as a window: connect this PC to other PCs (it is the phone app, built for the desktop; a separate crate)
cargo build --profile fast --manifest-path phone/Cargo.toml --bin oxide-remote-desktop --target-dir "${CARGO_TARGET_DIR:-target}/remote-desktop"
T="${CARGO_TARGET_DIR:-target}/release"
mkdir -p "$HOME/.local/share/oxide/wallpapers" "$HOME/.local/bin" "$HOME/.local/share/oxide/shells" "$HOME/.config/oxide/shells"
# which commit this is, for `oxide-ctl update` ("-dirty": local changes, never replaced by an update); written only
# after the previous install is backed up below, so the backup keeps the old stamp
V=""
if V=$(git rev-parse HEAD 2>/dev/null); then
  git diff --quiet HEAD -- 2>/dev/null || V="$V-dirty"
fi
# keep what is installed now, so `oxide-rollback` can put it back
PREV="$HOME/.local/share/oxide/previous"
if [ -x "$HOME/.local/bin/oxide" ]; then
  rm -rf "$PREV"; mkdir -p "$PREV/bin"
  for f in oxide oxide-ctl oxide-settings oxide-ai oxide-remoted oxide-remote-desktop; do
    [ -f "$HOME/.local/bin/$f" ] && cp "$HOME/.local/bin/$f" "$PREV/bin/"
  done
  [ -f "$HOME/.local/share/oxide/version" ] && cp "$HOME/.local/share/oxide/version" "$PREV/version"
  [ -d "$HOME/.local/share/oxide/shells/oxide" ] && cp -r "$HOME/.local/share/oxide/shells/oxide" "$PREV/shell"
  [ -d "$HOME/.local/share/oxide/qml/Oxide" ] && cp -r "$HOME/.local/share/oxide/qml/Oxide" "$PREV/qml-Oxide"
fi
[ -n "$V" ] && echo "$V" > "$HOME/.local/share/oxide/version"
install -m755 "$T/oxide" "$T/oxide-ctl" "$T/oxide-settings" "$T/oxide-ai" "$T/oxide-remoted" contrib/oxide-session contrib/oxide-rollback "$HOME/.local/bin/"
install -m755 "${CARGO_TARGET_DIR:-target}/remote-desktop/fast/oxide-remote-desktop" "$HOME/.local/bin/"
rm -rf "$HOME/.local/share/oxide/shells/oxide"
cp -r contrib/shells/oxide "$HOME/.local/share/oxide/shells/oxide"
# Oxide's own QML module (`import Oxide`)
rm -rf "$HOME/.local/share/oxide/qml/Oxide"; mkdir -p "$HOME/.local/share/oxide/qml"
cp -r contrib/qml/Oxide "$HOME/.local/share/oxide/qml/Oxide"
cp -r contrib/wallpapers/. "$HOME/.local/share/oxide/wallpapers/"
# the settings app shows up in app launchers like any other app
install -Dm644 contrib/oxide-settings.desktop "$HOME/.local/share/applications/oxide-settings.desktop"
install -Dm644 contrib/oxide-remote.desktop "$HOME/.local/share/applications/oxide-remote.desktop"
install -Dm644 contrib/branding/oxide-logo.svg "$HOME/.local/share/icons/hicolor/scalable/apps/oxide-settings.svg"
# first install: give the user an editable copy; later runs leave their copy alone
[ -d "$HOME/.config/oxide/shells/oxide" ] || cp -r contrib/shells/oxide "$HOME/.config/oxide/shells/oxide"
echo "Installed to ~/.local/bin (make sure it is in PATH)."
echo "The default shell is copied to ~/.config/oxide/shells/oxide and refreshed automatically when it changes"
echo "(the old copy is kept in ~/.config/oxide/shell-backups). To refresh it by hand:"
echo "    rm -rf ~/.config/oxide/shells/oxide && cp -r ~/.local/share/oxide/shells/oxide ~/.config/oxide/shells/oxide"
echo "To get a login-manager entry:  sudo install -Dm644 contrib/oxide.desktop /usr/share/wayland-sessions/oxide.desktop"
mkdir -p "$HOME/.local/share/oxide/accounts"; cp contrib/oxide-accounts contrib/dev.oxide.accounts.policy "$HOME/.local/share/oxide/accounts/"
echo "For Settings > Accounts (accounts for friends), once, as root (the helper must live where only root can change it):"
echo "    sudo install -Dm755 ~/.local/share/oxide/accounts/oxide-accounts /usr/local/libexec/oxide-accounts && sudo install -Dm644 ~/.local/share/oxide/accounts/dev.oxide.accounts.policy /usr/share/polkit-1/actions/dev.oxide.accounts.policy"
echo "Or from a TTY just run:        oxide-session"
