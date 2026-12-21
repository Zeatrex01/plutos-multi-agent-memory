#!/bin/sh
set -eu
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  *) echo 'Unsupported architecture. Build with cargo install --locked --path lite.' >&2; exit 1 ;;
esac
url=https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/download/rust-v1.0.0
name=plutos-$platform.tar.gz
temp=$(mktemp -d)
dest="$HOME/.local/share/plutos/rust-v1.0.0"
curl -fsSL "$url/$name" -o "$temp/$name"
curl -fsSL "$url/SHA256SUMS" -o "$temp/SHA256SUMS"
(
 cd "$temp"
 awk -v file="$name" '$2 == file {print}' SHA256SUMS > expected
 test -s expected
 if command -v sha256sum >/dev/null; then sha256sum -c expected; else shasum -a 256 -c expected; fi
 mkdir verified
 tar -xzf "$name" -C verified
)
if [ ! -e "$dest" ]; then
 mkdir -p "$HOME/.local/share/plutos"
 cp -R "$temp/verified" "$dest"
fi
cmp "$dest/plutos" "$temp/verified/plutos"
"$dest/plutos" init
echo "Installed in $dest. Add this directory to PATH for future shells if desired."
