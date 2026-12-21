# RustOut

Retrouve les logiciels installés que la logithèque ne montre pas. RustOut est un désinstalleur Debian avec une interface GTK, écrit en Rust. [Read in English](README.md)

## Ce que fait RustOut

- Liste les applications APT et Flatpak, que les Flatpak soient installés pour toi ou pour tout le système.
- Peut afficher les paquets APT installés manuellement sans raccourci, par exemple les outils en ligne de commande.
- Recherche par nom, paquet ou source. Simule le retrait APT et le bloque si une autre modification est prévue.
- Ouvre la confirmation du gestionnaire de paquets dans GNOME Terminal. Tu n’as pas de commande à écrire. RustOut ne lance ni purge, ni nettoyage automatique des dépendances, ni suppression des données Flatpak.

La simulation APT ne verrouille pas le système : relis aussi la confirmation finale. Pour Flatpak, RustOut vérifie l’application et l’installation ciblées ; Flatpak présente sa propre confirmation. Snap, AppImage et les installations Flatpak personnalisées ne sont pas encore pris en charge.

## Compiler et lancer

Testé sur Debian 13. Il faut Rust, `libgtk-3-dev` et `pkg-config` pour la compilation. Le retrait utilise GNOME Terminal et Polkit (`pkexec`) ; pour les Flatpak, installe aussi `flatpak`.

```sh
cargo test --locked
cargo run --locked
```

Les commandes facultatives `--list` et `--preview IDENTIFIANT` ne désinstallent rien.
