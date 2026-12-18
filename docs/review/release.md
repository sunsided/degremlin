---
title: Crates and releases
applyTo: "**/Cargo.toml,release-plz.toml,.github/workflows/release-plz.yml,.github/workflows/publish-*.yml,CHANGELOG.md,bindings/wasm/npm/**"
summary: Crate metadata, shared workspace version, deny policy, release-plz, trusted publishing to crates.io and npm.
---

# Crates and releases

- Versions use SemVer 2.0, as Cargo interprets it. Pre-releases (`-rc.1`) are permitted.
  Build metadata (`+...`) is not permitted.
- release-plz release PRs manage the version and `CHANGELOG.md`. In feature PRs, do not bump
  versions or edit generated changelog entries by hand.
- `degremlin` is the only crate on crates.io. `degremlin-wasm` has `publish = false`. Both
  take `version` from `[workspace.package]` by design: the npm package
  `@sunsided/degremlin` follows each crates.io release. Keep this shared version.
- `degremlin` has `description`, `license`, `repository`, `homepage`, `readme`, `keywords`
  (5 or fewer), `categories` (valid crates.io slugs) and `rust-version`.
- New dependencies must pass `cargo deny check`. They must have allowed licenses and no
  advisories. They must not come from git or from an unknown registry. A new dependency of
  `degremlin` must also build for `wasm32-unknown-unknown` (`wasm.yml`).
- `rust-version` is a signal, not a contract. You can raise it if this helps a dependency or
  a feature. A raise needs a minor release and a changelog note. Never raise it in a patch
  release.
- release-plz runs in git-only mode. It creates the `vX.Y.Z` tag and the GitHub Release.
  `publish-crates-io.yml` publishes from the tag in the `crates-io` environment with trusted
  publishing (`id-token: write`, no `CARGO_REGISTRY_TOKEN`). `publish-npm.yml` publishes on
  the GitHub Release: to npmjs.com in the `npm` environment (trusted publishing,
  provenance) and to GitHub Packages in the `github-packages` environment. Keep these
  workflow and environment names; the registries name them.
- The imperative verb in each commit subject sets the changelog group and the bump
  (`release-plz.toml`). In 0.x, an addition is a patch bump and a breaking change is a minor
  bump. A `custom_major_increment_regex` on a 0.x crate is a bug. It moves the crate to
  1.0.0. If a subject hides a feature behind "Update ...", the changelog puts it under
  Changed. Flag it.
