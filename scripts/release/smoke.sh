#!/bin/bash
# Clean, isolated install without development tools on the server PATH.
set -euo pipefail
archive=$1
sha=$2
version=$(node scripts/release/metadata.mjs version)
work=$(mktemp -d)
pid=
cleanup() {
  if [[ -n $pid ]]; then kill -TERM "$pid" 2>/dev/null || true; wait "$pid" || true; fi
  rm -rf "$work"
}
trap cleanup EXIT
tar -xzf "$archive" -C "$work"
cd "$work"
app="$PWD/$(basename "$archive" .tar.gz)"
export HOME="$PWD/fresh home"
mkdir "$HOME"
state="$HOME/Library/Application Support/StackLens"
test "$("$app/stacklens" --version)" = "StackLens $version $(uname -m) $sha"
mkdir "brew prefix"
ln -s "$app/stacklens" "brew prefix/absolute"
ln -s absolute "brew prefix/stacklens"
linked="$PWD/brew prefix/stacklens"
test "$("$linked" --version)" = "$("$app/stacklens" --version)"
sw_vers
"$app/stacklens" --version
codesign --verify --strict "$app/bin/server"
for attempt in 1 2; do
  launcher="$app/stacklens"
  if [[ $attempt == 2 ]]; then launcher="$linked"; fi
  env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin "$launcher" >server.log 2>&1 &
  pid=$!
  for i in {1..100}; do
    kill -0 "$pid" 2>/dev/null || { cat server.log; exit 1; }
    if curl -q --noproxy '*' -fs http://127.0.0.1:8000/ -o index.html; then break; fi
    sleep .1
  done
  grep -q 'Dashboard' index.html
  test "$(stat -f %Lp "$state")" = 700
  test "$(stat -f %Lp "$state/.env")" = 600
  test "$(stat -f %Lp "$state/storage/stacklens.sqlite")" = 600
  if [[ $attempt == 1 ]]; then
    cp "$state/.env" first
    if env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin "$linked" >duplicate.log 2>&1; then
      echo 'Expected concurrent launch to fail' >&2
      exit 1
    fi
    grep -q 'Another instance' duplicate.log
    curl -q --noproxy '*' -fs http://127.0.0.1:8000/ -o /dev/null
  else
    cmp first "$state/.env"
  fi
  kill -TERM "$pid"
  wait "$pid" || test "$?" = 143
  pid=
done
echo 'Startup and key persistence passed'
