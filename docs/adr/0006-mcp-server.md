# 0006. MCP server inside the application binary

- Status: accepted
- Date: 2026-12-31

## Context

PLAN.md, It. 13, asks for an MCP server over stdio, built on the official
[`rmcp`](https://github.com/modelcontextprotocol/rust-sdk) SDK (Apache-2.0), so
that an AI agent can drive the modeling engine. It needs a way to be launched
by an MCP client, and limits on what it may do to the files of the user.

## Considered options

Launch:

- `neoloop --mcp`, a mode of the application binary.
- A separate `neoloop-mcp` binary: smaller, without the interface libraries,
  but a second executable to build for both macOS architectures, to add to the
  three packages and to keep at the same version.

Files:

- Never overwrite a file the server has not read or written itself.
- An `overwrite` argument: an agent can set it on its own, so it protects
  little.

## Decision

`neoloop --mcp`. The server lives in `crates/mcp`, which depends only on `core`,
`layout`, `transform` and `sqlgen`; `crates/gui` only dispatches to it before any window
is created. Installing NeoLoop installs the server, and the packaging is
unchanged.

- The server holds one model in memory, starting empty. Every change goes
  through `Editor`, and a refusal is returned as a tool error. A tool that
  changes several things changes all of them or none. `Command` is now `Send`.
- Tools designate objects by name, which the Merise rules keep unique.
- Paths are absolute and end with `.neoloop.json` or `.sql`, links included.
- An existing file is replaced only if the server opened or wrote it and its
  content is still what the server last saw. There is no way to force it.

## Consequences

- The server needs the same system libraries as the interface, although it
  opens no window.
- A Windows release build has no console: the server works when a client gives
  it pipes, as MCP clients do, not when typed in a terminal. The release
  workflow checks that the installed binary answers.
- The server and the window do not share a model. They exchange it through
  `.neoloop.json` files.
- An agent cannot replace a file from an earlier session without opening it
  first; a `.sql` file from an earlier session has to be exported elsewhere or
  removed by the user.
