mod backend;
mod catalog;
mod local_apps;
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
            status: &Label, action: &Button) {
    list.children().iter().for_each(|c| list.remove(c));
    state.shown.clear();
    let query = search.text().to_lowercase();
    for (i, app) in state.apps.iter().enumerate() {
        if !app.name.to_lowercase().contains(&query) && !app.id.to_lowercase().contains(&query)
            && !app.source.label().to_lowercase().contains(&query) { continue; }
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
        let detail = if app.version.is_empty() { app.source.label().to_owned() } else {
            format!("{} · {}", app.source.label(), app.version)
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
    let warnings = if state.warnings.is_empty() { String::new() }
        else { format!(" · {} source(s) indisponible(s)", state.warnings.len()) };
    status.set_label(&format!("{} résultat(s){}", state.shown.len(), warnings));
    status.set_tooltip_text((!state.warnings.is_empty()).then(|| state.warnings.join("\n")).as_deref());
    action.set_sensitive(false);
}

fn error(window: &ApplicationWindow, message: &str) {
    let dlg = MessageDialog::new(Some(window), gtk::DialogFlags::MODAL, MessageType::Error,
                                 gtk::ButtonsType::Close, message);
    dlg.run();
    dlg.close();
}

fn preview_dialog(window: Option<&ApplicationWindow>, app: &App, result: &backend::Preview) -> (gtk::Dialog, CheckButton) {
    let title = if result.permitted { "Désinstaller cette application ?" }
        else { "Désinstallation bloquée" };
    let dlg = gtk::Dialog::with_buttons(Some(title), window, gtk::DialogFlags::MODAL,
        &[("Annuler", ResponseType::Cancel)]);
    dlg.set_default_size(580, -1);
    dlg.set_default_response(ResponseType::Cancel);
    if result.permitted {
        let button = dlg.add_button("Continuer vers la désinstallation", ResponseType::Accept);
        button.style_context().add_class("destructive-action");
    }
    let area = dlg.content_area();
    area.set_spacing(12);
    area.set_margin_top(16);
    area.set_margin_bottom(12);
    area.set_margin_start(16);
    area.set_margin_end(16);
    let summary = Label::new(Some(&format!("{} · {}", app.name, app.source.label())));
    summary.set_xalign(0.0);
    area.pack_start(&summary, false, false, 0);
    let explanation = if !result.permitted {
        if app.source == backend::Source::Local { "Ferme cette application avant de la retirer." }
        else { "Ce paquet ne peut pas être retiré seul ou a été protégé. Rien n’a été désinstallé." }
    } else if app.source == backend::Source::Local {
        "RustOut mettra l’exécutable et ses raccourcis à la corbeille. Les autres fichiers ne seront pas touchés."
    } else if app.source == backend::Source::Apt {
        "APT a vérifié que seul ce paquet serait retiré. En continuant, Debian demandera tes droits d’administrateur. Le retrait se fera réellement après ta confirmation dans le terminal."
    } else {
        "Flatpak ouvrira sa confirmation dans le terminal. Si tu acceptes, l’application sera réellement désinstallée. Ses données sont conservées par défaut."
    };
    let explanation = Label::new(Some(explanation));
    explanation.set_xalign(0.0);
    explanation.set_line_wrap(true);
    explanation.set_max_width_chars(60);
    area.pack_start(&explanation, false, false, 0);

    let data_label = match app.source {
        backend::Source::Apt => "Supprimer aussi la configuration système du paquet",
        backend::Source::Local => "Mettre aussi les données locales à la corbeille",
        _ => "Supprimer aussi les données et les réglages Flatpak",
    };
    let data = CheckButton::with_label(data_label);
    if result.permitted && (app.source != backend::Source::Local || !result.data_paths.is_empty()) {
        area.pack_start(&data, false, false, 0);
        let scope = match app.source {
            backend::Source::Apt => "La purge ne cherche pas dans tes dossiers personnels.".to_owned(),
            backend::Source::Local => format!("Dossiers concernés :\n{}", result.data_paths.join("\n")),
            _ => "Cela peut effacer tes préférences, comptes et fichiers internes à l’application.".to_owned(),
        };
        let scope = Label::new(Some(&scope));
        scope.set_xalign(0.0);
        scope.set_line_wrap(true);
        scope.set_max_width_chars(60);
        scope.style_context().add_class("dim-label");
        area.pack_start(&scope, false, false, 0);
    }

    let details = gtk::Expander::new(Some("Afficher les détails techniques"));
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

fn confirm_data(window: &ApplicationWindow, app: &App, plan: &backend::Preview) -> bool {
    let details = match app.source {
        backend::Source::Apt => "APT supprimera aussi la configuration système de ce paquet. Tes fichiers personnels ne sont pas inclus.".to_owned(),
        backend::Source::Local => format!("Ces dossiers seront mis à la corbeille :\n{}", plan.data_paths.join("\n")),
        _ => "Les données, réglages et permissions Flatpak de cette application seront supprimés. Cette opération est irréversible.".to_owned(),
    };
    let dlg = MessageDialog::new(Some(window), gtk::DialogFlags::MODAL, MessageType::Warning,
        gtk::ButtonsType::None, &format!("Supprimer aussi les données de {} ?", app.name));
    dlg.set_secondary_text(Some(&details));
    dlg.add_button("Annuler", ResponseType::Cancel);
    dlg.add_button("Oui, retirer aussi les données", ResponseType::Accept)
        .style_context().add_class("destructive-action");
    dlg.set_default_response(ResponseType::Cancel);
    let response = dlg.run();
    dlg.close();
    response == ResponseType::Accept
}

fn show_preview(window: &ApplicationWindow, app: &App) -> bool {
    let result = match backend::preview(app) {
        Ok(result) => result,
        Err(message) => { error(window, &message); return false; }
    };
    let (dlg, data_check) = preview_dialog(Some(window), app, &result);
    gtk::prelude::WidgetExt::show_all(&dlg);
    let response = dlg.run();
    let data = data_check.is_active();
    dlg.close();
    if response != ResponseType::Accept || !result.permitted { return false; }
    let fresh = match backend::removal_plan(app, data) {
        Ok(plan) if plan.permitted => plan,
        Ok(_) => { error(window, "Le plan de retrait a changé. Rien n’a été désinstallé."); return false; }
        Err(message) => { error(window, &message); return false; }
    };
    if data && !confirm_data(window, app, &fresh) { return false; }
    if app.source == backend::Source::Local {
        match local_apps::trash(&app.id, data, &fresh) {
            Ok(()) => return true,
            Err(message) => error(window, &message),
        }
    } else {
        match backend::terminal_command(app, data).spawn() {
            Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
            Err(message) => error(window, &format!("Impossible d’ouvrir GNOME Terminal : {message}")),
        }
    }
    false
}

fn build(application: &Application) {
    let window = ApplicationWindow::builder().application(application).title("RustOut")
        .default_width(780).default_height(610).build();
    let header = HeaderBar::new();
    header.set_title(Some("RustOut"));
    header.set_subtitle(Some("Désinstalleur Linux"));
    header.set_show_close_button(true);
    let refresh = Button::with_label("Actualiser");
    header.pack_end(&refresh);
    window.set_titlebar(Some(&header));

    let root = gtk::Box::new(Orientation::Vertical, 12);
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(18);
    root.set_margin_end(18);
    let search = SearchEntry::new();
    search.set_placeholder_text(Some("Rechercher par nom, paquet ou source…"));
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
    let action = Button::with_label("Désinstaller");
    action.style_context().add_class("suggested-action");
    bottom.pack_start(&status, true, true, 0);
    bottom.pack_end(&action, false, false, 0);
    let google = Button::with_label("Google it");
    google.set_no_show_all(true);
    google.set_tooltip_text(Some("Rechercher l’application sur Google dans le navigateur"));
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
    let software = Button::with_label("Voir dans la logithèque");
    software.set_no_show_all(true);
    bottom.pack_end(&software, false, false, 0);
    root.pack_end(&bottom, false, false, 0);
    window.add(&root);

    let state = Rc::new(RefCell::new(State::default()));
    let render = {
        let (state, list, search, status, action) = (state.clone(), list.clone(),
              search.clone(), status.clone(), action.clone());
        move || populate(&mut state.borrow_mut(), &list, &search, &status, &action)
    };
    let reload = {
        let (state, render) = (state.clone(), render.clone());
        move || {
            let (apps, warnings) = backend::inventory();
            { let mut state = state.borrow_mut(); state.apps = apps; state.warnings = warnings; }
            render();
        }
    };
    let typed = render.clone();
    search.connect_search_changed(move |_| typed());
    let reload_click = reload.clone();
    refresh.connect_clicked(move |_| reload_click());
    let enabled = action.clone();
    let selected_page = Rc::new(RefCell::new(None::<catalog::Reference>));
    let ticket = Rc::new(Cell::new(0_u64));
    let page_state = selected_page.clone();
    let list_state = state.clone();
    let link = software.clone();
    let fallback = google.clone();
    list.connect_row_selected(move |_, row| {
        enabled.set_sensitive(row.is_some());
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
                    error(&store_window, &format!("Impossible d’ouvrir la fiche ou la recherche : {message}"));
                }
            }
        });
    }
    let selected = list.clone();
    let action_window = window.clone();
    let after_remove = reload.clone();
    action.connect_clicked(move |_| {
        let Some(row) = selected.selected_row() else { return };
        let app = {
            let state = state.borrow();
            state.shown.get(row.index() as usize).and_then(|i| state.apps.get(*i)).cloned()
        };
        if let Some(app) = app { if show_preview(&action_window, &app) { after_remove(); } }
    });

    // Keep ownership of the window in GTK; select the search field on start.
    window.show_all();
    reload();
    search.grab_focus();
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            println!("RustOut {}", env!("CARGO_PKG_VERSION"));
        }
        [flag] if flag == "--list" => {
            let (apps, warnings) = backend::inventory();
            use std::io::Write;
            let mut out = std::io::stdout().lock();
            for app in apps {
                if let Err(e) = writeln!(out, "{}\t{}\t{}\t{}", app.source.label(), app.id, app.name, app.version) {
                    return if e.kind() == std::io::ErrorKind::BrokenPipe { ExitCode::SUCCESS }
                        else { eprintln!("{e}"); ExitCode::FAILURE };
                }
            }
            for warning in warnings { eprintln!("{warning}"); }
        }
        [flag, id] if flag == "--reference" => {
            let (apps, _) = backend::inventory();
            let matches: Vec<_> = apps.into_iter().filter(|a| a.id == *id).collect();
            if let [app] = matches.as_slice() {
                println!("{}", catalog::reference_for(app).destination());
                return ExitCode::SUCCESS;
            }
            return ExitCode::from(2);
        }
        [flag, id] if flag == "--catalog" => {
            let (apps, _) = backend::inventory();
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
            let (apps, _) = backend::inventory();
            let matches: Vec<_> = apps.into_iter().filter(|a| a.id == *id).collect();
            if let [app] = matches.as_slice() {
                match backend::preview(app) {
                    Ok(p) => { println!("{}", p.details); if !p.permitted { return ExitCode::from(2); } },
                    Err(e) => { eprintln!("{e}"); return ExitCode::FAILURE; }
                }
            } else {
                eprintln!("Identifiant absent ou ambigu ; utilise l’interface ou --list.");
                return ExitCode::FAILURE;
            }
        }
        [] => {
            let app = Application::builder().application_id("fr.andreabeyer.RustOut")
                .flags(gtk::gio::ApplicationFlags::NON_UNIQUE).build();
            app.connect_activate(build);
            return if app.run_with_args(&["rustout"]) == glib::ExitCode::SUCCESS { ExitCode::SUCCESS }
                else { ExitCode::FAILURE };
        }
        _ => { eprintln!("Usage : rustout [--version | --list | --preview IDENTIFIANT | --catalog IDENTIFIANT | --reference IDENTIFIANT]"); return ExitCode::FAILURE; }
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
            version: "1".into(), icon: String::new(),
        };
        for permitted in [true, false] {
            let result = backend::Preview { details: "Technical APT simulation".into(), permitted, data_paths: Vec::new() };
            let (dialog, data) = preview_dialog(None, &fixture, &result);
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
            assert!(labels.iter().all(|label| !label.contains("simulation")));
            if permitted {
                assert!(labels.iter().any(|label| label.contains("réellement après ta confirmation")));
            }
            dialog.close();
        }
    }
}
