use gtk::{gio, prelude::*};

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "color-scheme";

fn follows_dark(scheme: &str, native_dark: bool) -> bool {
    match scheme {
        "prefer-dark" => true,
        "prefer-light" => false,
        _ => native_dark,
    }
}

fn settings() -> Option<gio::Settings> {
    let source = gio::SettingsSchemaSource::default()?;
    let schema = source.lookup(SCHEMA, true)?;
    schema.has_key(KEY).then(|| gio::Settings::new_full(&schema, None::<&gio::SettingsBackend>, None))
}

pub fn install(app: &gtk::Application) {
    // Desktop settings are read only. Keep vanilla GTK as the fallback.
    let (Some(screen), Some(gtk_settings)) = (gtk::gdk::Screen::default(), gtk::Settings::default()) else { return };
    let provider = gtk::CssProvider::new();
    if let Err(error) = provider.load_from_data(include_bytes!("dark.css")) {
        eprintln!("RustOut dark theme: {error}");
        return;
    }
    let initial_preference = gtk_settings.is_gtk_application_prefer_dark_theme();
    let desktop = settings();
    let current_scheme = {
        let desktop = desktop.as_ref().map(|settings| settings.downgrade());
        move || desktop.as_ref().and_then(|settings| settings.upgrade())
            .map(|s| s.string(KEY).to_string()).unwrap_or_default()
    };
    let apply = move |gtk_settings: &gtk::Settings, scheme: &str| {
        let theme = gtk_settings.gtk_theme_name().unwrap_or_default().to_ascii_lowercase();
        let high_contrast = theme.contains("highcontrast") || theme.contains("high-contrast");
        let dark = follows_dark(scheme, initial_preference || theme.ends_with("-dark"));
        gtk::StyleContext::remove_provider_for_screen(&screen, &provider);
        if !high_contrast {
            gtk_settings.set_gtk_application_prefer_dark_theme(dark);
            if dark {
                gtk::StyleContext::add_provider_for_screen(&screen, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            }
        }
    };
    apply(&gtk_settings, &current_scheme());
    let theme_changed = apply.clone();
    gtk_settings.connect_gtk_theme_name_notify(move |s| theme_changed(s, &current_scheme()));
    if let Some(desktop) = desktop {
        let id = desktop.connect_changed(Some(KEY), move |s, _| apply(&gtk_settings, &s.string(KEY)));
        app.connect_shutdown(move |_| desktop.block_signal(&id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_system_choices_override_the_native_default() {
        assert!(follows_dark("prefer-dark", false));
        assert!(!follows_dark("prefer-light", true));
        assert!(follows_dark("default", true));
        assert!(!follows_dark("default", false));
    }
}
