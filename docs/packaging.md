# Internal preview packaging

**Unsigned internal artifact only. Do not distribute.** The script uses Cargo's
release profile for optimization. It provides no publisher signature,
notarization or publication step. A macOS linker may add an ad hoc signature.
That does not establish a publisher identity.

## Before running a preview

v0.1.0 is the version in `Cargo.toml`. It does not indicate a published
release. The internal build is unsigned and has not been notarized by Apple.
macOS may warn that it cannot verify the developer or check the executable
for malicious software, or it may block launch. Stop if you see a warning.
Do not override Gatekeeper, remove quarantine or disable security checks.

As an alternative, review the source at a trusted revision and follow the
[local build prerequisites](quickstart.md). With locked dependencies cached,
run `cargo build --locked --offline --bin sencias` from the checkout and
use `target/debug/sencias --help`. If the source itself is in doubt, stop
until you have a known-good revision.

## Build locally

Use a clean checkout of the reviewed commit. Compare the full HEAD ID with the
intended revision before starting. Use native Rust (1.94 or newer), a C
compiler for bundled SQLite, cached dependencies for the locked build, Git,
Bash, Python 3.9+ (standard library), tar with gzip, and either sha256sum or shasum. From the repository root
the intended invocation is

```sh
git rev-parse HEAD
./scripts/package-preview.sh
```

The script rejects staged and unstaged tracked changes. It snapshots the
resolved commit with Git, excluding untracked files, and builds offline with
`--release --locked` in a temporary directory. It reads the version from
`sencias --version` and runs the packaged executable with `--help`. Neither
smoke check needs a store.

Look under `target/preview/` for a new directory named
`sencias-<version>-<target>-<full-commit>-unsigned-internal`. It contains a
matching tar.gz, .sha256 sidecar and VERIFY.txt. An existing directory blocks output.
The archive includes the executable, LICENSE, README.md, the root documents
linked from the README, the docs tree and PREVIEW.txt with revision and target.
THIRD-PARTY.txt lists the native target's locked Cargo dependencies, including
build tools, with their MIT or Zlib texts and applicable Unicode terms.
Review changes to license expressions and filenames when updating dependencies.
Use a native toolchain with `bin/rustc` and `share/doc/rust/COPYRIGHT-library.html`
in its sysroot and no compiler wrappers or overrides. Packaging copies the
notices and records the compiler in RUSTC.txt. SQLITE.txt identifies the bundled
SQLite core separately from its Rust bindings. On upgrades, review the
amalgamation in libsqlite3-sys and update the expected source ID and version;
packaging stops if that ID is absent from the executable. These checks do
not establish distribution clearance. Review the final binary and notices.
The commit identifies the source. Compiler, SDK and system library versions
can still vary.

## Check an internal build

Before extraction, follow VERIFY.txt beside the archive. Require the filename
and full SHA-256 to match values obtained independently from the maintainer.
For an additional corruption check, run `shasum -a 256 -c ./*.sha256` on macOS or
`sha256sum -c ./*.sha256` on Linux. Require success before extracting into
an empty directory. Check the recorded commit and target, then run the
extracted executable with `--version` and `--help` on the intended host.
Compare the version with the reviewed manifest. For a negative control,
copy both files to a scratch directory, append a byte to the archive copy
and repeat the checksum check there. Require a mismatch and a nonzero exit.
Never execute the modified copy. A matching adjacent checksum detects
corruption but cannot authenticate the publisher.

## Withdraw a faulty preview

1. If a checksum fails, the build identity is wrong or a defect puts data
   at risk, stop using the build and pause affected clients. Record the
   version, full commit, target, archive name and expected and observed
   SHA-256 digests. Keep suspect files isolated.
2. Maintainers should mark the build withdrawn wherever it was offered,
   disable access to the affected archive and checksum, and notify recipients
   which build to stop using and how to recover. Keep the notice visible.
   For suspected vulnerabilities, withhold technical details and follow
   the [security policy](../SECURITY.md) in the source checkout.
3. Use a known-good, schema-compatible build from reviewed source. Preserve
   the original store and any SQLite journals, WAL and shared memory files
   together. If data may be damaged,
   [restore a trusted standalone backup](quickstart.md#move-or-recover-a-store)
   to a fresh explicit `--store` path without running `init`. Run `doctor`,
   which checks integrity without repairing the store. Compare the store
   ID and sample records before reconnecting clients to the verified copy.
   A binary rollback cannot undo writes. Markdown cannot
   restore a store, and changes after the snapshot may be missing.
4. Never silently replace an archive or checksum or move a tag. Give a
   corrected build a new version and immutable artifact names, rerun the
   checks and link the new identifiers and checksums from the withdrawal
   notice. Keep internal builds private.

## Coverage and distribution gates

The script selects one Rust target per host. These are intended build paths.
No target is certified by this document.

| Host | Rust target | Evidence still needed |
| --- | --- | --- |
| macOS arm64 | aarch64-apple-darwin | Native build and extracted smoke on Apple silicon |
| macOS x86_64 | x86_64-apple-darwin | Native build and extracted smoke on Intel |
| Linux arm64 | aarch64-unknown-linux-gnu | Native build and extracted smoke on glibc arm64 |
| Linux x86_64 | x86_64-unknown-linux-gnu | Native build and extracted smoke on glibc x86_64 |

Record the OS, architecture, toolchain and results for each tested commit.
Translation or emulation does not prove native coverage. Minimum macOS and
glibc versions remain unverified. Cross builds, musl and universal binaries
are outside this script.

Keep internal builds private. For the unsigned, unnotarized v0.1.0 preview,
require source and license review, protected release jobs, final archive
SHA-256 checks and rejection of modified copies. Verify `init`, `doctor` and
MCP recall without Rust on a clean host for each advertised target. Require
explicit maintainer approval of the exact final bytes before publication.

### Future signed releases only (#26)

Publisher signing and notarization are deferred beyond v0.1.0. For a signed
release, approve signing identities and credential handling first.

- On macOS, sign the executable with the approved Developer ID Application
  identity, hardened runtime and secure timestamp. Verify the signature and
  expected Team ID. Submit a supported distribution container for Apple
  notarization, require acceptance and review the log. Staple and validate
  the ticket on a supported container such as a DMG. A tar.gz cannot carry
  a stapled ticket. Verify Gatekeeper acceptance on a clean Mac with the
  downloaded artifact under quarantine.
- For Linux, sign the final checksums with the approved release key.
  Verify the signature against an independently trusted key fingerprint
  before checking the archive digest.
- Compute checksums after all signing and stapling. Verify the final bytes
  and repeat the extracted smoke checks. Require signature verification to
  reject a tampered signed payload and the identity check to reject an
  unapproved signer. Stop if any negative control passes verification.
