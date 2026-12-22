mod backend;
mod catalog;
mod local_apps;
mod i18n;
mod theme;
use i18n::{Lang, Preference};
use backend::App;
use gtk::prelude::*;
use gtk::{glib, Align, Application, ApplicationWindow, Button, CheckButton, HeaderBar, IconSize,
          Label, ListBox, ListBoxRow, MessageDialog, MessageType, Orientation, PolicyType, ResponseType,
          ScrolledWindow, SearchEntry, SelectionMode};
use std::{cell::{Cell, RefCell}, process::ExitCode, rc::Rc, time::Duration};

const LIST_ICON_PX: i32 = 32;

fn list_icon(icon: &str) -> gtk::Image {
    let fallback = "application-x-executable";
    let icon = if icon.is_empty() || icon.contains('/') {
        fallback
    } else {
        icon
    };
    let image = gtk::Image::from_icon_name(Some(icon), IconSize::Dnd);
    image.set_pixel_size(LIST_ICON_PX);
    image.set_size_request(LIST_ICON_PX, LIST_ICON_PX);
    image.set_halign(Align::Center);
    image.set_valign(Align::Center);
    image
}

#[derive(Default)]
struct State {
    apps: Vec<App>,
    shown: Vec<usize>,
    warnings: Vec<String>,
}

fn populate(state: &mut State, list: &ListBox, search: &SearchEntry,
            status: &Label, action: &Button, lang: Lang) {
    list.children().iter().for_each(|c| list.remove(c));
    state.shown.clear();
    let query = search.text().to_lowercase();
    for (i, app) in state.apps.iter().enumerate() {
        if !app.name.to_lowercase().contains(&query) && !app.id.to_lowercase().contains(&query)
            && !app.source.label(lang).to_lowercase().contains(&query) { continue; }
        state.shown.push(i);
        let row = ListBoxRow::new();
        let content = gtk::Box::new(Orientation::Horizontal, 12);
        content.set_margin_top(9);
        content.set_margin_bottom(9);
        content.set_margin_start(12);
        content.set_margin_end(12);
        let image = list_icon(&app.icon);
        let app_data = gtk::Box::new(Orientation::Vertical, 3);
        let name = Label::new(Some(&app.name));
        name.set_xalign(0.0);
        let secondary = Label::new(Some(&app.id));
        secondary.set_xalign(0.0);
        secondary.set_ellipsize(gtk::pango::EllipsizeMode::End);
        secondary.style_context().add_class("dim-label");
        app_data.pack_start(&name, false, false, 0);
        app_data.pack_start(&secondary, false, false, 0);
        let detail = if app.version.is_empty() { app.source.label(lang).to_owned() } else {
            format!("{} · {}", app.source.label(lang), app.version)
        };
        let badge = Label::new(Some(&detail));
        badge.style_context().add_class("dim-label");
        content.pack_start(&image, false, false, 0);
        content.pack_start(&app_data, true, true, 0);
        content.pack_end(&badge, false, false, 0);
        row.add(&content);
        list.add(&row);
        row.show_all();
    }
    let n = state.shown.len();
    let w = state.warnings.len();
    let results = if n == 1 { lang.text("1 résultat", "1 result").to_owned() }
        else { localized!(lang, "{n} résultats", "{n} results") };
    let warnings = match w {
        0 => String::new(),
        1 => lang.text(" · 1 source indisponible", " · 1 source unavailable").to_owned(),
        _ => localized!(lang, " · {w} sources indisponibles", " · {w} sources unavailable"),
    };
    status.set_label(&format!("{results}{warnings}"));
    status.set_tooltip_text((!state.warnings.is_empty()).then(|| state.warnings.join("\n")).as_deref());
    action.set_sensitive(false);
}

fn error(window: &ApplicationWindow, message: &str, lang: Lang) {
    let dlg = MessageDialog::new(Some(window), gtk::DialogFlags::MODAL, MessageType::Error,
                                 gtk::ButtonsType::None, message);
    dlg.style_context().add_class("rustout-dialog");
    dlg.add_button(lang.text("Fermer", "Close"), ResponseType::Close);
    dlg.run();
    dlg.close();
}

fn preview_dialog(window: Option<&ApplicationWindow>, app: &App, result: &backend::Preview, lang: Lang) -> (gtk::Dialog, CheckButton) {
    let title = if result.permitted { lang.text("Désinstaller cette application ?", "Uninstall this application?") }
        else { lang.text("Désinstallation bloquée", "Uninstallation blocked") };
    let dlg = gtk::Dialog::with_buttons(Some(title), window, gtk::DialogFlags::MODAL,
        &[(lang.text("Annuler", "Cancel"), ResponseType::Cancel)]);
    dlg.style_context().add_class("rustout-dialog");
    dlg.set_default_size(580, -1);
    dlg.set_default_response(ResponseType::Cancel);
    if result.permitted {
        let button = dlg.add_button(lang.text("Continuer vers la désinstallation", "Continue to uninstall"), ResponseType::Accept);
        button.style_context().add_class("destructive-action");
    }
    let area = dlg.content_area();
    area.set_spacing(12);
    area.set_margin_top(16);
    area.set_margin_bottom(12);
    area.set_margin_start(16);
    area.set_margin_end(16);
    let summary = Label::new(Some(&format!("{} · {}", app.name, app.source.label(lang))));
    summary.set_xalign(0.0);
    area.pack_start(&summary, false, false, 0);
    let explanation = if !result.permitted {
        if app.source == backend::Source::Local { lang.text("Ferme cette application avant de la retirer.", "Close this application before uninstalling it.") }
        else { lang.text("Ce paquet ne peut pas être retiré seul ou a été protégé. Rien n’a été désinstallé.", "This package is protected or cannot be removed on its own. Nothing was uninstalled.") }
    } else if app.source == backend::Source::Local {
        lang.text("RustOut mettra l’exécutable et ses raccourcis à la corbeille. Les autres fichiers ne seront pas touchés.", "RustOut will move the application files and their shortcuts to the trash. Other files will not be touched.")
    } else if app.source == backend::Source::Apt {
        lang.text("APT a vérifié que seul ce paquet serait retiré. En continuant, le système demandera tes droits d’administrateur. Le retrait se fera réellement après ta confirmation dans le terminal.", "APT verified that only this package would be removed. The system will ask for administrator permission. The package will be removed only after you confirm in the terminal.")
    } else {
        lang.text("Flatpak ouvrira sa confirmation dans le terminal. Si tu acceptes, l’application sera réellement désinstallée. Ses données sont conservées par défaut.", "Flatpak will ask for confirmation in the terminal. The application will be uninstalled only if you confirm. Its data is kept by default.")
    };
    let explanation = Label::new(Some(explanation));
    explanation.set_xalign(0.0);
    explanation.set_line_wrap(true);
    explanation.set_max_width_chars(60);
    area.pack_start(&explanation, false, false, 0);

    let data_label = match app.source {
        backend::Source::Apt => lang.text("Supprimer aussi la configuration système du paquet", "Also remove the package’s system configuration"),
        backend::Source::Local => lang.text("Mettre aussi les données locales à la corbeille", "Also move local application data to the trash"),
        _ => lang.text("Supprimer aussi les données et les réglages Flatpak", "Also delete Flatpak data and settings"),
    };
    let data = CheckButton::with_label(data_label);
    if result.permitted && (app.source != backend::Source::Local || !result.data_paths.is_empty()) {
        area.pack_start(&data, false, false, 0);
        let scope = match app.source {
            backend::Source::Apt => lang.text("La purge ne cherche pas dans tes dossiers personnels.", "Purging does not touch files in your home folder.").to_owned(),
            backend::Source::Local => format!("Dossiers concernés :\n{}", result.data_paths.join("\n")),
            _ => lang.text("Cela peut effacer tes préférences, comptes et fichiers internes à l’application.", "This can delete preferences, accounts and files stored by the application.").to_owned(),
        };
        let scope = Label::new(Some(&scope));
        scope.set_xalign(0.0);
        scope.set_line_wrap(true);
        scope.set_max_width_chars(60);
        scope.style_context().add_class("dim-label");
        area.pack_start(&scope, false, false, 0);
    }

    let details = gtk::Expander::new(Some(lang.text("Afficher les détails techniques", "Show technical details")));
    let text = gtk::TextView::new();
    text.set_editable(false);
    text.set_cursor_visible(false);
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    text.set_left_margin(8);
    text.set_right_margin(8);
    text.set_top_margin(8);
    text.buffer().expect("text buffer").set_text(&result.details);
    let scroll = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_min_content_height(220);
    scroll.add(&text);
    details.add(&scroll);
    area.pack_start(&details, false, false, 0);
    (dlg, data)
}

fn confirm_data(window: &ApplicationWindow, app: &App, plan: &backend::Preview, lang: Lang) -> bool {
    let details = match app.source {
        backend::Source::Apt => lang.text("APT supprimera aussi la configuration système de ce paquet. Tes fichiers personnels ne sont pas inclus.", "APT will also remove the package’s system configuration. Personal files are not included.").to_owned(),
        backend::Source::Local => format!("Ces dossiers seront mis à la corbeille :\n{}", plan.data_paths.join("\n")),
        _ => lang.text("Les données, réglages et permissions Flatpak de cette application seront supprimés. Cette opération est irréversible.", "This application’s Flatpak data, settings and permissions will be deleted. This cannot be undone.").to_owned(),
    };
    let dlg = MessageDialog::new(Some(window), gtk::DialogFlags::MODAL, MessageType::Warning,
        gtk::ButtonsType::None, &localized!(lang, "Supprimer aussi les données de {} ?", "Also remove data for {}?", app.name));
    dlg.style_context().add_class("rustout-dialog");
    dlg.set_secondary_text(Some(&details));
    dlg.add_button(lang.text("Annuler", "Cancel"), ResponseType::Cancel);
    dlg.add_button(lang.text("Oui, retirer aussi les données", "Yes, also remove the data"), ResponseType::Accept)
        .style_context().add_class("destructive-action");
    dlg.set_default_response(ResponseType::Cancel);
    let response = dlg.run();
    dlg.close();
    response == ResponseType::Accept
}

fn show_preview(window: &ApplicationWindow, app: &App, lang: Lang) -> bool {
    let result = match backend::preview(app, lang) {
        Ok(result) => result,
        Err(message) => { error(window, &message, lang); return false; }
    };
    let (dlg, data_check) = preview_dialog(Some(window), app, &result, lang);
    gtk::prelude::WidgetExt::show_all(&dlg);
    let response = dlg.run();
    let data = data_check.is_active();
    dlg.close();
    if response != ResponseType::Accept || !result.permitted { return false; }
    let fresh = match backend::removal_plan(app, data, lang) {
        Ok(plan) if plan.permitted => plan,
        Ok(_) => { error(window, lang.text("Le plan de retrait a changé. Rien n’a été désinstallé.", "The removal plan changed. Nothing was uninstalled."), lang); return false; }
        Err(message) => { error(window, &message, lang); return false; }
    };
    if data && !confirm_data(window, app, &fresh, lang) { return false; }
    if app.source == backend::Source::Local {
        match local_apps::trash(&app.id, data, &fresh, lang) {
            Ok(()) => return true,
            Err(message) => error(window, &message, lang),
        }
    } else {
        match backend::terminal_command(app, data, lang).spawn() {
            Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
            Err(message) => error(window, &localized!(lang, "Impossible d’ouvrir GNOME Terminal : {message}", "Could not open GNOME Terminal: {message}"), lang),
        }
    }
    false
}

fn build(application: &Application, preference: Preference) {
    let lang = preference.language();
    let window = ApplicationWindow::builder().application(application).title("RustOut")
        .default_width(780).default_height(610).build();
    window.style_context().add_class("rustout-window");
    let header = HeaderBar::new();
    header.set_title(Some("RustOut"));
    header.set_subtitle(Some(lang.text("Désinstalleur Linux", "Linux Uninstaller")));
    header.set_show_close_button(true);
    let refresh = Button::with_label(lang.text("Actualiser", "Refresh"));
    header.pack_end(&refresh);
    let languages = gtk::ComboBoxText::new();
    let language_label = lang.text("Langue", "Language");
    languages.set_tooltip_text(Some(language_label));
    if let Some(accessible) = languages.accessible() {
        accessible.set_name(language_label);
    }
    languages.append(Some("system"), lang.text("Langue du système", "System language"));
    languages.append(Some("fr"), "Français");
    languages.append(Some("en"), "English");
    languages.set_active_id(Some(preference.id()));
    header.pack_end(&languages);
    let weak_app = application.downgrade();
    let weak_window = window.downgrade();
    languages.connect_changed(move |combo| {
        let Some(id) = combo.active_id() else { return };
        let next = Preference::from_id(&id);
        if next == preference { return; }
        let (Some(app), Some(window)) = (weak_app.upgrade(), weak_window.upgrade()) else { return };
        if let Err(message) = next.save() {
            combo.set_active_id(Some(preference.id()));
            error(&window, &localized!(lang, "Impossible d’enregistrer la langue : {message}",
                "Could not save your language: {message}"), lang);
            return;
        }
        build(&app, next);
        window.close();
    });
    window.set_titlebar(Some(&header));

    let root = gtk::Box::new(Orientation::Vertical, 12);
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(18);
    root.set_margin_end(18);
    let search = SearchEntry::new();
    search.set_placeholder_text(Some(lang.text("Rechercher par nom, paquet ou source…", "Search by name, package or source…")));
    root.pack_start(&search, false, false, 0);
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::Single);
    list.set_activate_on_single_click(false);
    let scroller = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
    scroller.set_shadow_type(gtk::ShadowType::In);
    scroller.add(&list);
    root.pack_start(&scroller, true, true, 0);
    let bottom = gtk::Box::new(Orientation::Horizontal, 8);
    let status = Label::new(None);
    status.set_halign(Align::Start);
    let action = Button::with_label(lang.text("Désinstaller", "Uninstall"));
    action.style_context().add_class("suggested-action");
    bottom.pack_start(&status, true, true, 0);
    bottom.pack_end(&action, false, false, 0);
    let open = Button::with_label(lang.text("Ouvrir", "Open"));
    open.set_sensitive(false);
    open.set_tooltip_text(Some(lang.text("Lancer l’application sélectionnée", "Launch the selected application")));
    bottom.pack_end(&open, false, false, 0);
    let google = Button::with_label("Google it");
    google.set_no_show_all(true);
    google.set_tooltip_text(Some(lang.text("Rechercher l’application sur Google dans le navigateur", "Search Google for this application in your browser")));
    let google_icon = gtk::gdk_pixbuf::PixbufLoader::with_type("svg").ok().and_then(|loader| {
        loader.set_size(18, 18);
        loader.write(include_bytes!("../assets/google-g.svg")).ok()?;
        loader.close().ok()?;
        loader.pixbuf()
    }).map(|pixbuf| gtk::Image::from_pixbuf(Some(&pixbuf)))
      .unwrap_or_else(|| gtk::Image::from_icon_name(Some("system-search-symbolic"), IconSize::Button));
    google.set_image(Some(&google_icon));
    google.set_always_show_image(true);
    bottom.pack_end(&google, false, false, 0);
    let software = Button::with_label(lang.text("Voir dans la logithèque", "View in Software"));
    software.set_no_show_all(true);
    bottom.pack_end(&software, false, false, 0);
    root.pack_end(&bottom, false, false, 0);
    window.add(&root);

    let state = Rc::new(RefCell::new(State::default()));
    let render = {
        let (state, list, search, status, action) = (state.clone(), list.clone(),
              search.clone(), status.clone(), action.clone());
        move || populate(&mut state.borrow_mut(), &list, &search, &status, &action, lang)
    };
    let reload = {
        let (state, render) = (state.clone(), render.clone());
        move || {
            let (apps, warnings) = backend::inventory(lang);
            { let mut state = state.borrow_mut(); state.apps = apps; state.warnings = warnings; }
            render();
        }
    };
    let typed = render.clone();
    search.connect_search_changed(move |_| typed());
    let reload_click = reload.clone();
    refresh.connect_clicked(move |_| reload_click());
    let enabled = action.clone();
    let open_enabled = open.clone();
    let selected_page = Rc::new(RefCell::new(None::<catalog::Reference>));
    let ticket = Rc::new(Cell::new(0_u64));
    let page_state = selected_page.clone();
    let list_state = state.clone();
    let link = software.clone();
    let fallback = google.clone();
    list.connect_row_selected(move |_, row| {
        enabled.set_sensitive(row.is_some());
        open_enabled.set_sensitive(false);
        link.hide();
        fallback.hide();
        *page_state.borrow_mut() = None;
        let current = ticket.get().wrapping_add(1);
        ticket.set(current);
        let Some(row) = row else { return };
        let app = list_state.try_borrow().ok().and_then(|state| {
            let i = *state.shown.get(row.index() as usize)?;
            state.apps.get(i).cloned()
        });
        let Some(app) = app else { return };
        open_enabled.set_sensitive(true);
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = send.send(catalog::reference_for(&app)); });
        let (link, fallback, page_state, ticket) =
            (link.clone(), fallback.clone(), page_state.clone(), ticket.clone());
        glib::timeout_add_local(Duration::from_millis(40), move || {
            if ticket.get() != current { return glib::ControlFlow::Break; }
            match receive.try_recv() {
                Ok(reference) => {
                    match &reference {
                        catalog::Reference::Software(_) => link.show(),
                        catalog::Reference::Google(_) => fallback.show(),
                    }
                    *page_state.borrow_mut() = Some(reference);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                _ => {}
            }
            glib::ControlFlow::Break
        });
    });
    for button in [&software, &google] {
        let store_window = window.clone();
        let selection = selected_page.clone();
        button.connect_clicked(move |_| {
            if let Some(reference) = selection.borrow().as_ref() {
                if let Err(message) = reference.open() {
                    error(&store_window, &localized!(lang, "Impossible d’ouvrir la fiche ou la recherche : {message}", "Could not open the software listing or search: {message}"), lang);
                }
            }
        });
    }
    let selection = move || {
        let index = list.selected_row()?.index() as usize;
        let state = state.borrow();
        state.apps.get(*state.shown.get(index)?).cloned()
    };
    let launch_selection = selection.clone();
    let open_window = window.downgrade();
    open.connect_clicked(move |_| {
        let (Some(app), Some(window)) = (launch_selection(), open_window.upgrade()) else { return };
        if let Err(message) = backend::launch(&app, lang) {
            error(&window, &localized!(lang, "Impossible d’ouvrir {} : {message}",
                "Could not open {}: {message}", app.name), lang);
        }
    });
    let action_window = window.clone();
    let after_remove = reload.clone();
    action.connect_clicked(move |_| {
        if let Some(app) = selection() {
            if show_preview(&action_window, &app, lang) { after_remove(); }
        }
    });

    // Keep ownership of the window in GTK; select the search field on start.
    window.show_all();
    reload();
    search.grab_focus();
}

fn main() -> ExitCode {
    let preference = Preference::load();
    let lang = preference.language();
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            println!("RustOut {}", env!("CARGO_PKG_VERSION"));
        }
        [flag] if flag == "--list" => {
            let (apps, warnings) = backend::inventory(lang);
            use std::io::Write;
            let mut out = std::io::stdout().lock();
            for app in apps {
                if let Err(e) = writeln!(out, "{}\t{}\t{}\t{}", app.source.label(lang), app.id, app.name, app.version) {
                    return if e.kind() == std::io::ErrorKind::BrokenPipe { ExitCode::SUCCESS }
                        else { eprintln!("{e}"); ExitCode::FAILURE };
                }
            }
            for warning in warnings { eprintln!("{warning}"); }
        }
        [flag, id] if flag == "--reference" => {
            let (apps, _) = backend::inventory(lang);
            let matches: Vec<_> = apps.into_iter().filter(|a| a.id == *id).collect();
            if let [app] = matches.as_slice() {
                println!("{}", catalog::reference_for(app).destination());
                return ExitCode::SUCCESS;
            }
            return ExitCode::from(2);
        }
        [flag, id] if flag == "--catalog" => {
            let (apps, _) = backend::inventory(lang);
            let matches: Vec<_> = apps.into_iter().filter(|a| a.id == *id).collect();
            if let [app] = matches.as_slice() {
                if let Some(page) = catalog::page_for(app) {
                    println!("{}", page.argument());
                    return ExitCode::SUCCESS;
                }
            }
            return ExitCode::from(2);
        }
        [flag, id] if flag == "--preview" => {
            let (apps, _) = backend::inventory(lang);
            let matches: Vec<_> = apps.into_iter().filter(|a| a.id == *id).collect();
            if let [app] = matches.as_slice() {
                match backend::preview(app, lang) {
                    Ok(p) => { println!("{}", p.details); if !p.permitted { return ExitCode::from(2); } },
                    Err(e) => { eprintln!("{e}"); return ExitCode::FAILURE; }
                }
            } else {
                eprintln!("{}", lang.text("Identifiant absent ou ambigu ; utilise l’interface ou --list.", "Missing or ambiguous identifier. Use the app or --list."));
                return ExitCode::FAILURE;
            }
        }
        [] => {
            let app = Application::builder().application_id("fr.andreabeyer.RustOut")
                .flags(gtk::gio::ApplicationFlags::NON_UNIQUE).build();
            app.connect_startup(theme::install);
            app.connect_activate(move |app| build(app, Preference::load()));
            return if app.run_with_args(&["rustout"]) == glib::ExitCode::SUCCESS { ExitCode::SUCCESS }
                else { ExitCode::FAILURE };
        }
        _ => { eprintln!("{}", lang.text("Usage : rustout [--version | --list | --preview IDENTIFIANT | --catalog IDENTIFIANT | --reference IDENTIFIANT]", "Usage: rustout [--version | --list | --preview IDENTIFIER | --catalog IDENTIFIER | --reference IDENTIFIER]")); return ExitCode::FAILURE; }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    #[test]
    #[ignore = "requires a GTK display"]
    fn list_icons_share_the_same_logical_size() {
        gtk::init().expect("test display must initialize GTK");
        for name in ["folder", "application-x-executable", "package-x-generic", ""] {
            let image = list_icon(name);
            image.show();
            assert_eq!(image.pixel_size(), LIST_ICON_PX);
            assert_eq!(image.preferred_width(), (LIST_ICON_PX, LIST_ICON_PX));
            assert_eq!(image.preferred_height(), (LIST_ICON_PX, LIST_ICON_PX));
        }
    }
}

#[cfg(test)]
mod confirmation_tests {
    use super::*;

    #[test]
    #[ignore = "requires a GTK display"]
    fn technical_preview_stays_collapsed_and_blocked_plans_have_no_action() {
        gtk::init().expect("test display must initialize GTK");
        let fixture = App {
            name: "Fixture".into(), id: "fixture".into(), source: backend::Source::Apt,
            version: "1".into(), icon: String::new(), desktop_file: None,
        };
        for permitted in [true, false] {
            let result = backend::Preview { details: "Technical APT simulation".into(), permitted, data_paths: Vec::new() };
            for lang in [Lang::Fr, Lang::En] {
                let (dialog, data) = preview_dialog(None, &fixture, &result, lang);
                assert_eq!(dialog.title().as_deref(), Some(if permitted {
                    lang.text("Désinstaller cette application ?", "Uninstall this application?")
                } else { lang.text("Désinstallation bloquée", "Uninstallation blocked") }));
                assert_eq!(dialog.default_widget().and_downcast::<Button>().and_then(|b| b.label()).as_deref(),
                    Some(lang.text("Annuler", "Cancel")));
                assert!(!data.is_active());
                assert_eq!(dialog.widget_for_response(ResponseType::Accept).is_some(), permitted);
                let area = dialog.content_area();
                let expander = area.children().into_iter()
                    .find_map(|child| child.downcast::<gtk::Expander>().ok())
                    .expect("technical details section exists");
                assert!(!expander.is_expanded());
                let labels: Vec<_> = area.children().into_iter()
                    .filter_map(|child| child.downcast::<Label>().ok())
                    .map(|label| label.text().to_string()).collect();
                assert!(labels.iter().all(|label| !label.contains("simulation") && !label.contains("Debian")));
                assert!(labels.iter().any(|label| label == "Fixture · APT"));
                if permitted {
                    assert!(labels.iter().any(|label| label.contains(lang.text("le système demandera tes droits", "The system will ask for administrator permission"))));
                    assert!(labels.iter().any(|label| label.contains(lang.text("réellement après ta confirmation", "only after you confirm"))));
                }
                dialog.close();
            }
        }
    }
}

#[cfg(test)]
mod language_ui_tests {
    use super::*;

    #[test]
    #[ignore = "requires a GTK display and a disposable config directory"]
    fn selector_switches_languages_and_saves_the_choice() {
        let config = std::path::PathBuf::from(std::env::var_os("RUSTOUT_TEST_CONFIG_DIR")
            .expect("provide a new temporary config directory"));
        assert_eq!(config, glib::user_config_dir());
        assert!(!config.join("rustout").exists(), "test requires an empty config directory");
        gtk::init().expect("test display must initialize GTK");
        let app = Application::builder().application_id("fr.andreabeyer.RustOut.Test")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE).build();
        app.register(gtk::gio::Cancellable::NONE).unwrap();
        build(&app, Preference::Fr);

        let combo = |lang: Lang| {
            let window = app.active_window().unwrap();
            let header = window.titlebar().and_downcast::<HeaderBar>().unwrap();
            assert_eq!(header.subtitle().as_deref(), Some(lang.text("Désinstalleur Linux", "Linux Uninstaller")));
            header.children().into_iter()
                .find_map(|widget| widget.downcast::<gtk::ComboBoxText>().ok()).unwrap()
        };
        combo(Lang::Fr).set_active_id(Some("en"));
        assert_eq!(Preference::load(), Preference::En);
        combo(Lang::En).set_active_id(Some("fr"));
        assert_eq!(Preference::load(), Preference::Fr);
        combo(Lang::Fr).set_active_id(Some("system"));
        assert_eq!(Preference::load(), Preference::System);
        assert_eq!(combo(Preference::System.language()).active_id().as_deref(), Some("system"));
        while glib::MainContext::default().iteration(false) {}
        assert_eq!(app.windows().len(), 1);
        app.active_window().unwrap().close();
    }
}

#[cfg(test)]
mod open_ui_tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, thread, time::Instant};

    #[test]
    #[ignore = "requires a GTK display and an empty disposable home"]
    fn open_button_launches_only_the_selected_app() {
        let home = PathBuf::from(std::env::var_os("RUSTOUT_TEST_HOME")
            .expect("provide a disposable home"));
        assert_eq!(home, glib::home_dir());
        assert!(!home.join(".local").exists());
        let binary = home.join(".local/bin/rustout-test-fixture");
        let desktop = home.join(".local/share/applications/rustout-test-fixture.desktop");
        fs::create_dir_all(binary.parent().unwrap()).unwrap();
        fs::create_dir_all(desktop.parent().unwrap()).unwrap();
        fs::write(&binary, "#!/bin/sh\nprintf launched > \"$HOME/rustout-test-opened\"\n").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(desktop, format!(
            "[Desktop Entry]\nType=Application\nName=RustOut Test Fixture\nExec={}\n",
            binary.display())).unwrap();
        let marker = home.join("rustout-test-opened");

        gtk::init().unwrap();
        let app = Application::builder().application_id("fr.andreabeyer.RustOut.OpenTest")
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE).build();
        app.register(gtk::gio::Cancellable::NONE).unwrap();
        build(&app, Preference::Fr);
        let window = app.active_window().unwrap();
        let root = window.child().and_downcast::<gtk::Box>().unwrap();
        let children = root.children();
        let search = children[0].clone().downcast::<SearchEntry>().unwrap();
        let list = children[1].clone().downcast::<ScrolledWindow>().unwrap().child()
            .and_downcast::<gtk::Viewport>().unwrap().child().and_downcast::<ListBox>().unwrap();
        let bottom = children[2].clone().downcast::<gtk::Box>().unwrap();
        let button = |label: &str| bottom.children().into_iter()
            .filter_map(|widget| widget.downcast::<Button>().ok())
            .find(|b| b.label().as_deref() == Some(label)).unwrap();
        let open = button("Ouvrir");
        let google = button("Google it");
        let remove = button("Désinstaller");
        assert!(!open.is_sensitive());
        search.set_text("RustOut Test Fixture");
        let wait_until = |ready: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while Instant::now() < end {
                while glib::MainContext::default().iteration(false) {}
                if ready() { return; }
                thread::sleep(Duration::from_millis(20));
            }
            panic!("expected GTK or fixture state did not arrive");
        };
        wait_until(&|| list.children().len() == 1);
        list.select_row(list.row_at_index(0).as_ref());
        wait_until(&|| google.is_visible() && google.allocation().x() < open.allocation().x()
            && open.allocation().x() < remove.allocation().x());
        assert!(open.is_sensitive());
        assert!(!marker.exists());
        open.emit_clicked();
        wait_until(&|| marker.exists());
        assert_eq!(fs::read_to_string(marker).unwrap(), "launched");
        assert!(binary.is_file());
        list.unselect_all();
        assert!(!open.is_sensitive());
        window.close();
    }
}
