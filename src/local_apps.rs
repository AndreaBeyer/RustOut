use crate::{i18n::Lang, localized};
use gtk::gio::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::backend::{desktop_fields, App, Source};

#[derive(Debug)]
pub struct Entry {
    binary: PathBuf,
    shortcuts: Vec<PathBuf>,
    name: String,
    icon: String,
}

const ZED_BUNDLE: &str = ".local/zed.app";
const ZED_CLI: &str = ".local/zed.app/bin/zed";
const ZED_EDITOR: &str = ".local/zed.app/libexec/zed-editor";
const ZED_LINK: &str = ".local/bin/zed";

fn home() -> PathBuf {
    gtk::glib::home_dir()
}

fn owned_path(path: &Path, uid: u32, directory: bool) -> bool {
    let Ok(data) = fs::symlink_metadata(path) else { return false };
    let correct_type = if directory { data.is_dir() } else { data.is_file() };
    correct_type && data.uid() == uid && fs::canonicalize(path).is_ok_and(|real| real == path)
}

fn valid_zed_bundle(home: &Path, uid: u32) -> bool {
    owned_path(&home.join(ZED_BUNDLE), uid, true)
        && owned_path(&home.join(ZED_CLI), uid, false)
        && owned_path(&home.join(ZED_EDITOR), uid, false)
        && [ZED_CLI, ZED_EDITOR].iter().all(|rel| {
            fs::metadata(home.join(rel)).is_ok_and(|meta| meta.mode() & 0o111 != 0)
        })
}

fn owned_zed_link(home: &Path, uid: u32) -> bool {
    let path = home.join(ZED_LINK);
    owned_path(&home.join(".local/bin"), uid, true)
        && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_symlink() && meta.uid() == uid)
        && fs::canonicalize(path).is_ok_and(|p| p == home.join(ZED_CLI))
}

fn executable_for(desktop: &str, home: &Path, uid: u32) -> Option<PathBuf> {
    let mut in_entry = false;
    let exec = desktop.lines().map(str::trim).find_map(|line| {
        if line.starts_with('[') { in_entry = line == "[Desktop Entry]"; }
        in_entry.then(|| line.strip_prefix("Exec=")).flatten()
    })?;
    let args = gtk::glib::shell_parse_argv(exec).ok()?;
    let mut command = args.iter();
    let mut candidate = command.next()?;
    if candidate == "env" || candidate == "/usr/bin/env" {
        candidate = command.find(|arg| !arg.to_string_lossy().contains('='))?;
    }
    let raw = Path::new(candidate);
    let local_bin = home.join(".local/bin");
    let binary = if raw.is_absolute() { raw.to_owned() }
        else if raw.components().count() == 1 { local_bin.join(raw) } else { return None };
    if binary == home.join(ZED_CLI) || binary == home.join(ZED_LINK) {
        if valid_zed_bundle(home, uid) && (binary == home.join(ZED_CLI) || owned_zed_link(home, uid)) {
            return Some(home.join(ZED_CLI));
        }
    }
    let is_local_bin = binary.parent() == Some(local_bin.as_path());
    let is_appimage = binary.parent() == Some(home.join("AppImages").as_path())
        && binary.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("appimage"));
    if !(is_local_bin || is_appimage) || !owned_path(&binary, uid, false)
        || !fs::metadata(&binary).is_ok_and(|meta| meta.mode() & 0o111 != 0) { return None; }
    Some(binary)
}

fn entries(home: &Path, uid: u32) -> BTreeMap<String, Entry> {
    let desktop_dir = home.join(".local/share/applications");
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    if !owned_path(&desktop_dir, uid, true) { return entries; }
    let Ok(dir) = fs::read_dir(desktop_dir) else { return entries };
    let lang = std::env::var("LANG").unwrap_or_default();
    for file in dir.flatten() {
        let path = file.path();
        if path.extension().is_none_or(|ext| ext != "desktop")
            || !owned_path(&path, uid, false)
            || !file.metadata().is_ok_and(|data| data.len() < 65_536) { continue; }
        let Ok(contents) = fs::read_to_string(&path) else { continue };
        let Some((name, icon)) = desktop_fields(&contents, lang.split('.').next().unwrap_or_default()) else { continue };
        let Some(binary) = executable_for(&contents, home, uid) else { continue };
        let Some(rel) = binary.strip_prefix(home).ok().and_then(Path::to_str) else { continue };
        let key = format!("local/{rel}");
        let entry = entries.entry(key).or_insert(Entry { binary, shortcuts: Vec::new(), name, icon });
        entry.shortcuts.push(path);
    }
    for entry in entries.values_mut() { entry.shortcuts.sort(); }
    entries
}

fn uid() -> Option<u32> {
    let uid = fs::metadata("/proc/self").ok()?.uid();
    (uid != 0).then_some(uid)
}

pub fn inventory() -> Vec<App> {
    let Some(uid) = uid() else { return Vec::new() };
    entries(&home(), uid).into_iter().map(|(id, entry)| App {
        name: entry.name, id, source: Source::Local, version: String::new(),
        icon: entry.icon, desktop_file: None,
    }).collect()
}

pub fn launch(id: &str, lang: Lang) -> Result<(), String> {
    let home = home();
    let uid = uid().ok_or_else(|| lang.text("RustOut ne doit pas être exécuté en tant que root.",
        "Do not run RustOut as root.").to_owned())?;
    let current = entries(&home, uid);
    let entry = current.get(id).ok_or_else(|| lang.text("L’installation locale n’est plus détectée.",
        "The local installation could no longer be found.").to_owned())?;
    crate::backend::spawn_app(std::process::Command::new(&entry.binary))
}

fn known_data(home: &Path, entry: &Entry, uid: u32) -> Vec<PathBuf> {
    let paths: &[&str] = if entry.binary == home.join(".local/bin/spintracker") {
        &[".config/SpinTracker", ".local/share/com.spintracker.app", ".cache/com.spintracker.app"]
    } else if entry.binary == home.join(ZED_CLI) && valid_zed_bundle(home, uid) {
        &[".config/zed"]
    } else { &[] };
    paths.iter().map(|rel| home.join(rel)).filter(|path| owned_path(path, uid, true)).collect()
}

#[derive(Clone, Copy)]
enum TargetKind { File, Directory, ZedLink }

fn app_files(home: &Path, entry: &Entry, uid: u32) -> Vec<(PathBuf, TargetKind)> {
    let mut files = Vec::new();
    if entry.binary == home.join(ZED_CLI) {
        if owned_zed_link(home, uid) {
            files.push((home.join(ZED_LINK), TargetKind::ZedLink));
        }
        files.extend(entry.shortcuts.iter().cloned().map(|p| (p, TargetKind::File)));
        files.push((home.join(ZED_BUNDLE), TargetKind::Directory));
    } else {
        files.push((entry.binary.clone(), TargetKind::File));
        files.extend(entry.shortcuts.iter().cloned().map(|p| (p, TargetKind::File)));
    }
    files
}

fn is_running(binary: &Path) -> bool {
    fs::read_dir("/proc").ok().into_iter().flatten().flatten().any(|entry| {
        entry.file_name().to_string_lossy().bytes().all(|c| c.is_ascii_digit())
            && fs::read_link(entry.path().join("exe")).is_ok_and(|path| path == binary)
    })
}

fn plan(home: &Path, entry: &Entry, uid: u32, lang: Lang) -> (String, Vec<PathBuf>, bool) {
    let running = is_running(&entry.binary) ||
        (entry.binary == home.join(ZED_CLI) && is_running(&home.join(ZED_EDITOR)));
    let files = app_files(home, entry, uid).iter()
        .map(|(p, _)| p.display().to_string()).collect::<Vec<_>>().join("\n");
    (localized!(lang, "Fichiers prévus pour la corbeille :\n{files}", "Files to move to the trash:\n{files}"),
        known_data(home, entry, uid), !running)
}

pub fn preview(id: &str, lang: Lang) -> Result<(String, Vec<PathBuf>, bool), String> {
    let home = home();
    let uid = uid().ok_or(lang.text("RustOut ne doit pas être exécuté en tant que root.", "Do not run RustOut as root."))?;
    let current = entries(&home, uid);
    let entry = current.get(id).ok_or(lang.text("L’installation locale n’est plus détectée.", "The local installation could no longer be found."))?;
    Ok(plan(&home, entry, uid, lang))
}

pub fn trash(id: &str, data: bool, confirmed: &crate::backend::Preview, lang: Lang) -> Result<(), String> {
    let home = home();
    let uid = uid().ok_or(lang.text("RustOut ne doit pas être exécuté en tant que root.", "Do not run RustOut as root."))?;
    let current = entries(&home, uid);
    let entry = current.get(id).ok_or(lang.text("L’installation locale n’est plus détectée.", "The local installation could no longer be found."))?;
    let (details, data_paths, permitted) = plan(&home, entry, uid, lang);
    if !permitted { return Err(lang.text("Ferme cette application avant de la retirer.", "Close this application before uninstalling it.").into()); }
    let listed_paths = data_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>();
    if details != confirmed.details || (data && listed_paths != confirmed.data_paths) {
        return Err(lang.text("Les fichiers ont changé. Rouvre la confirmation avant de continuer.", "The files have changed. Reopen the confirmation before continuing.").into());
    }
    let mut targets = app_files(&home, entry, uid);
    if data {
        targets.extend(data_paths.into_iter().map(|p| (p, TargetKind::Directory)));
    }
    for (path, kind) in targets {
        let valid = match kind {
            TargetKind::File => owned_path(&path, uid, false),
            TargetKind::Directory => owned_path(&path, uid, true),
            TargetKind::ZedLink => owned_zed_link(&home, uid),
        };
        if !valid {
            return Err(localized!(lang, "Le fichier a changé : {}. Retrait interrompu.", "File changed: {}. Removal stopped.", path.display()));
        }
        gtk::gio::File::for_path(&path).trash(gtk::gio::Cancellable::NONE)
            .map_err(|error| localized!(lang, "Impossible de mettre {} à la corbeille : {error}. Les fichiers déjà déplacés restent récupérables dans la corbeille.", "Could not move {} to the trash: {error}. Files already moved can be recovered from the trash.", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn detects_owned_local_launcher_and_never_guesses_data() {
        let path = std::env::temp_dir().join(format!("rustout-local-test-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
        let _cleanup = Cleanup(path.clone());
        fs::create_dir_all(path.join(".local/bin")).unwrap();
        fs::create_dir_all(path.join(".local/share/applications")).unwrap();
        fs::create_dir_all(path.join(".config/SpinTracker")).unwrap();
        fs::create_dir_all(path.join("Documents")).unwrap();
        let uid = fs::metadata(&path).unwrap().uid();
        let bin = path.join(".local/bin/spintracker");
        fs::write(&bin, "fixture").unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        let shortcut = path.join(".local/share/applications/spin.desktop");
        fs::write(&shortcut, format!("[Desktop Entry]\nType=Application\nName=SpinTracker\nExec={}\n", bin.display())).unwrap();
        let entries = entries(&path, uid);
        let entry = entries.get("local/.local/bin/spintracker").unwrap();
        assert_eq!(entry.shortcuts, vec![shortcut.clone()]);
        assert_eq!(known_data(&path, entry, uid), vec![path.join(".config/SpinTracker")]);
        assert!(executable_for("[Desktop Entry]\nExec=/usr/bin/ls\n", &path, uid).is_none());
        let link = path.join(".local/bin/link");
        symlink(&bin, &link).unwrap();
        assert!(executable_for("[Desktop Entry]\nExec=link\n", &path, uid).is_none());
        assert!(path.join("Documents").exists());

        for rel in [ZED_CLI, ZED_EDITOR] {
            let bin = path.join(rel);
            fs::create_dir_all(bin.parent().unwrap()).unwrap();
            fs::write(&bin, "synthetic zed fixture").unwrap();
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::create_dir_all(path.join(".config/zed")).unwrap();
        symlink(path.join(ZED_CLI), path.join(ZED_LINK)).unwrap();
        let shortcut = path.join(".local/share/applications/dev.zed.Zed.desktop");
        fs::write(&shortcut, format!("[Desktop Entry]\nType=Application\nName=Zed\nExec={} %U\n", path.join(ZED_CLI).display())).unwrap();
        let found = super::entries(&path, uid);
        let zed = found.get("local/.local/zed.app/bin/zed").unwrap();
        let paths: Vec<_> = app_files(&path, zed, uid).into_iter().map(|(p, _)| p).collect();
        assert_eq!(paths, [path.join(ZED_LINK), shortcut, path.join(ZED_BUNDLE)]);
        assert_eq!(known_data(&path, zed, uid), [path.join(".config/zed")]);
        assert!(!paths.contains(&path.join("Documents")));
    }
}
