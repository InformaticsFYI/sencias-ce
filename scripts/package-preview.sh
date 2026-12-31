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
sysroot=$(rustc --print sysroot)
export RUSTC="$sysroot/bin/rustc"
notices="$sysroot/share/doc/rust/COPYRIGHT-library.html"
if [[ ! -f "$notices" || -L "$notices" || ! -s "$notices" ]]; then
    echo 'Missing Rust standard library notices; check the native toolchain.' >&2
    exit 1
fi
git archive "$commit" | tar -xf - -C "$work/source"
cd "$work/source"
cargo build --release --locked --offline --bin sencias --target "$target" --target-dir "$work/build"

bin="$work/build/$target/release/sencias"
version=$("$bin" --version)
[[ "$version" =~ ^sencias\ ([0-9A-Za-z.+-]+)$ ]] || exit 1
name="sencias-${BASH_REMATCH[1]}-$target-$commit-unsigned-internal"
mkdir "$work/$name"
cp "$bin" LICENSE README.md ROADMAP.md CHANGELOG.md CONTRIBUTING.md GOVERNANCE.md SECURITY.md deny.toml "$work/$name/"
cp -R docs "$work/$name/"
cp "$notices" "$work/$name/"
"$RUSTC" -Vv > "$work/$name/RUSTC.txt"
python3 -I - "$bin" > "$work/$name/SQLITE.txt" <<'PY'
import sys
from pathlib import Path

source = '2026-10-16 14:45:20 555e07ef33f69a0957d24d8e555b702464a131d6f1607f4c3c1e4551e8e6ca76'
if source.encode() not in Path(sys.argv[1]).read_bytes():
    sys.exit('Review bundled SQLite source before packaging')
print('SQLite 3.54.1 (public domain): https://sqlite.org/copyright.html')
print('SQLite source ID:', source)
PY
cargo metadata --format-version 1 --locked --offline --filter-platform "$target" |
    python3 -I scripts/notices.py > "$work/$name/THIRD-PARTY.txt"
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

cat > VERIFY.txt <<EOF
Unsigned internal preview. Not notarized. Do not distribute.
Before extraction, obtain the expected filename and SHA-256 independently
from the maintainer. Stop if unavailable or if the filename differs:
$archive

From this directory run one command:
  macOS: shasum -a 256 '$archive'
  Linux: sha256sum '$archive'
Stop on error or unless the full digest matches the independent value.
The adjacent checksum alone cannot establish publisher identity.
Only then extract into an empty directory, check PREVIEW.txt against the
expected commit and target, and follow README.md. Stop on any OS warning.
EOF

# Never reuse an existing directory.
mkdir "$out/$name"
mv "$archive" "$archive.sha256" VERIFY.txt "$out/$name/"
echo "Unsigned internal preview only. Do not distribute. $out/$name/$archive"
