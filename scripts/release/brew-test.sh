#!/bin/bash
# Use only in disposable Homebrew installations. Never touch an existing tap or formula.
set -euo pipefail
mode=$1
dist=$(cd "$2" && pwd -P)
sha=$3
version=$(node scripts/release/metadata.mjs version)
tap=akitotsukahara/stacklens
token=$tap/stacklens
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ANALYTICS=1 HOMEBREW_NO_INSTALL_CLEANUP=1
prefix=$(brew --prefix)
if [[ ${RUNNER_ENVIRONMENT:-} != github-hosted && "$prefix" != /Users/*/.stacklens-test.*/brew ]]; then
  echo 'Use a disposable Homebrew installation' >&2
  exit 1
fi
test ! -e "$prefix/bin/stacklens" && test ! -L "$prefix/bin/stacklens" || exit 1
test ! -e "$prefix/Cellar/stacklens"
test ! -d "$(brew --repo "$tap")"
work=$(mktemp -d)
pid=
trap 'if [[ -n "$pid" ]]; then kill "$pid" || true; fi; rm -rf "$work"' EXIT
mkdir -p "$work/home" "$work/tap/Formula"
node scripts/release/metadata.mjs formula "$dist/SHA256SUMS" > "$work/expected.rb"
if [[ "$mode" == candidate ]]; then
  # Use the same archive and digest before a public URL exists.
  sed "s|https://github.com/AkitoTsukahara/stacklens/releases/download/v$version|file://$dist|" \
    "$work/expected.rb" > "$work/tap/Formula/stacklens.rb"
  git init -q "$work/tap"
  git -C "$work/tap" add Formula
  git -C "$work/tap" -c user.name=Test -c user.email=test@example.org commit -qm Candidate
  brew tap "$tap" "file://$work/tap"
elif [[ "$mode" == published ]]; then
  brew tap "$tap"
  cmp "$work/expected.rb" "$(brew --repo "$tap")/Formula/stacklens.rb"
else
  exit 1
fi
if brew help trust >/dev/null 2>&1; then brew trust --formula "$token"; fi
brew install --formula "$token"
test -L "$prefix/bin/stacklens"
test "$(stacklens --version)" = "StackLens $version $(uname -m) $sha"
stacklens --version
state="$work/home/Library/Application Support/StackLens"
env -i HOME="$work/home" PATH="/usr/bin:/bin:/usr/sbin:/sbin" "$prefix/bin/stacklens" >"$work/log" 2>&1 &
pid=$!
for i in {1..300}; do
  kill -0 "$pid" || { cat "$work/log"; exit 1; }
  if curl -q --noproxy '*' -fs http://127.0.0.1:8000/ -o "$work/page"; then break; fi
  sleep .1
done
grep -q Dashboard "$work/page" || { cat "$work/log"; exit 1; }
kill -TERM "$pid"
wait "$pid" || test "$?" = 143
pid=
cp "$state/.env" "$work/key"
brew uninstall --formula "$token"
test ! -L "$prefix/bin/stacklens"
test -f "$state/storage/stacklens.sqlite"
cmp "$state/.env" "$work/key"
brew untap "$tap"
echo "PASS · Homebrew $mode, startup, uninstall and retained data"
