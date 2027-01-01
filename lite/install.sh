#!/bin/sh
# Installs or updates Plutos for this user. The program always lives at ~/.local/share/plutos/bin/plutos,
# so PATH, MCP settings and hooks keep working after an update. No administrator rights; no change to your
# shell or agent settings. PLUTOS_VERSION=1.0.1 installs that release instead of this one.
set -eu
version=1.3.1
# This release ships Windows and Linux binaries. Keep macOS on its last published build.
if [ "$(uname -s)" = Darwin ] && [ -z "${PLUTOS_DOWNLOAD:-}" ]; then version=1.3.0; fi
version=${PLUTOS_VERSION:-$version}
case "$version" in '' | *[!0-9.]*) echo "PLUTOS_VERSION takes a version such as 1.1.0" >&2; exit 1 ;; esac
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
home="$HOME/.local/share/plutos"
dest="$home/bin"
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
if [ "$("$temp/verified/plutos" --version)" != "plutos $version" ]; then
  echo "The download is not Plutos $version" >&2
  exit 1
fi
mkdir -p "$dest"
if [ -f "$dest/plutos" ] && cmp -s "$dest/plutos" "$temp/verified/plutos"; then
  echo "Already installed: $dest/plutos (plutos $version)"
else
  before=$("$dest/plutos" --version 2>/dev/null || true)
  # The other files of the package first, the program last and in one step: a session that is running
  # the old program keeps it until it ends, and every new start gets the new one.
  for item in "$temp/verified"/*; do
    case "${item##*/}" in plutos) continue ;; esac
    rm -rf "$dest/${item##*/}"
    cp -R "$item" "$dest/"
  done
  cp "$temp/verified/plutos" "$dest/.plutos.new"
  chmod 755 "$dest/.plutos.new"
  mv -f "$dest/.plutos.new" "$dest/plutos"
  if [ -n "$before" ]; then
    echo "Updated: $dest/plutos ($before -> plutos $version)"
  else
    echo "Installed: $dest/plutos (plutos $version)"
  fi
fi
mkdir -p "$HOME/.local/bin"
if [ -L "$HOME/.local/bin/plutos" ] || [ ! -e "$HOME/.local/bin/plutos" ]; then
  ln -sfn "$dest/plutos" "$HOME/.local/bin/plutos"
fi
# Words of another language, for example PLUTOS_LANG=tr. They sit one folder above the program.
if [ -n "${PLUTOS_LANG:-}" ]; then
  words=words-$PLUTOS_LANG.txt
  curl -fsSL "$url/$words" -o "$temp/$words"
  (
    cd "$temp"
    awk -v file="$words" '$2 == file {print}' SHA256SUMS > expected
    test -s expected || { echo "SHA256SUMS does not list $words" >&2; exit 1; }
    if command -v sha256sum >/dev/null; then sha256sum -c expected; else shasum -a 256 -c expected; fi
  ) >&2
  cp "$temp/$words" "$home/$words"
  echo "Added: $home/$words"
fi
# Releases before 1.1 lived in a folder per version. Such a folder is removed once nothing names it:
# PATH, the agent settings of this user and those of the folder this runs in are searched for its name.
named() {
  case ":$PATH:" in *"/plutos/$1:"* | *"/plutos/$1/:"*) echo "  PATH" ;; esac
  for file in "$HOME/.claude.json" "$HOME/.claude/settings.json" "$HOME/.claude/settings.local.json" \
    "$HOME/.codex/config.toml" "$HOME/.codex/hooks.json" "$HOME/.cursor/mcp.json" "$HOME/.gemini/settings.json" \
    .mcp.json .claude/settings.json .claude/settings.local.json .codex/config.toml .codex/hooks.json \
    .cursor/mcp.json .gemini/settings.json; do
    if [ -f "$file" ] && grep -q "plutos[\\\\/][\\\\/]*$1[\\\\/]" "$file" 2>/dev/null; then echo "  $file"; fi
  done
}
for old in "$home"/v[0-9]*; do
  [ -f "$old/plutos" ] || continue
  users=$(named "${old##*/}")
  if [ -n "$users" ]; then
    echo "Kept the old version folder $old, because these still name it:"
    echo "$users"
    echo "Put $dest/plutos there instead, then run this again."
  else
    rm -rf "$old"
    echo "Removed the old version folder $old (nothing found that names it)."
  fi
done
case ":$PATH:" in
  *":$HOME/.local/bin:"*) echo "Next, in your project folder: plutos init" ;;
  *)
    echo "Next, in your project folder: $dest/plutos init"
    echo "To type plutos alone, add this line to your shell profile: export PATH=\"\$HOME/.local/bin:\$PATH\""
    ;;
esac
