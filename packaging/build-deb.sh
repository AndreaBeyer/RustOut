#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
case "$version" in ''|*[!0-9.]*) echo "Cannot read package version" >&2; exit 1 ;; esac
arch=$(dpkg --print-architecture)
if [ "$arch" != "amd64" ]; then
    echo "This build script currently supports x86-64 Debian- and Ubuntu-based systems only." >&2
    exit 1
fi
cargo build --release --locked
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
chmod 755 "$root"
install -d "$root/DEBIAN" dist
install -Dm755 target/release/rustout "$root/usr/bin/rustout"
install -Dm644 packaging/rustout.desktop "$root/usr/share/applications/fr.andreabeyer.RustOut.desktop"
install -Dm644 packaging/rustout.svg "$root/usr/share/icons/hicolor/scalable/apps/rustout.svg"
install -Dm644 README.md "$root/usr/share/doc/rustout/README.md"
install -Dm644 README.fr.md "$root/usr/share/doc/rustout/README.fr.md"
install -Dm644 packaging/rustout.svg "$root/usr/share/doc/rustout/packaging/rustout.svg"
cat > "$root/DEBIAN/control" <<CONTROL
Package: rustout
Version: $version
Section: admin
Priority: optional
Architecture: $arch
Maintainer: RustOut contributors <48089121+AndreaBeyer@users.noreply.github.com>
Depends: apt, dpkg, python3-apt, pkexec, gnome-terminal, libc6 (>= 2.39), libgcc-s1, libgtk-3-0t64, libglib2.0-0t64
Recommends: flatpak, librsvg2-common
Homepage: https://github.com/AndreaBeyer/RustOut
Description: Graphical application uninstaller for Debian, Ubuntu and their derivatives
 Finds manually installed APT applications with desktop shortcuts, Flatpak
 applications and supported local installations. Uses interactive confirmation
 before removal.
CONTROL
dpkg-deb --root-owner-group --build "$root" "dist/rustout_${version}_${arch}.deb"
