use std::path::Path;
use std::process::Command;

use crate::backend::{pkg_id, ref_id, App, Source};

const SOFTWARE: &str = "/usr/bin/gnome-software";
const APPSTREAM: &str = "/usr/bin/appstreamcli";

#[derive(Clone, Debug)]
pub enum Page {
    Debian(String),
    Flatpak(String),
}

impl Page {
    pub fn argument(&self) -> String {
        match self {
            Self::Debian(package) => format!("--details-pkg={package}"),
            Self::Flatpak(component) => format!("--details={component}"),
        }
    }

    pub fn open(&self) -> std::io::Result<()> {
        let mut child = Command::new(SOFTWARE).arg(self.argument()).spawn()?;
        std::thread::spawn(move || { let _ = child.wait(); });
        Ok(())
    }
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).env("LC_ALL", "C.UTF-8").args(args).output().ok()?;
    if !output.status.success() { return None; }
    String::from_utf8(output.stdout).ok()
}

fn component_id(value: &str) -> bool {
    !value.is_empty() && value.len() < 256 && value.as_bytes()[0].is_ascii_alphanumeric()
        && value.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn matches_catalog(raw: &str, id: &str, source: &str) -> bool {
    let identifier = format!("Identifier: {id} [desktop-application]");
    raw.split("\n---\n").any(|group| {
        group.lines().any(|line| line.trim() == identifier)
            && group.lines().any(|line| line.trim() == source)
    })
}

fn find_component(candidates: &[&str], source: &str) -> Option<String> {
    for &id in candidates.iter().filter(|id| component_id(id)) {
        if output(APPSTREAM, &["get", id]).is_some_and(|raw| matches_catalog(&raw, id, source)) {
            return Some(id.to_owned());
        }
    }
    None
}

pub fn page_for(app: &App) -> Option<Page> {
    if !Path::new(SOFTWARE).is_file() || !Path::new(APPSTREAM).is_file() { return None; }
    match app.source {
        Source::Local => None,
        Source::Apt if pkg_id(&app.id) => {
            let listing = output("/usr/bin/dpkg-query", &["-L", "--", &app.id])?;
            let package = app.id.split(':').next()?;
            for file in listing.lines() {
                let path = Path::new(file);
                if path.parent() != Some(Path::new("/usr/share/applications"))
                    || path.extension().is_none_or(|ext| ext != "desktop") { continue; }
                let id = path.file_name().and_then(|v| v.to_str())?;
                let bare = id.strip_suffix(".desktop")?;
                if find_component(&[id, bare], &format!("Package: {package}")).is_some() {
                    return Some(Page::Debian(package.into()));
                }
            }
            None
        }
        Source::Apt => None,
        Source::User | Source::System if ref_id(&app.id) => {
            let plugin = output("/usr/bin/dpkg-query", &["-W", "-f=${db:Status-Abbrev}", "--", "gnome-software-plugin-flatpak"])?;
            if plugin.as_bytes().get(1) != Some(&b'i') { return None; }
            let name = app.id.split('/').nth(1)?;
            let desktop = format!("{name}.desktop");
            find_component(&[name, &desktop], &format!("Bundle: flatpak:{}", app.id)).map(Page::Flatpak)
        }
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub enum Reference {
    Software(Page),
    Google(String),
}

impl Reference {
    pub fn open(&self) -> Result<(), String> {
        match self {
            Self::Software(page) => page.open().map_err(|error| error.to_string()),
            Self::Google(uri) => gtk::gio::AppInfo::launch_default_for_uri(
                uri, gtk::gio::AppLaunchContext::NONE
            ).map_err(|error| error.to_string()),
        }
    }

    pub fn destination(&self) -> String {
        match self {
            Self::Software(page) => page.argument(),
            Self::Google(uri) => uri.clone(),
        }
    }
}

fn google_url(name: &str) -> String {
    let query = format!("{} Linux", name.trim());
    let escaped = gtk::glib::uri_escape_string(&query, None::<&str>, false);
    format!("https://www.google.com/search?q={escaped}")
}

pub fn reference_for(app: &App) -> Reference {
    match page_for(app) {
        Some(page) => Reference::Software(page),
        None => Reference::Google(google_url(&app.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_fallback_encodes_only_the_app_name_and_linux() {
        let app = App {
            name: "Éditeur & Notes".into(), id: "local/private-directory/app".into(),
            source: Source::Local, version: "9.0".into(), icon: String::new(), desktop_file: None,
        };
        let found = reference_for(&app);
        assert!(matches!(found, Reference::Google(_)));
        assert_eq!(found.destination(),
            "https://www.google.com/search?q=%C3%89diteur%20%26%20Notes%20Linux");
    }

    #[test]
    fn catalog_match_requires_the_right_component_and_bundle_in_one_record() {
        let fixture = "Identifier: org.example.Editor [desktop-application]\nPackage: editor\n---\nIdentifier: org.example.Other [desktop-application]\nBundle: flatpak:app/org.example.Other/x86_64/stable";
        assert!(matches_catalog(fixture, "org.example.Editor", "Package: editor"));
        assert!(!matches_catalog(fixture, "org.example.Editor", "Bundle: flatpak:app/org.example.Other/x86_64/stable"));
        assert!(!matches_catalog(fixture, "org.example.Other", "Package: editor"));
        assert!(!matches_catalog(fixture, "org.example.Edit", "Package: editor"));
        assert!(!component_id("--help"));
        assert!(!component_id("app/org.example"));
    }

    #[test]
    fn software_arguments_open_details_without_installing() {
        assert_eq!(Page::Debian("editor".into()).argument(), "--details-pkg=editor");
        assert_eq!(Page::Flatpak("org.example.Editor".into()).argument(), "--details=org.example.Editor");
    }
}
