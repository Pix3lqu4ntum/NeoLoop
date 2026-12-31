# NeoLoop

Open-source, modern Merise data modeler (MCD/MLD/MPD) built in Rust + Slint. Lightweight, fast, cross-platform, with a built-in MCP server to drive modeling through AI agents. A free alternative to Looping.

> [!NOTE]
> in active development

![The NeoLoop window with a small shop model: entities Client, Commande and Produit, linked by two associations](docs/images/window.png)

The model shown is [docs/examples/shop.neoloop.json](docs/examples/shop.neoloop.json). The interface is in French.

## Installation

Download the file for your system from the [releases page](https://github.com/Pix3lqu4ntum/NeoLoop/releases). No release is published yet: until the first one, [run from source](#running-from-source).

The applications are not signed with a paid certificate, so macOS and Windows warn before the first launch. `SHA256SUMS.txt`, next to the downloads, lets you check what you received.

### macOS 11 or later (Apple Silicon and Intel)

1. Open `NeoLoop_<version>_universal.dmg` and drag NeoLoop onto Applications.
2. Open NeoLoop. macOS refuses, as it cannot verify the developer.
3. On macOS 15 or later, go to System Settings, Privacy & Security, and click "Open Anyway". On earlier versions, right-click the application and choose "Open".

If macOS reports the application as damaged, remove the download mark: `xattr -dr com.apple.quarantine /Applications/NeoLoop.app`.

### Windows 10 or later (64-bit)

1. Run `neoloop_<version>_x64-setup.exe`.
2. If SmartScreen shows "Windows protected your PC", click "More info", then "Run anyway".

The installer needs no administrator rights.

### Linux (x86_64, glibc 2.35 or later)

On Debian, Ubuntu and derivatives:

```sh
sudo apt install ./neoloop_<version>_amd64.deb
```

On other distributions, unpack `neoloop_<version>_linux_x86_64.tar.gz` and run `./neoloop`. It needs fontconfig, OpenGL, xkbcommon and the X11 or Wayland client libraries.

The file dialogs need an XDG desktop portal, which most desktops provide, or `zenity`.

### Licences

Every download contains `LICENSE`, `THIRD-PARTY-NOTICES.txt` and `RUST-STANDARD-LIBRARY.html`: in `NeoLoop.app/Contents/Resources` on macOS, in the installation folder on Windows, in `/usr/lib/neoloop` with the `.deb`, and in the `.tar.gz` archive.

## Running from source

```sh
cargo run -p gui
```

The GUI creates and edits entities and binary associations, saves them to `.neoloop.json` files and shows the logical model and the PostgreSQL script, which can be copied or exported. "Disposition", then "Organiser", lays the diagram out automatically. A script using geometric or geographic types needs PostGIS. On Linux, install the libraries listed in [CONTRIBUTING.md](CONTRIBUTING.md) first; the file dialogs also need an XDG desktop portal or `zenity`.
