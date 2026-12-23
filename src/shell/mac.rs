//! La fenêtre sur Mac : barre de titre fondue dans l'interface, menus, menu PDF du système.

use std::path::PathBuf;

use muda::accelerator::Accelerator;
use muda::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use objc2::msg_send;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSBundle, NSString, NSURL, NSURLBookmarkCreationOptions};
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

/// Menus, et position de la fenêtre : macOS la retient et la restaure lui-même.
pub fn dress(window: &Window, proxy: &EventLoopProxy<Ui>) {
    let bar = menu();
    bar.init_for_nsapp();
    // La barre de menus vit aussi longtemps que l'app.
    std::mem::forget(bar);
    let proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let _ = proxy.send_event(Ui::Ipc(e.id().0.clone()));
    })));
    let ns_window = window.ns_window().cast::<AnyObject>();
    // SAFETY: `ns_window` est la NSWindow vivante de tao, et on est sur le fil principal.
    let _: bool = unsafe { msg_send![ns_window, setFrameAutosaveName: &*NSString::from_str("main")] };
    // Si l'app a été déplacée, l'alias la suit.
    if service() == Some(true) {
        set_service(true);
    }
}

pub fn set_theme(window: &Window, _: &WebView, theme: Option<Theme>) {
    window.set_theme(theme);
}

/// Un alias dans ce dossier ajoute Fichero au menu PDF de la fenêtre Imprimer de toutes les apps.
fn alias() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/PDF Services/Imprimer avec Fichero"))
}

fn bundle() -> Option<PathBuf> {
    let path = PathBuf::from(NSBundle::mainBundle().bundlePath().to_string());
    path.extension().is_some_and(|e| e == "app").then_some(path)
}

pub fn service() -> Option<bool> {
    bundle()?;
    Some(alias()?.exists())
}

pub fn set_service(on: bool) {
    let (Some(alias), Some(app)) = (alias(), bundle()) else { return };
    let _ = std::fs::remove_file(&alias);
    if on {
        let _ = std::fs::create_dir_all(alias.parent().expect("dossier"));
        let url = |p: &PathBuf| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
        let kind = NSURLBookmarkCreationOptions::SuitableForBookmarkFile;
        if let Ok(data) = url(&app).bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(kind, None, None) {
            let _ = NSURL::writeBookmarkData_toURL_options_error(&data, &url(&alias), kind.0);
        }
    }
}

fn menu() -> Menu {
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
            &PredefinedMenuItem::about(Some("À propos de Fichero"), Some(about)),
            &line(),
            &item("settings", "Réglages…", "Cmd+,"),
            &line(),
            &PredefinedMenuItem::hide(Some("Masquer Fichero")),
            &PredefinedMenuItem::hide_others(Some("Masquer les autres")),
            &line(),
            &item("quit", "Quitter Fichero", "Cmd+Q"),
        ],
    );
    let file = Submenu::with_items(
        "Fichier",
        true,
        &[
            &item("new", "Nouveau", "Cmd+N"),
            &item("open", "Ouvrir…", "Cmd+O"),
            &line(),
            &item("home", "Tous les documents", "Cmd+Shift+O"),
            &line(),
            &item("export-pdf", "Exporter en PDF…", "Cmd+E"),
            &item("export-png", "Exporter en PNG…", "Cmd+Shift+E"),
            &line(),
            &item("print", "Imprimer…", "Cmd+P"),
        ],
    );
    let edit = Submenu::with_items(
        "Édition",
        true,
        &[
            &item("undo", "Annuler", "Cmd+Z"),
            &item("redo", "Rétablir", "Cmd+Shift+Z"),
            &line(),
            &PredefinedMenuItem::cut(Some("Couper")),
            &PredefinedMenuItem::copy(Some("Copier")),
            &PredefinedMenuItem::paste(Some("Coller")),
            &item("duplicate", "Dupliquer", "Cmd+D"),
            &item("all", "Tout sélectionner", "Cmd+A"),
        ],
    );
    let view = Submenu::with_items(
        "Présentation",
        true,
        &[
            &item("zoom-in", "Agrandir", "Cmd+="),
            &item("zoom-out", "Réduire", "Cmd+-"),
            &item("zoom-fit", "Page entière", "Cmd+0"),
            &line(),
            &PredefinedMenuItem::fullscreen(Some("Plein écran")),
        ],
    );
    let window = Submenu::with_items(
        "Fenêtre",
        true,
        &[&PredefinedMenuItem::minimize(Some("Réduire")), &item("close", "Fermer", "Cmd+W")],
    );
    for m in [app, file, edit, view, window] {
        menu.append(&m.expect("menu")).expect("menu");
    }
    menu
}
