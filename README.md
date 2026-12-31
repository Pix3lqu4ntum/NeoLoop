# NeoLoop

Open-source, modern Merise data modeler (MCD/MLD/MPD) built in Rust + Slint. Lightweight, fast, cross-platform, with a built-in MCP server to drive modeling through AI agents. A free alternative to Looping.

> [!NOTE]
> in active development

## Running the application

```sh
cargo run -p gui
```

The GUI creates and edits entities and binary associations, saves them to `.neoloop.json` files and shows the logical model and the PostgreSQL script, which can be copied or exported. A script using geometric or geographic types needs PostGIS. On Linux, install the libraries listed in [CONTRIBUTING.md](CONTRIBUTING.md) first; the file dialogs also need an XDG desktop portal or `zenity`.
