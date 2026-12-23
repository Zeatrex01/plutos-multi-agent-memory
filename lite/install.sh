#!/bin/sh
# Installs Plutos for this user. No administrator rights; no change to your shell or agent settings.
set -eu
version=1.1.0
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64 ;;
  Linux-aarch64 | Linux-arm64) platform=linux-arm64 ;;
  Darwin-arm64) platform=macos-arm64 ;;
  Darwin-x86_64) platform=macos-x64 ;;
  *) echo "No ready build for $(uname -s) $(uname -m). Build it: cargo install --locked --path lite" >&2; exit 1 ;;
esac
case "${PLUTOS_LANG:-}" in *[!a-z]*) echo "PLUTOS_LANG takes a language code such as tr" >&2; exit 1 ;; esac
url=${PLUTOS_DOWNLOAD:-https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/download/v$version}
name=plutos-$platform.tar.gz
dest="$HOME/.local/share/plutos/v$version"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
curl -fsSL "$url/$name" -o "$temp/$name"
curl -fsSL "$url/SHA256SUMS" -o "$temp/SHA256SUMS"
(
  cd "$temp"
  awk -v file="$name" '$2 == file {print}' SHA256SUMS > expected
  test -s expected || { echo "SHA256SUMS does not list $name" >&2; exit 1; }
  if command -v sha256sum >/dev/null; then sha256sum -c expected; else shasum -a 256 -c expected; fi
  mkdir verified
  tar -xzf "$name" -C verified
) >&2
"$temp/verified/plutos" --version >/dev/null
if [ ! -e "$dest" ]; then
  mkdir -p "$HOME/.local/share/plutos"
  cp -R "$temp/verified" "$dest"
elif ! cmp -s "$dest/plutos" "$temp/verified/plutos"; then
  echo "$dest holds a different build. Move that folder away and run this again." >&2
  exit 1
fi
mkdir -p "$HOME/.local/bin"
if [ -L "$HOME/.local/bin/plutos" ] || [ ! -e "$HOME/.local/bin/plutos" ]; then
  ln -sfn "$dest/plutos" "$HOME/.local/bin/plutos"
fi
echo "Installed: $dest/plutos"
# Words of another language, for example PLUTOS_LANG=tr. They sit beside the versions, so an update keeps them.
if [ -n "${PLUTOS_LANG:-}" ]; then
  words=words-$PLUTOS_LANG.txt
  curl -fsSL "$url/$words" -o "$temp/$words"
  (
    cd "$temp"
    awk -v file="$words" '$2 == file {print}' SHA256SUMS > expected
    test -s expected || { echo "SHA256SUMS does not list $words" >&2; exit 1; }
    if command -v sha256sum >/dev/null; then sha256sum -c expected; else shasum -a 256 -c expected; fi
  ) >&2
  cp "$temp/$words" "$HOME/.local/share/plutos/$words"
  echo "Added: $HOME/.local/share/plutos/$words"
fi
case ":$PATH:" in
  *":$HOME/.local/bin:"*) echo "Next, in your project folder: plutos init" ;;
  *) echo "Next, in your project folder: $dest/plutos init" ;;
esac
