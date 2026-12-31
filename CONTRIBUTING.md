# Contributing

Thanks for considering contributing to this project! This document covers
everything you need to get started.

## Project structure

This is a Cargo workspace split into several crates:

- `crates/core` — data model (entities, associations, cardinalities) and
  the undo/redo command engine. No GUI dependency.
- `crates/transform` — MCD → MLD → MPD transformation rules.
- `crates/sqlgen` — SQL generation per dialect.
- `crates/layout` — auto-layout algorithms.
- `crates/mcp` — MCP server exposing the engine to AI agents, started with `neoloop --mcp`.
- `crates/gui` — Slint user interface. Contains no business logic.

**Rule of thumb:** if you're touching `core`, `transform`, `sqlgen`, or
`layout`, your change should never depend on `gui`. This separation is
enforced by the compiler, not just convention — keep it that way.

## Getting started

1. Install Rust via [rustup](https://rustup.rs) (stable toolchain).
2. Fork and clone the repo.
3. Build everything: `cargo build --workspace`
4. Run the tests: `cargo test --workspace`

One test runs the exported SQL on a real PostgreSQL with PostGIS. It is skipped
unless `NEOLOOP_TEST_DATABASE_URL` is set. It works inside a transaction that
is rolled back.

```sh
docker run --rm -d --name neoloop-postgres -e POSTGRES_PASSWORD=postgres \
  -p 127.0.0.1:55432:5432 postgis/postgis:17-3.5
NEOLOOP_TEST_DATABASE_URL=postgres://postgres:postgres@localhost:55432/postgres \
  cargo test -p sqlgen --test execution
```

On Linux, Slint needs a few system libraries:

sudo apt-get install libxkbcommon-dev libxcb1-dev libx11-dev libgl1-mesa-dev libfontconfig-dev


## Before opening a pull request

- [ ] `cargo fmt --all` — code is formatted
- [ ] `cargo clippy --workspace -- -D warnings` — no lint warnings
- [ ] `cargo test --workspace` — all tests pass
- [ ] New behavior is covered by a test, especially for `core` and `transform`
      (Merise rules are the core value of this project — treat them with care)

## Commit convention

We follow [Conventional Commits](https://www.conventionalcommits.org/):

feat(core): add Entity and Attribute structs

fix(gui): correct association anchor recalculation

docs: update build instructions


## Developer Certificate of Origin (DCO)

We use a lightweight DCO instead of a CLA. Sign off each commit to certify
you have the right to submit your contribution:

git commit -s -m "your message"


## Good first issues

Look for issues labeled `good first issue` if you're new to the project.

## Releasing

1. Set the version in the root `Cargo.toml` and add its section to `CHANGELOG.md`.
2. Once merged, push the tag `vX.Y.Z`, which must match that version.
3. The release workflow creates a draft release with the downloads. Try them, then publish it.

The workflow also runs on pull requests that touch packaging or the GUI, and can
be started by hand, to build the downloads without releasing.

A new dependency under a licence missing from `about.toml` fails the package
build. To write the notices shipped in the downloads, before running
`cargo packager` by hand:

```sh
cargo install cargo-about --version 0.9.3 --locked --features cli
python3 scripts/third_party_notices.py
```

## License

This project is licensed under GPLv3. By submitting a contribution, you
agree it will be licensed under the same terms.
