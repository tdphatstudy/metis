#!/bin/sh
# Install what capture.mjs needs, without root. Safe to run again.
set -eu
cd "$(dirname "$0")"
npm ci --no-audit --no-fund 2>/dev/null || npm install --no-audit --no-fund
node node_modules/playwright-core/cli.js install chromium-headless-shell

libs="$HOME/.cache/metis-reference/lib"
if ! ldconfig -p | grep -q 'libasound\.so\.2' && [ ! -e "$libs/libasound.so.2" ]; then
    mkdir -p "$libs"
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    (cd "$work" && { apt-get download libasound2t64 || apt-get download libasound2; } && dpkg-deb -x ./*.deb root)
    cp -a "$work"/root/usr/lib/*/libasound.so.2* "$libs/"
fi
echo "Reference capture is ready."
