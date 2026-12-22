# RustOut
<img src="packaging/rustout.svg" alt="" width="96">

Find installed applications even when the software center misses them. RustOut is a small Rust/GTK desktop uninstaller for Debian, Ubuntu and distributions based on either. [Lire en français](README.fr.md)

The interface follows your system language (French or English). To override it, choose **Français** or **English** in the top bar. RustOut remembers your choice.
On GNOME, RustOut switches to its carbon-and-copper theme when the system is set to dark. The light theme remains unchanged.
## What it does

- Lists manually installed APT applications with a visible desktop shortcut, Flatpak applications from system and per-user installations, and recognized local installations. APT packages without a shortcut are never listed.
- Searches by name, package or source. Checks the APT removal plan and blocks it if it would change anything other than the selected package.
- Opens the package manager's interactive confirmation in GNOME Terminal. You don't need to type a command. No automatic dependency cleanup. Package configuration or supported application data is removed only after opting in and confirming separately.

APT preview does not lock the database: read the final package-manager prompt too. For Flatpak, RustOut checks the exact target and installation; Flatpak presents its own removal prompt. Recognized launchers for executables in `~/.local/bin` or AppImages in `~/AppImages` can be moved to the trash. Only explicitly recognized local application data, such as SpinTracker’s, can be moved to the trash; exports and external archives are excluded. APT purge covers package configuration, not home files. Snap and custom Flatpak installations are unsupported.

## Build and run

Tested on Debian 13; Ubuntu and other derivatives have not yet been individually tested. Install a Rust toolchain, GTK 3 development files (`libgtk-3-dev`), `pkg-config` and `python3-apt`. For APT removal, GNOME Terminal and Polkit (`pkexec`) must be available; Flatpak support requires `flatpak`.

```sh
cargo test --locked
cargo run --locked
```

The optional `--list` and `--preview IDENTIFIER` commands are read-only.

The APT list excludes protected, essential, held, required and important packages, metapackages, and packages that cannot be removed individually. A fresh APT simulation still runs before confirmation.

## Installation (.deb)
[Download the latest .deb for x86-64](https://github.com/AndreaBeyer/RustOut/releases/latest).

The published package is built on Debian 13 and requires glibc 2.39 or newer and its declared runtime dependencies. Older releases of Debian, Ubuntu or their derivatives may require rebuilding from source.

Run `./packaging/build-deb.sh` on a compatible Debian- or Ubuntu-based x86-64 system. The installable file appears in `dist/`. Installing it adds RustOut to the applications menu.

Select an application and click **Open** to launch it. This does not start an uninstall.

When GNOME Software and its AppStream catalog are available, **View in Software** opens the selected app’s verified catalog entry. For Flatpak, the GNOME Software Flatpak plugin is needed.

If no catalog match is available, **Google it** opens a search in your browser. The app name is sent only when you click. The Google G is used to identify the destination (asset from Google FirebaseUI).

RustOut also recognizes the official stable Zed installation in `~/.local/zed.app`. Its bundle, shortcut and matching CLI symlink go to the trash; `~/.config/zed` is optional, and project folders are not touched.
