mod backend;
use backend::App;
use gtk::prelude::*;
use gtk::{glib, Align, Application, ApplicationWindow, Button, CheckButton, HeaderBar, IconSize,
          Label, ListBox, ListBoxRow, MessageDialog, MessageType, Orientation, PolicyType, ResponseType,
          ScrolledWindow, SearchEntry, SelectionMode};
use std::{cell::RefCell, process::ExitCode, rc::Rc};

#[derive(Default)]
struct State {
    apps: Vec<App>,
    shown: Vec<usize>,
    warnings: Vec<String>,
}

fn populate(state: &mut State, list: &ListBox, search: &SearchEntry, include_packages: &CheckButton,
            status: &Label, action: &Button) {
    list.children().iter().for_each(|c| list.remove(c));
    state.shown.clear();
    let query = search.text().to_lowercase();
    for (i, app) in state.apps.iter().enumerate() {
        if !app.has_launcher && !include_packages.is_active() { continue; }
        if !app.name.to_lowercase().contains(&query) && !app.id.to_lowercase().contains(&query)
            && !app.source.label().to_lowercase().contains(&query) { continue; }
        state.shown.push(i);
        let row = ListBoxRow::new();
        let content = gtk::Box::new(Orientation::Horizontal, 12);
        content.set_margin_top(9);
        content.set_margin_bottom(9);
        content.set_margin_start(12);
        content.set_margin_end(12);
        let icon = if app.icon.contains('/') || app.icon.is_empty() {
            "application-x-executable"
        } else { app.icon.as_str() };
        let image = gtk::Image::from_icon_name(Some(icon), IconSize::Dnd);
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

fn show_preview(window: &ApplicationWindow, app: &App) {
    let result = match backend::preview(app) {
        Ok(result) => result,
        Err(message) => { error(window, &message); return; }
    };
    let dlg = gtk::Dialog::with_buttons(Some("Vérifier la désinstallation"), Some(window),
        gtk::DialogFlags::MODAL, &[("Fermer", ResponseType::Cancel)]);
    dlg.set_default_size(635, 380);
    dlg.set_default_response(ResponseType::Cancel);
    if result.permitted {
        let button = dlg.add_button("Ouvrir la confirmation", ResponseType::Accept);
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
    let text = gtk::TextView::new();
    text.set_editable(false);
    text.set_cursor_visible(false);
    text.set_wrap_mode(gtk::WrapMode::WordChar);
    text.set_left_margin(8);
    text.set_right_margin(8);
    text.set_top_margin(8);
    text.buffer().expect("text buffer").set_text(&result.details);
    let scroll = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.add(&text);
    area.pack_start(&scroll, true, true, 0);
    gtk::prelude::WidgetExt::show_all(&dlg);
    let response = dlg.run();
    dlg.close();
    if response == ResponseType::Accept && result.permitted {
        match backend::terminal_command(app).spawn() {
            Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
            Err(message) => error(window, &format!("Impossible d’ouvrir GNOME Terminal : {message}")),
        }
    }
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
    let include = CheckButton::with_label("Inclure les paquets APT manuels sans raccourci");
    include.set_tooltip_text(Some("Par exemple, les outils installés en ligne de commande. Les paquets protégés restent bloqués."));
    root.pack_start(&search, false, false, 0);
    root.pack_start(&include, false, false, 0);
    let list = ListBox::new();
    list.set_selection_mode(SelectionMode::Single);
    let scroller = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
    scroller.set_shadow_type(gtk::ShadowType::In);
    scroller.add(&list);
    root.pack_start(&scroller, true, true, 0);
    let bottom = gtk::Box::new(Orientation::Horizontal, 8);
    let status = Label::new(None);
    status.set_halign(Align::Start);
    let action = Button::with_label("Vérifier le retrait…");
    action.style_context().add_class("suggested-action");
    bottom.pack_start(&status, true, true, 0);
    bottom.pack_end(&action, false, false, 0);
    root.pack_end(&bottom, false, false, 0);
    window.add(&root);

    let state = Rc::new(RefCell::new(State::default()));
    let render = {
        let (state, list, search, include, status, action) = (state.clone(), list.clone(),
              search.clone(), include.clone(), status.clone(), action.clone());
        move || populate(&mut state.borrow_mut(), &list, &search, &include, &status, &action)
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
    include.connect_toggled(move |_| render());
    let reload_click = reload.clone();
    refresh.connect_clicked(move |_| reload_click());
    let enabled = action.clone();
    list.connect_row_selected(move |_, row| enabled.set_sensitive(row.is_some()));
    let activate = action.clone();
    list.connect_row_activated(move |_, _| activate.clicked());
    let selected = list.clone();
    let action_window = window.clone();
    action.connect_clicked(move |_| {
        let Some(row) = selected.selected_row() else { return };
        let app = {
            let state = state.borrow();
            state.shown.get(row.index() as usize).and_then(|i| state.apps.get(*i)).cloned()
        };
        if let Some(app) = app { show_preview(&action_window, &app); }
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
        _ => { eprintln!("Usage : rustout [--version | --list | --preview IDENTIFIANT]"); return ExitCode::FAILURE; }
    }
    ExitCode::SUCCESS
}
