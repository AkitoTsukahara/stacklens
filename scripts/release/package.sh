#!/bin/bash
# Only copy explicit inputs into the distributable. Called by build.sh.
set -euo pipefail
binary=$1
commit=$2
out=$3
arch=$(uname -m)
case "$arch" in
  x86_64) target=x86_64-apple-darwin ;;
  arm64) target=aarch64-apple-darwin ;;
  *) exit 1 ;;
esac
version=$(node scripts/release/metadata.mjs version)
name="stacklens-$version-macos-$arch"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/$name"
mkdir -p "$app"/{bin,resources/views,public/build/assets,licenses}
printf 'StackLens %s %s %s\n' "$version" "$arch" "$commit" > "$app/VERSION"
install -m 755 scripts/release/stacklens "$app/"
install -m 755 "$binary" "$app/bin/server"
strip -x "$app/bin/server"
test "$(lipo -archs "$app/bin/server")" = "$arch"
codesign -s - --force --identifier dev.stacklens.server "$app/bin/server"
codesign --verify --strict "$app/bin/server"
otool -L "$app/bin/server" | awk 'NR>1 && $1 !~ /^\/(usr\/lib|System\/Library)\// {print; exit 1}'
cp web/resources/views/app.html "$app/resources/views/"
cp web/public/build/manifest.json "$app/public/build/"
cp web/public/build/assets/*.js web/public/build/assets/*.css "$app/public/build/assets/"
cp LICENSE README.md README.ja.md "$app/"
node scripts/release/notices.mjs "$app/licenses" "$target"
# Our binary releases use rustup with rust-docs. Other toolchains package docs separately.
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$app/licenses/RUST-LIBRARY.html"
if LC_ALL=C grep -aFrl -e "$HOME/" -e '/Users/' -e '/private/var/folders/' -e 'BEGIN PRIVATE KEY' "$app"; then
  echo 'Potential build path or credential in staged files' >&2
  exit 1
fi
export COPYFILE_DISABLE=1
tar --no-xattrs -czf "$out/$name.tar.gz" -C "$stage" "$name"
(cd "$out" && shasum -a 256 "$name.tar.gz")
