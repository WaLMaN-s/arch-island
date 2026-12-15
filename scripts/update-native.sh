#!/usr/bin/env bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$SCRIPT_DIR"

echo "⚡ [1/2] Compiling native GTK4 ARCH Island binary..."
cargo build --release --manifest-path native-gtk/Cargo.toml

echo "⚡ [2/2] Installing to ~/.local/bin/arch-island & restarting..."
killall -9 arch-island 2>/dev/null || true
while pgrep -x arch-island >/dev/null; do sleep 0.1; done
rm -f /tmp/arch-island.lock

cp -f "$SCRIPT_DIR/native-gtk/target/release/arch-island" "$HOME/.local/bin/arch-island"
chmod +x "$HOME/.local/bin/arch-island"

DISPLAY="${DISPLAY:-:0}" i3-msg exec "$HOME/.local/bin/arch-island"

echo "✓ Native GTK4 ARCH Island updated and restarted!"
