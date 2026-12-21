# RustOut

Find installed applications even when the software center misses them. RustOut is a small Rust/GTK desktop uninstaller for Debian. [Lire en français](README.fr.md)

## What it does

- Lists APT desktop applications and Flatpak applications from the default system and per-user installations.
- Can show manually installed APT packages without a desktop shortcut, such as command-line tools.
- Searches by name, package or source. Checks the APT removal plan and blocks it if it would change anything other than the selected package.
- Opens the package manager's interactive confirmation in GNOME Terminal. You don't need to type a command. There is no purge, automatic dependency cleanup, or Flatpak data deletion.

APT preview does not lock the database: read the final package-manager prompt too. For Flatpak, RustOut checks the exact target and installation; Flatpak presents its own removal prompt. Snap, AppImage and custom Flatpak installations are not supported yet.

## Build and run

Tested on Debian 13. Install a Rust toolchain, GTK 3 development files (`libgtk-3-dev`), and `pkg-config`. For removal on Debian, GNOME Terminal and Polkit (`pkexec`) must be available; Flatpak support requires `flatpak`.

```sh
cargo test --locked
cargo run --locked
```

The optional `--list` and `--preview IDENTIFIER` commands are read-only.
