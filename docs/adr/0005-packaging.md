# 0005. Packaging with cargo-packager, unsigned

- Status: accepted
- Date: 2026-12-31

## Context

Release 0.1 needs a download for macOS, Windows and Linux. There is no code
signing certificate. NeoLoop is one binary with its interface compiled in.

## Considered options

- [cargo-packager](https://github.com/crabnebula-dev/cargo-packager)
  (MIT or Apache-2.0): DMG, NSIS installer and Debian package from one section
  of `Cargo.toml`.
- cargo-dist: generates its own workflow, aimed at command line tools.
- cargo-bundle, cargo-deb, cargo-wix: one tool per system, or incomplete.
- Plain archives built by shell scripts: the least tooling, but no application
  bundle, installer or menu entry without writing them by hand.

## Decision

cargo-packager, at a fixed version, run by `.github/workflows/release.yml`.

| System | Download |
|--------|----------|
| macOS 11+ | Universal `.dmg`, ad-hoc signed |
| Windows 10+ x64 | NSIS installer for the current user, C runtime linked statically |
| Linux x86_64 | `.deb`, and a `.tar.gz` of the binary |

Linux is built on Ubuntu 22.04, which fixes the oldest supported glibc.

Each download carries `LICENSE` and the third-party notices, written by
[cargo-about](https://github.com/EmbarkStudios/cargo-about) (MIT or
Apache-2.0) at a fixed version. `scripts/third_party_notices.py` adds what it
does not collect: the other licence and notice files of the crates, and those
of the Rust standard library. No installer page asks to accept them.

A `v*` tag creates a draft release. Publishing it stays a manual step. The
workflow can write to the repository only in the job that creates the draft.

## Consequences

- macOS and Windows warn at first launch. The README explains how to go on.
  Removing the warnings needs paid certificates, and a new decision.
- The ad-hoc signature is not an identity: it only lets Apple Silicon run a
  downloaded bundle.
- No AppImage: building one downloads tools that are not pinned.
- No automatic update, no file association and no application icon yet.
- On Windows, cargo-packager downloads NSIS while packaging.
