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

## Remaining gaps

- **Dependencies** — CI does not check advisories or review dependency changes.
- **Licenses** — CI does not check dependency licenses for compatibility.
- **Secrets** — CI does not scan for credentials. GitHub secret scanning and
  push protection settings are unverified.
- **Branch protection** — Repository rules are unverified. After a successful
  hosted run, confirm the check names and require both `Rust (ubuntu-latest)`
  and `Rust (macos-latest)` on `dev` and `main` to block merges on failure.
