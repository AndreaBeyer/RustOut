# RustOut
<img src="packaging/rustout.svg" alt="" width="96">

Retrouve les logiciels installés que la logithèque ne montre pas. RustOut est un désinstalleur pour Debian, Ubuntu et les distributions dérivées de l’une ou de l’autre, avec une interface GTK écrite en Rust. [Read in English](README.md)

L’interface suit la langue du système (français ou anglais). Pour la changer, choisis **Français** ou **English** dans la barre du haut. RustOut garde ton choix.\n
Sur GNOME, RustOut adopte un thème graphite et cuivre quand le système passe en mode sombre. Le mode clair reste inchangé.
## Ce que fait RustOut

- Liste les applications APT marquées manuelles et dotées d’un raccourci visible, les applications Flatpak (pour toi ou pour tout le système) et les installations locales reconnues. Les paquets APT sans raccourci ne sont jamais affichés.
- Recherche par nom, paquet ou source. Simule le retrait APT et le bloque si une autre modification est prévue.
- Ouvre la confirmation du gestionnaire de paquets dans GNOME Terminal. Tu n’as pas de commande à écrire. RustOut ne nettoie pas automatiquement les dépendances. Les données restent en place, sauf si tu coches l’option dédiée et confirmes séparément.

La simulation APT ne verrouille pas le système : relis aussi la confirmation finale. Pour Flatpak, RustOut vérifie l’application et l’installation ciblées ; Flatpak présente sa propre confirmation. Les exécutables personnels dans `~/.local/bin` et les AppImages dans `~/AppImages` avec un raccourci reconnu sont proposés avec un déplacement à la corbeille. RustOut ne supprime que les données locales explicitement reconnues, comme celles de SpinTracker, pas les exports et archives externes. L’option APT purge la configuration du paquet, pas les fichiers du dossier personnel. Snap et les installations Flatpak personnalisées ne sont pas pris en charge.

## Compiler et lancer

Testé sur Debian 13 ; Ubuntu et les autres distributions dérivées n’ont pas encore été testées individuellement. Il faut Rust, `libgtk-3-dev` et `pkg-config` pour la compilation, ainsi que `python3-apt` pour filtrer les paquets APT. Le retrait utilise GNOME Terminal et Polkit (`pkexec`) ; pour les Flatpak, installe aussi `flatpak`.

```sh
cargo test --locked
cargo run --locked
```

Les commandes facultatives `--list` et `--preview IDENTIFIANT` ne désinstallent rien.

La liste APT masque les paquets protégés, essentiels, gelés, obligatoires ou importants, les métapaquets et ceux qui ne peuvent pas être retirés seuls. Une nouvelle simulation APT est faite avant confirmation.

## Installation (.deb)
[Télécharger le dernier .deb pour x86-64](https://github.com/AndreaBeyer/RustOut/releases/latest).

Le paquet publié est compilé sous Debian 13 et nécessite glibc 2.39 ou une version plus récente, ainsi que les dépendances déclarées. Les versions plus anciennes de Debian, Ubuntu ou de leurs dérivées peuvent nécessiter une recompilation depuis les sources.

Lance `./packaging/build-deb.sh` sur un système x86-64 compatible basé sur Debian ou Ubuntu. Le fichier installable est produit dans `dist/`. Après installation, RustOut apparaît dans le menu des applications.

Sélectionne une application et clique sur **Ouvrir** pour la lancer. Cela ne lance pas de désinstallation.

Quand la logithèque GNOME et son catalogue AppStream sont disponibles, **Voir dans la logithèque** ouvre la fiche vérifiée de l’application sélectionnée. Le module Flatpak de GNOME Software est nécessaire pour les fiches Flatpak.

Sans fiche dans le catalogue, **Google it** ouvre une recherche dans le navigateur. Seul un clic envoie le nom de l’application à Google. Le G multicolore indique la destination (icône Google FirebaseUI).

RustOut reconnaît aussi l’installation stable officielle de Zed dans `~/.local/zed.app`. Le dossier de l’application, son raccourci et son lien de commande sont placés à la corbeille. `~/.config/zed` est facultatif et les dossiers de projets ne sont pas touchés.
