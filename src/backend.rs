use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path, process::Command};

const DPKG: &str = "/usr/bin/dpkg-query";
const APT: &str = "/usr/bin/apt-get";
const FLATPAK: &str = "/usr/bin/flatpak";
const APP_DIR: &str = "/usr/share/applications";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Source {
    Apt,
    User,
    System,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Apt => "APT · Debian",
            Self::User => "Flatpak · utilisateur",
            Self::System => "Flatpak · système",
        }
    }

    fn flatpak_arg(self) -> &'static str {
        match self {
            Self::User => "--user",
            Self::System => "--system",
            Self::Apt => unreachable!(),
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
    pub has_launcher: bool,
}

pub struct Preview {
    pub details: String,
    pub permitted: bool,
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

fn pkg_id(id: &str) -> bool {
    let mut parts = id.split(':');
    let name = parts.next().unwrap_or_default();
    let arch = parts.next();
    name.len() >= 2 && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"+.-".contains(&c))
        && arch.is_none_or(|a| !a.is_empty() && a.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'))
        && parts.next().is_none()
}

fn ref_id(id: &str) -> bool {
    let parts: Vec<_> = id.split('/').collect();
    parts.len() == 4 && parts[0] == "app" && parts[1].split('.').count() >= 3 &&
        parts[1..].iter().all(|p| !p.is_empty() && p.as_bytes()[0].is_ascii_alphanumeric() &&
                                  p.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)))
}

fn desktop_fields(text: &str, lang: &str) -> Option<(String, String)> {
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

fn apt_apps() -> Result<Vec<App>, String> {
    let inventory = read(DPKG, &["-W", "-f=${db:Status-Abbrev}\t${binary:Package}\t${Version}\n"])?;
    let versions: BTreeMap<_, _> = inventory.lines().filter_map(|line| {
        let mut f = line.split('\t');
        let installed = f.next()?.as_bytes().get(1) == Some(&b'i');
        let id = f.next()?;
        let version = f.next()?;
        installed.then_some((id, version))
    }).collect();
    let entries = read(DPKG, &["-S", "/usr/share/applications/*.desktop"])?;
    let lang = std::env::var("LC_MESSAGES").or_else(|_| std::env::var("LANG"))
        .unwrap_or_default().split('.').next().unwrap_or_default().to_owned();
    let mut found = BTreeMap::new();
    for line in entries.lines() {
        let Some((id, path)) = line.split_once(": ") else { continue };
        if !pkg_id(id) || Path::new(path).parent() != Some(Path::new(APP_DIR)) { continue }
        let Some(&version) = versions.get(id) else { continue };
        let Ok(contents) = fs::read_to_string(path) else { continue };
        if let Some((name, icon)) = desktop_fields(&contents, &lang) {
            found.entry(id.to_owned()).or_insert(App {
                name, id: id.into(), source: Source::Apt, version: version.into(), icon,
                has_launcher: true,
            });
        }
    }
    let manual = read("/usr/bin/apt-mark", &["showmanual"])?;
    let manual: BTreeSet<_> = manual.lines().collect();
    for (&id, &version) in &versions {
        if !pkg_id(id) || !(manual.contains(id) ||
            id.split_once(':').is_some_and(|(base, _)| manual.contains(base))) { continue; }
        found.entry(id.to_owned()).or_insert_with(|| App {
            name: id.into(), id: id.into(), source: Source::Apt, version: version.into(),
            icon: "package-x-generic".into(), has_launcher: false,
        });
    }
    Ok(found.into_values().collect())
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
            name: name.into(), id, source, version: version.into(), icon, has_launcher: true,
        })
    }).collect())
}

pub fn inventory() -> (Vec<App>, Vec<String>) {
    let mut apps = Vec::new();
    let mut warnings = Vec::new();
    for (source, result) in [(Source::Apt, apt_apps()),
        (Source::User, read_flatpaks(Source::User)), (Source::System, read_flatpaks(Source::System))] {
        match result {
            Ok(items) => apps.extend(items),
            Err(error) => warnings.push(format!("{} : {error}", source.label())),
        }
    }
    apps.sort_by_key(|a| (a.name.to_lowercase(), a.source, a.id.clone()));
    (apps, warnings)
}

fn apt_plan_is_single(plan: &str, id: &str) -> bool {
    let mut operations = plan.lines().filter_map(|line| {
        let mut parts = line.split_whitespace();
        let kind = parts.next()?;
        matches!(kind, "Remv" | "Purg" | "Inst" | "Conf").then(|| (kind, parts.next().unwrap_or("")))
    });
    let accepted = operations.next().is_some_and(|(op, target)| {
        op == "Remv" && (target == id || (!id.contains(':') &&
            target.split_once(':').is_some_and(|(name, _)| name == id)))
    });
    accepted && operations.next().is_none()
}

fn apt_remove_args(id: &str) -> Vec<&str> {
    vec!["--no-auto-remove", "-o", "APT::Get::Purge=false",
         "-o", "APT::Get::Assume-Yes=false", "-o", "APT::Get::Allow-Remove-Essential=false",
         "remove", "--", id]
}

pub fn preview(app: &App) -> Result<Preview, String> {
    match app.source {
        Source::Apt => {
            if !pkg_id(&app.id) { return Err("Nom de paquet invalide.".into()); }
            let state = read(DPKG, &["-W", "-f=${db:Status-Abbrev}\t${Essential}\t${Protected}", "--", &app.id])?;
            let mut fields = state.split('\t');
            let installed = fields.next().is_some_and(|s| s.as_bytes().get(1) == Some(&b'i'));
            let unprotected = fields.next().is_some_and(|s| s == "no") &&
                fields.next().is_some_and(|s| s == "no");
            if !(installed && unprotected) {
                return Ok(Preview { details: "Paquet absent ou protégé : retrait indisponible.".into(), permitted: false });
            }
            let args = ["--simulate"].into_iter().chain(apt_remove_args(&app.id)).collect::<Vec<_>>();
            let raw = read(APT, &args)?;
            let permitted = apt_plan_is_single(&raw, &app.id);
            let intro = if permitted { "La simulation APT retire uniquement ce paquet." }
                else { "Le retrait est bloqué : la simulation ne retire pas uniquement ce paquet." };
            Ok(Preview { details: format!("{intro}\n\n{raw}"), permitted })
        }
        source => {
            if !ref_id(&app.id) { return Err("Référence Flatpak invalide.".into()); }
            let installed = read(FLATPAK, &["info", source.flatpak_arg(), "--show-ref", &app.id])?;
            if installed.trim() != app.id {
                return Err("La référence Flatpak installée ne correspond pas à la sélection.".into());
            }
            Ok(Preview { details: format!("Application ciblée : {}\nInstallation : {}\n\nFlatpak présentera sa confirmation. Les données de l’application et les environnements partagés ne sont pas supprimés par ce lanceur.", app.id, source.label()), permitted: true })
        }
    }
}

pub fn terminal_command(app: &App) -> Command {
    let mut cmd = Command::new("/usr/bin/gnome-terminal");
    cmd.args(["--wait", "--title=Désinstallation", "--"]);
    match app.source {
        Source::Apt => {
            cmd.args(["/usr/bin/pkexec", APT]).args(apt_remove_args(&app.id));
        }
        source => {
            cmd.args([FLATPAK, "uninstall", source.flatpak_arg(), "--app", "--no-related", &app.id]);
        }
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn interactive_commands_never_purge_or_skip_confirmation() {
        for source in [Source::Apt, Source::User, Source::System] {
            let app = App { name: "test".into(), id: "sample".into(), source, version: String::new(), icon: String::new(), has_launcher: true };
            let command = terminal_command(&app);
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
