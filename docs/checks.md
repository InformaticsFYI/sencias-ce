# Pull request checks

CI runs on pull requests targeting `dev` or `main`. Both Linux and macOS
check the proposed merge commit. The workflow grants only `contents: read`,
fetches the public repository anonymously, and uses no secrets or release steps.

No reviewed action SHAs were available locally. The workflow uses shell steps
only. Before adding a reusable action, review its source and pin the full
commit SHA. Hosted runner images and stable Rust can change over time.

## Run locally

Use rustup and a C compiler for bundled SQLite. From the repository root, run

```sh
rustup toolchain install stable --profile minimal --component rustfmt,clippy
cargo +stable fmt --all -- --check
cargo +stable build --locked
cargo +stable test --locked
cargo +stable clippy --locked --all-targets -- -D warnings
```

The locked commands fail if Cargo needs to change `Cargo.lock`. Formatting
does not resolve dependencies. CI tests stable Rust only, so it does not
separately verify the declared minimum Rust version of 1.94.

## Dependency and secret checks

A separate Ubuntu job checks the same merge commit. It downloads the Linux
x86-64 release archives from EmbarkStudios/cargo-deny (0.22.3) and
gitleaks/gitleaks (v8.30.1) into runner temporary storage. Both SHA-256
digests must match the workflow pins before extraction. Download, digest,
extraction and scanner errors fail the job. Review upstream releases and
verify digests independently when updating pins. A matching digest alone
does not establish provenance.

With those versions on PATH, run the following from a clean checkout of
the proposed merge tree before building. Cargo and access to the RustSec
advisory database are needed for the dependency check.

```sh
gitleaks dir --redact=100 .
cargo-deny --locked check advisories licenses
```

Gitleaks scans files in the directory with redacted findings. Findings
fail the job. The scan excludes Git history and can miss secrets. Review
changes for sensitive data and inspect any scanner exclusions. Follow the
[security policy](../SECURITY.md) for suspected exposures.

cargo-deny checks the locked dependency graph against known advisories
and the [license allowlist](../deny.toml). Vulnerabilities and disallowed
licenses fail the job. Warnings alone do not. Advisory data can change
between runs. Review manifest and lockfile changes, warnings, license
obligations and any policy changes. The checks cannot establish dependency
safety or legal compatibility.

## Hosted controls

Hosted execution, branch rules, required reviews, GitHub secret scanning
and push protection are unverified. A failing job alone does not prevent
merges. After a hosted run, confirm the names and require
`Rust (ubuntu-latest)`, `Rust (macos-latest)` and
`Dependency and secret checks` on both `dev` and `main`. Every pull request
needs [independent review](../GOVERNANCE.md), including workflow changes.
