use crate::{i18n::Lang, localized};
use gtk::gio::prelude::*;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}, process::Command};

const DPKG: &str = "/usr/bin/dpkg-query";
const APT: &str = "/usr/bin/apt-get";
const FLATPAK: &str = "/usr/bin/flatpak";
const APP_DIR: &str = "/usr/share/applications";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Source {
    Apt,
    User,
    System,
    Local,
}

impl Source {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Apt => "APT · Debian",
            Self::User => lang.text("Flatpak · utilisateur", "Flatpak · user"),
            Self::System => lang.text("Flatpak · système", "Flatpak · system"),
            Self::Local => lang.text("Installation locale", "Local installation"),
        }
    }

    fn flatpak_arg(self) -> &'static str {
        match self {
            Self::User => "--user",
            Self::System => "--system",
            Self::Apt | Self::Local => unreachable!(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub id: String,
    pub source: Source,
    pub version: String,
    pub icon: String,
    pub desktop_file: Option<PathBuf>,
}

pub struct Preview {
    pub details: String,
    pub permitted: bool,
    pub data_paths: Vec<String>,
}

fn read(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .env("LC_ALL", "C.UTF-8")
        .args(args).output().map_err(|e| format!("{program} : {e}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(if detail.trim().is_empty() { format!("{program} : {}", output.status) }
                   else { detail.trim().to_owned() });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) fn pkg_id(id: &str) -> bool {
    let mut parts = id.split(':');
    let name = parts.next().unwrap_or_default();
    let arch = parts.next();
    name.len() >= 2 && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"+.-".contains(&c))
        && arch.is_none_or(|a| !a.is_empty() && a.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'))
        && parts.next().is_none()
}

pub(crate) fn ref_id(id: &str) -> bool {
    let parts: Vec<_> = id.split('/').collect();
    parts.len() == 4 && parts[0] == "app" && parts[1].split('.').count() >= 3 &&
        parts[1..].iter().all(|p| !p.is_empty() && p.as_bytes()[0].is_ascii_alphanumeric() &&
                                  p.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)))
}

pub(crate) fn desktop_fields(text: &str, lang: &str) -> Option<(String, String)> {
    let mut inside = false;
    let mut data = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if inside {
            if let Some((k, v)) = line.split_once('=') {
                data.entry(k.trim()).or_insert(v.trim());
            }
        }
    }
    if data.get("Type") != Some(&"Application") ||
        ["NoDisplay", "Hidden"].iter().any(|k| data.get(k) == Some(&"true")) {
        return None;
    }
    let short = lang.split('_').next().unwrap_or(lang);
    let name = data.get(format!("Name[{lang}]").as_str())
        .or_else(|| data.get(format!("Name[{short}]").as_str()))
        .or_else(|| data.get("Name")).copied().filter(|n| !n.is_empty())?;
    let icon = data.get("Icon").copied().unwrap_or_default();
    Some((name.replace(r"\s", " "), icon.to_owned()))
}

const DPKG_STATE: &str = "${db:Status-Abbrev}\t${Essential}\t${Protected}\t${Priority}\t${Section}";

fn apt_policy_allows(state: &str, essential: &str, protected: &str, priority: &str, section: &str) -> bool {
    state == "ii " && essential == "no" && protected == "no" &&
        !matches!(priority, "required" | "important") &&
        section.rsplit('/').next() != Some("metapackages")
}

fn apt_apps() -> Result<Vec<App>, String> {
    let format = format!("-f={DPKG_STATE}\t${{binary:Package}}\t${{Version}}\n");
    let inventory = read(DPKG, &["-W", &format])?;
    let versions: BTreeMap<_, _> = inventory.lines().filter_map(|line| {
        let mut f = line.split('\t');
        let allowed = apt_policy_allows(f.next()?, f.next()?, f.next()?, f.next()?, f.next()?);
        let id = f.next()?;
        let version = f.next()?;
        (allowed && pkg_id(id)).then_some((id, version))
    }).collect();
    let manual = read("/usr/bin/apt-mark", &["showmanual"])?;
    let manual: BTreeSet<_> = manual.lines().collect();
    let explicitly_installed = |id: &str| manual.contains(id) ||
        id.split_once(':').is_some_and(|(base, _)| manual.contains(base));
    let entries = read(DPKG, &["-S", "/usr/share/applications/*.desktop"])?;
    let lang = std::env::var("LC_MESSAGES").or_else(|_| std::env::var("LANG"))
        .unwrap_or_default().split('.').next().unwrap_or_default().to_owned();
    let mut found = BTreeMap::new();
    for line in entries.lines() {
        let Some((id, path)) = line.split_once(": ") else { continue };
        if !pkg_id(id) || !explicitly_installed(id) || Path::new(path).parent() != Some(Path::new(APP_DIR)) { continue }
        let Some(&version) = versions.get(id) else { continue };
        let Ok(contents) = fs::read_to_string(path) else { continue };
        if let Some((name, icon)) = desktop_fields(&contents, &lang) {
            found.entry(id.to_owned()).or_insert(App {
                name, id: id.into(), source: Source::Apt, version: version.into(), icon,
                desktop_file: Some(path.into()),
            });
        }
    }
    if found.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec!["-I", "-c", include_str!("apt_removable.py")];
    args.extend(found.keys().map(String::as_str));
    let eligible = read("/usr/bin/python3", &args)?;
    let eligible: BTreeSet<_> = eligible.lines().collect();
    Ok(found.into_values().filter(|app| eligible.contains(app.id.as_str())).collect())
}

fn read_flatpaks(source: Source) -> Result<Vec<App>, String> {
    let raw = read(FLATPAK, &["list", source.flatpak_arg(), "--app", "--columns=ref,name,version"])?;
    Ok(raw.lines().filter_map(|line| {
        let mut cols = line.split('\t');
        let raw_id = cols.next()?;
        let id = if raw_id.starts_with("app/") { raw_id.to_owned() } else { format!("app/{raw_id}") };
        let name = cols.next().filter(|n| !n.is_empty()).unwrap_or(raw_id);
        let version = cols.next().unwrap_or_default();
        let icon = id.split('/').nth(1).unwrap_or_default().to_owned();
        ref_id(&id).then(|| App {
            name: name.into(), id, source, version: version.into(), icon, desktop_file: None,
        })
    }).collect())
}

pub fn inventory(lang: Lang) -> (Vec<App>, Vec<String>) {
    let mut apps = crate::local_apps::inventory();
    let mut warnings = Vec::new();
    for (source, result) in [(Source::Apt, apt_apps()),
        (Source::User, read_flatpaks(Source::User)), (Source::System, read_flatpaks(Source::System))] {
        match result {
            Ok(items) => apps.extend(items),
            Err(error) => warnings.push(format!("{} : {error}", source.label(lang))),
        }
    }
    apps.sort_by_key(|a| (a.name.to_lowercase(), a.source, a.id.clone()));
    (apps, warnings)
}

fn launch_desktop(path: &Path) -> Result<(), String> {
    let entry = gtk::gio::DesktopAppInfo::from_filename(path)
        .ok_or_else(|| path.display().to_string())?;
    entry.launch(&[], gtk::gio::AppLaunchContext::NONE).map_err(|error| error.to_string())
}

fn flatpak_launch_args(app: &App) -> Option<Vec<&str>> {
    if !matches!(app.source, Source::User | Source::System) || !ref_id(&app.id) {
        return None;
    }
    // Flatpak accepts the complete installed ref as one argument. This keeps
    // architecture and branch exact without ambiguities in option parsing.
    Some(vec!["run", app.source.flatpak_arg(), "--", &app.id])
}

pub(crate) fn spawn_app(mut command: Command) -> Result<(), String> {
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

pub fn launch(app: &App, lang: Lang) -> Result<(), String> {
    let unavailable = || lang.text("Le raccourci de cette application n’est plus disponible.",
        "This application’s launcher is no longer available.").to_owned();
    match app.source {
        Source::Apt => {
            use std::os::unix::fs::MetadataExt;
            let path = app.desktop_file.as_deref().filter(|path| {
                path.parent() == Some(Path::new(APP_DIR))
                    && path.extension().is_some_and(|ext| ext == "desktop")
                    && fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0)
            }).ok_or_else(unavailable)?;
            launch_desktop(path)
        }
        Source::Local => crate::local_apps::launch(&app.id, lang),
        Source::User | Source::System => {
            let args = flatpak_launch_args(app).ok_or_else(unavailable)?;
            let mut command = Command::new(FLATPAK);
            command.args(args);
            spawn_app(command)
        }
    }
}

fn apt_plan_is_single_for(plan: &str, id: &str, purge: bool) -> bool {
    let mut operations = plan.lines().filter_map(|line| {
        let mut parts = line.split_whitespace();
        let kind = parts.next()?;
        matches!(kind, "Remv" | "Purg" | "Inst" | "Conf").then(|| (kind, parts.next().unwrap_or("")))
    });
    let accepted = operations.next().is_some_and(|(op, target)| {
        op == (if purge { "Purg" } else { "Remv" }) && (target == id || (!id.contains(':') &&
            target.split_once(':').is_some_and(|(name, _)| name == id)))
    });
    accepted && operations.next().is_none()
}

fn apt_remove_args(id: &str, purge: bool) -> Vec<&str> {
    vec!["--no-auto-remove", "-o", if purge { "APT::Get::Purge=true" } else { "APT::Get::Purge=false" },
         "-o", "APT::Get::Assume-Yes=false", "-o", "APT::Get::Allow-Remove-Essential=false",
         if purge { "purge" } else { "remove" }, "--", id]
}

pub fn preview(app: &App, lang: Lang) -> Result<Preview, String> {
    removal_plan(app, false, lang)
}

fn flatpak_data_is_exclusive(app: &App) -> Result<bool, String> {
    if !ref_id(&app.id) { return Ok(false); }
    let name = app.id.split('/').nth(1).unwrap_or_default();
    let all = read(FLATPAK, &["list", "--app", "--all", "--columns=application"])?;
    Ok(all.lines().filter(|line| line.trim() == name).count() == 1)
}

pub fn removal_plan(app: &App, data: bool, lang: Lang) -> Result<Preview, String> {
    match app.source {
        Source::Local => {
            let (details, paths, permitted) = crate::local_apps::preview(&app.id, lang)?;
            Ok(Preview { details, data_paths: paths.iter().map(|p| p.display().to_string()).collect(), permitted })
        }
        Source::Apt => {
            if !pkg_id(&app.id) { return Err(lang.text("Nom de paquet invalide.", "Invalid package name.").into()); }
            let state = read(DPKG, &["-W", &format!("-f={DPKG_STATE}"), "--", &app.id])?;
            let fields: Vec<_> = state.split('\t').collect();
            if !matches!(fields.as_slice(), [status, essential, protected, priority, section]
                if apt_policy_allows(status, essential, protected, priority, section))
            {
                return Ok(Preview { details: lang.text("Paquet absent ou protégé : retrait indisponible.", "This package is missing or protected and cannot be removed.").into(), permitted: false, data_paths: Vec::new() });
            }
            let args = ["--simulate"].into_iter().chain(apt_remove_args(&app.id, data)).collect::<Vec<_>>();
            let raw = read(APT, &args)?;
            let permitted = apt_plan_is_single_for(&raw, &app.id, data);
            let intro = if permitted && data { lang.text("La simulation APT purge uniquement ce paquet.", "The APT preview would purge only this package.") }
                else if permitted { lang.text("La simulation APT retire uniquement ce paquet.", "The APT preview would remove only this package.") }
                else { lang.text("Le retrait est bloqué : la simulation ne retire pas uniquement ce paquet.", "Removal is blocked: the preview would not remove just this package.") };
            Ok(Preview { details: format!("{intro}\n\n{raw}"), permitted, data_paths: Vec::new() })
        }
        source => {
            if !ref_id(&app.id) { return Err(lang.text("Référence Flatpak invalide.", "Invalid Flatpak ref.").into()); }
            let installed = read(FLATPAK, &["info", source.flatpak_arg(), "--show-ref", &app.id])?;
            if installed.trim() != app.id {
                return Err(lang.text("La référence Flatpak installée ne correspond pas à la sélection.", "The installed Flatpak ref does not match the selection.").into());
            }
            if data && !flatpak_data_is_exclusive(app)? {
                return Err(lang.text("Les données sont partagées avec une autre installation de cette application. Retire l’application sans cocher la suppression des données.", "Another installation of this app shares its data. Uninstall without selecting data removal.").into());
            }
            let details = localized!(lang,
                "Application ciblée : {}\nInstallation : {}\n\nFlatpak présentera sa confirmation dans le terminal.",
                "Target application: {}\nInstallation: {}\n\nFlatpak will ask for confirmation in the terminal.",
                app.id, source.label(lang));
            Ok(Preview { details, permitted: true, data_paths: Vec::new() })
        }
    }
}

pub fn terminal_command(app: &App, data: bool, lang: Lang) -> Command {
    let mut cmd = Command::new("/usr/bin/gnome-terminal");
    cmd.args(["--wait", lang.text("--title=Désinstallation", "--title=Uninstallation"), "--"]);
    match app.source {
        Source::Apt => {
            cmd.args(["/usr/bin/pkexec", APT]).args(apt_remove_args(&app.id, data));
        }
        Source::Local => unreachable!("local installations do not use a privileged command"),
        source => {
            cmd.args([FLATPAK, "uninstall", source.flatpak_arg(), "--app", "--no-related"]);
            if data { cmd.arg("--delete-data"); }
            cmd.arg(&app.id);
        }
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_inventory_excludes_held_protected_and_system_packages() {
        assert!(apt_policy_allows("ii ", "no", "no", "optional", "utils"));
        for (status, essential, protected, priority, section) in [
            ("hi ", "no", "no", "optional", "utils"),
            ("ii ", "yes", "no", "optional", "utils"),
            ("ii ", "no", "yes", "optional", "utils"),
            ("ii ", "no", "no", "required", "utils"),
            ("ii ", "no", "no", "important", "utils"),
            ("ii ", "no", "no", "optional", "metapackages"),
            ("ii ", "no", "no", "optional", "non-free/metapackages"),
        ] {
            assert!(!apt_policy_allows(status, essential, protected, priority, section));
        }
    }

    #[test]
    fn purge_must_be_single_and_explicit() {
        assert!(apt_plan_is_single_for("Purg sample [1]\n", "sample", true));
        assert!(!apt_plan_is_single_for("Purg sample [1]\nPurg other [1]\n", "sample", true));
        assert!(!apt_plan_is_single_for("Purg sample [1]\n", "sample", false));
    }

    fn apt_plan_is_single(plan: &str, id: &str) -> bool {
        apt_plan_is_single_for(plan, id, false)
    }

    #[test]
    fn only_exact_single_apt_removal_is_accepted() {
        assert!(apt_plan_is_single("Remv sample [1.0]\n", "sample"));
        assert!(!apt_plan_is_single("Remv sample [1]\nRemv desktop [2]\n", "sample"));
        assert!(!apt_plan_is_single("Remv sample [1]\nInst replacement\n", "sample"));
        assert!(!apt_plan_is_single("Purg sample [1]\n", "sample"));
        assert!(!apt_plan_is_single("Remv sample:arm64 [1]\n", "sample:amd64"));
        assert!(!apt_plan_is_single("Nothing to do\n", "sample"));
    }

    #[test]
    fn identifiers_cannot_be_options_or_commands() {
        assert!(pkg_id("sample-app:amd64"));
        assert!(!pkg_id("--purge"));
        assert!(!pkg_id("test;id"));
        assert!(!pkg_id("sample:amd64:arm64"));
        assert!(ref_id("app/org.example.Sample/x86_64/stable"));
        assert!(!ref_id("runtime/org.example.Sample/x86_64/stable"));
        assert!(!ref_id("app/org.example.Sample/x86_64/--delete-data"));
    }

    #[test]
    fn only_visible_desktop_applications_are_loaded() {
        let raw = "[Desktop Entry]\nType=Application\nName=Sample\nName[fr]=Exemple\nIcon=sample\n[Desktop Action Other]\nName=Not the app\n";
        assert_eq!(desktop_fields(raw, "fr_FR"), Some(("Exemple".into(), "sample".into())));
        assert!(desktop_fields(&raw.replace("Type=Application", "Type=Application\nNoDisplay=true"), "fr").is_none());
        assert!(desktop_fields("[Desktop Entry]\nType=Link\nName=Website\n", "fr").is_none());
    }

    #[test]
    fn open_flatpak_preserves_the_scope_arch_and_branch() {
        let mut app = App {
            name: "Sample".into(), id: "app/org.example.Sample/x86_64/beta".into(),
            source: Source::User, version: String::new(), icon: String::new(), desktop_file: None,
        };
        assert_eq!(flatpak_launch_args(&app).unwrap(),
            ["run", "--user", "--", "app/org.example.Sample/x86_64/beta"]);
        app.source = Source::System;
        assert_eq!(flatpak_launch_args(&app).unwrap()[1], "--system");
        app.id = "app/org.example.Sample/x86_64/--invalid".into();
        assert!(flatpak_launch_args(&app).is_none());
    }

    #[test]
    #[ignore = "requires the Flatpak executable"]
    fn flatpak_cli_accepts_the_exact_ref_in_each_scope() {
        for source in [Source::User, Source::System] {
            let app = App {
                name: "Nonexistent fixture".into(),
                id: "app/fr.andreabeyer.RustOut.NonexistentFixture/x86_64/rustout-test".into(),
                source, version: String::new(), icon: String::new(), desktop_file: None,
            };
            let output = Command::new(FLATPAK).env("LC_ALL", "C")
                .args(flatpak_launch_args(&app).unwrap()).output().unwrap();
            assert!(!output.status.success());
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains(&format!("{} not installed", app.id)), "{stderr}");
        }
    }

    #[test]
    fn interactive_commands_never_purge_or_skip_confirmation() {
        for source in [Source::Apt, Source::User, Source::System] {
            let app = App { name: "test".into(), id: "sample".into(), source, version: String::new(), icon: String::new(), desktop_file: None };
            let command = terminal_command(&app, false, Lang::En);
            let args: Vec<_> = command.get_args().map(|s| s.to_str().unwrap()).collect();
            for forbidden in ["-y", "--assumeyes", "--assume-yes", "--noninteractive", "--purge", "--autoremove", "--delete-data", "--unused"] {
                assert!(!args.contains(&forbidden));
            }
            assert!(args.contains(&"sample"));
            if source != Source::Apt {
                assert!(args.contains(&source.flatpak_arg()));
                assert!(args.contains(&"--no-related"));
            }
        }
    }
}
