# Internal preview packaging

**Unsigned internal artifact only. Do not distribute.** The script uses Cargo's
release profile for optimization. It provides no publisher signature,
notarization or publication step. A macOS linker may add an ad hoc signature.
That does not establish a publisher identity.

## Build locally

Use a clean checkout of the reviewed commit. Compare the full HEAD ID with the
intended revision before starting. Use native Rust (1.94 or newer), a C
compiler for bundled SQLite, cached dependencies for the locked build, Git,
Bash, tar with gzip, and either sha256sum or shasum. From the repository root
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
matching tar.gz and .sha256 sidecar. An existing directory blocks output.
The archive contains one directory with the executable, LICENSE, README.md,
the committed docs tree and PREVIEW.txt with the revision and target.
The commit identifies the source. Compiler, SDK and system library versions
can still vary.

## Check an internal build

From the output directory, run `shasum -a 256 -c ./*.sha256` on macOS or
`sha256sum -c ./*.sha256` on Linux. Require success before extracting into
an empty directory. Check the recorded commit and target, then run the
extracted executable with `--version` and `--help` on the intended host.
Compare the version with the reviewed manifest. For a negative control,
copy both files to a scratch directory, append a byte to the archive copy
and repeat the checksum check there. Require a mismatch and a nonzero exit.
Never execute the modified copy. A matching adjacent checksum detects
corruption but cannot authenticate the publisher.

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

Keep distribution blocked until maintainers approve the source, target
coverage, license review, signing identities and credential handling.
A separate release process must satisfy these checks before publication.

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
