#!/usr/bin/env bash
set -euo pipefail
umask 077

cd "$(dirname "$0")/.."
commit=$(git rev-parse --verify HEAD)
if ! git diff --quiet "$commit" -- || ! git diff --cached --quiet "$commit" --; then
    echo "Commit or set aside tracked changes before packaging." >&2
    exit 1
fi

case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    Linux-aarch64|Linux-arm64) target=aarch64-unknown-linux-gnu ;;
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    *) echo "Unsupported preview host" >&2; exit 1 ;;
esac
host=$(rustc -vV | awk '/^host:/ {print $2}')
if [[ "$host" != "$target" ]]; then
    echo "Expected native Rust host $target, found $host" >&2
    exit 1
fi

out="$PWD/target/preview"
mkdir -p "$out"
work=$(mktemp -d "$out/.build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

mkdir "$work/source"
git archive "$commit" | tar -xf - -C "$work/source"
cd "$work/source"
cargo build --release --locked --offline --bin sencias --target "$target" --target-dir "$work/build"

bin="$work/build/$target/release/sencias"
version=$("$bin" --version)
[[ "$version" =~ ^sencias\ ([0-9A-Za-z.+-]+)$ ]] || exit 1
name="sencias-${BASH_REMATCH[1]}-$target-$commit-unsigned-internal"
mkdir "$work/$name"
cp "$bin" LICENSE README.md "$work/$name/"
cp -R docs "$work/$name/"
cd "$work"
printf 'Unsigned internal preview only. Do not distribute.\nCommit: %s\nTarget: %s\n' \
    "$commit" "$target" > "$name/PREVIEW.txt"
"$name/sencias" --help >/dev/null

archive="$name.tar.gz"
COPYFILE_DISABLE=1 tar -czf "$archive" "$name"
if command -v sha256sum >/dev/null; then
    sha256sum "$archive" > "$archive.sha256"
else
    shasum -a 256 "$archive" > "$archive.sha256"
fi

# Reserve both output names together. Never reuse an existing directory.
mkdir "$out/$name"
mv "$archive" "$archive.sha256" "$out/$name/"
echo "Unsigned internal preview only. Do not distribute. $out/$name/$archive"
