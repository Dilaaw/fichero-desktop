//! La fenêtre sur Mac : barre de titre fondue dans l'interface, menus, menu PDF du système.

use std::path::PathBuf;

use fichero::lang::Lang;
use muda::accelerator::Accelerator;
use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use objc2::msg_send;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSBundle, NSLocale, NSString, NSURL, NSURLBookmarkCreationOptions};
use tao::dpi::LogicalPosition;
use tao::event_loop::EventLoopProxy;
use tao::platform::macos::{WindowBuilderExtMacOS, WindowExtMacOS};
use tao::window::{Theme, Window, WindowBuilder};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtDarwin};

use crate::Ui;

pub fn data() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME")).join("Library/Application Support/Fichero")
}

/// macOS n'ouvre jamais deux fois la même app.
pub fn only_one() {}

pub fn context() -> WebContext {
    WebContext::default()
}

pub fn window(b: WindowBuilder) -> WindowBuilder {
    b.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
}

pub fn view(b: WebViewBuilder) -> WebViewBuilder {
    b.with_accept_first_mouse(true).with_traffic_light_inset(LogicalPosition::new(18.0, 28.0))
}

/// Position de la fenêtre : macOS la retient et la restaure lui-même.
pub fn dress(window: &Window, proxy: &EventLoopProxy<Ui>) {
    let proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let _ = proxy.send_event(Ui::Ipc(e.id().0.clone()));
    })));
    let ns_window = window.ns_window().cast::<AnyObject>();
    // SAFETY: `ns_window` est la NSWindow vivante de tao, et on est sur le fil principal.
    let _: bool = unsafe { msg_send![ns_window, setFrameAutosaveName: &*NSString::from_str("main")] };
}

/// Première langue des réglages du Mac, ou celle choisie pour cette app.
pub fn locale() -> String {
    NSLocale::preferredLanguages().firstObject().map(|l| l.to_string()).unwrap_or_default()
}

/// Barre de menus et entrée du menu PDF, dans la langue de l'app.
pub fn speak(lang: Lang) {
    let bar = menu(lang);
    bar.init_for_nsapp();
    // La barre de menus vit aussi longtemps que l'app.
    std::mem::forget(bar);
    // Si l'app a été déplacée, l'alias la suit.
    if service() == Some(true) {
        set_service(true, lang);
    }
}

pub fn set_theme(window: &Window, _: &WebView, theme: Option<Theme>) {
    window.set_theme(theme);
}

/// Un alias dans ce dossier ajoute Fichero au menu PDF de la fenêtre Imprimer de toutes les apps.
fn alias(lang: Lang) -> Option<PathBuf> {
    let name = if lang == Lang::Fr { "Imprimer avec Fichero" } else { "Print with Fichero" };
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/PDF Services").join(name))
}

fn bundle() -> Option<PathBuf> {
    let path = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
    path.extension().is_some_and(|e| e == "app").then_some(path)
}

pub fn service() -> Option<bool> {
    bundle()?;
    Some(alias(Lang::Fr)?.exists() || alias(Lang::En)?.exists())
}

pub fn set_service(on: bool, lang: Lang) {
    let Some(app) = bundle() else { return };
    for old in [alias(Lang::Fr), alias(Lang::En)].into_iter().flatten() {
        let _ = std::fs::remove_file(old);
    }
    let Some(alias) = alias(lang) else { return };
    if on {
        let _ = std::fs::create_dir_all(alias.parent().expect("dossier"));
        let url = |p: &PathBuf| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
        let kind = NSURLBookmarkCreationOptions::SuitableForBookmarkFile;
        if let Ok(data) = url(&app).bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(kind, None, None) {
            let _ = NSURL::writeBookmarkData_toURL_options_error(&data, &url(&alias), kind.0);
        }
    }
}

fn menu(lang: Lang) -> Menu {
    let t = |fr: &'static str, en: &'static str| if lang == Lang::Fr { fr } else { en };
    let item = |id: &str, text: &str, key: &str| {
        let key: Option<Accelerator> = (!key.is_empty()).then(|| key.parse().expect("raccourci"));
        MenuItem::with_id(id, text, true, key)
    };
    let line = PredefinedMenuItem::separator;
    let menu = Menu::new();
    let about = AboutMetadata { version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
    let app = Submenu::with_items(
        "Fichero",
        true,
        &[
            &PredefinedMenuItem::about(Some(t("À propos de Fichero", "About Fichero")), Some(about)),
            &line(),
            &item("settings", t("Réglages…", "Settings…"), "Cmd+,"),
            &line(),
            &PredefinedMenuItem::hide(Some(t("Masquer Fichero", "Hide Fichero"))),
            &PredefinedMenuItem::hide_others(Some(t("Masquer les autres", "Hide Others"))),
            &line(),
            &item("quit", t("Quitter Fichero", "Quit Fichero"), "Cmd+Q"),
        ],
    );
    let file = Submenu::with_items(
        t("Fichier", "File"),
        true,
        &[
            &item("new", t("Nouveau", "New"), "Cmd+N"),
            &item("open", t("Ouvrir…", "Open…"), "Cmd+O"),
            &line(),
            &item("home", t("Tous les documents", "All Documents"), "Cmd+Shift+O"),
            &line(),
            &item("export-pdf", t("Exporter en PDF…", "Export as PDF…"), "Cmd+E"),
            &item("export-png", t("Exporter en PNG…", "Export as PNG…"), "Cmd+Shift+E"),
            &line(),
            &item("print", t("Imprimer…", "Print…"), "Cmd+P"),
        ],
    );
    let edit = Submenu::with_items(
        t("Édition", "Edit"),
        true,
        &[
            &item("undo", t("Annuler", "Undo"), "Cmd+Z"),
            &item("redo", t("Rétablir", "Redo"), "Cmd+Shift+Z"),
            &line(),
            &PredefinedMenuItem::cut(Some(t("Couper", "Cut"))),
            &PredefinedMenuItem::copy(Some(t("Copier", "Copy"))),
            &PredefinedMenuItem::paste(Some(t("Coller", "Paste"))),
            &item("duplicate", t("Dupliquer", "Duplicate"), "Cmd+D"),
            &item("all", t("Tout sélectionner", "Select All"), "Cmd+A"),
        ],
    );
    let view = Submenu::with_items(
        t("Présentation", "View"),
        true,
        &[
            &item("zoom-in", t("Agrandir", "Zoom In"), "Cmd+="),
            &item("zoom-out", t("Réduire", "Zoom Out"), "Cmd+-"),
            &item("zoom-fit", t("Page entière", "Fit Page"), "Cmd+0"),
            &line(),
            &PredefinedMenuItem::fullscreen(Some(t("Plein écran", "Enter Full Screen"))),
        ],
    );
    let window = Submenu::with_items(
        t("Fenêtre", "Window"),
        true,
        &[&PredefinedMenuItem::minimize(Some(t("Réduire", "Minimize"))), &item("close", t("Fermer", "Close"), "Cmd+W")],
    );
    for m in [app, file, edit, view, window] {
        menu.append(&m.expect("menu")).expect("menu");
    }
    menu
}
