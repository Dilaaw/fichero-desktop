//! La fenêtre sous Windows : barre de titre aux couleurs de l'interface, une seule instance.

use std::path::PathBuf;

use fichero::lang::Lang;
use tao::dpi::PhysicalPosition;
use tao::event_loop::EventLoopProxy;
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Theme, Window, WindowBuilder};
use windows::System::UserProfile::GlobalizationPreferences;
use windows::Win32::Foundation::{COLORREF, ERROR_ALREADY_EXISTS, GetLastError, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsWindowVisible, SPI_GETWORKAREA, SW_RESTORE, SetForegroundWindow, ShowWindow, SystemParametersInfoW,
};
use windows::core::w;
use wry::{ScrollBarStyle, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use crate::Ui;

fn folder(variable: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(variable).expect("profil Windows")).join("Fichero")
}

pub fn data() -> PathBuf {
    folder("APPDATA")
}

/// Deux instances se disputeraient l'imprimante : la seconde ramène la première devant et s'arrête.
/// Si la première est fermée mais finit d'imprimer, la seconde attend son tour.
pub fn only_one() {
    // SAFETY: appels Windows sans pointeur conservé ; le verrou reste pris jusqu'à la fin de l'app.
    unsafe {
        let Ok(lock) = CreateMutexW(None, true, w!("app.fichero.studio")) else { return };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return;
        }
        if let Ok(first) = FindWindowW(w!("Fichero"), None)
            && IsWindowVisible(first).as_bool()
        {
            let _ = ShowWindow(first, SW_RESTORE);
            let _ = SetForegroundWindow(first);
            std::process::exit(0);
        }
        WaitForSingleObject(lock, INFINITE);
    }
}

pub fn context() -> WebContext {
    WebContext::new(Some(folder("LOCALAPPDATA")))
}

pub fn window(b: WindowBuilder) -> WindowBuilder {
    b.with_window_classname("Fichero").with_window_icon(Icon::from_resource(1, None).ok())
}

pub fn view(b: WebViewBuilder) -> WebViewBuilder {
    b.with_https_scheme(true).with_browser_accelerator_keys(false).with_default_context_menus(false).with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
}

pub fn dress(window: &Window, _: &EventLoopProxy<Ui>) {
    paint(window);
    center(window);
}

/// Au milieu de la place que laisse la barre des tâches.
fn center(window: &Window) {
    let mut room = RECT::default();
    // SAFETY: `room` est le rectangle que cet appel remplit.
    let known = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut room).cast()), Default::default()) };
    if known.is_ok() {
        let size = window.outer_size();
        let middle = |from: i32, to: i32, long: u32| from + ((to - from - long as i32) / 2).max(0);
        window.set_outer_position(PhysicalPosition::new(middle(room.left, room.right, size.width), middle(room.top, room.bottom, size.height)));
    }
}

/// Couleur de l'interface dans la barre de titre. Sans effet avant Windows 11.
pub fn paint(window: &Window) {
    let color = COLORREF(if window.theme() == Theme::Dark { 0x28_24_21 } else { 0xF9_F8_F7 });
    // SAFETY: la fenêtre est vivante et `color` a la taille annoncée.
    let _ = unsafe {
        DwmSetWindowAttribute(HWND(window.hwnd() as _), DWMWA_CAPTION_COLOR, (&raw const color).cast(), size_of::<COLORREF>() as u32)
    };
}

pub fn set_theme(window: &Window, view: &WebView, theme: Option<Theme>) {
    window.set_theme(theme);
    let _ = view.set_theme(match theme {
        Some(Theme::Dark) => wry::Theme::Dark,
        Some(_) => wry::Theme::Light,
        None => wry::Theme::Auto,
    });
    paint(window);
}

/// Le menu PDF du système n'existe que sur Mac.
pub fn service() -> Option<bool> {
    None
}

pub fn set_service(_: bool, _: Lang) {}

/// Pas de barre de menus à traduire.
pub fn speak(_: Lang) {}

/// Première langue choisie dans les paramètres de Windows.
pub fn locale() -> String {
    GlobalizationPreferences::Languages().and_then(|l| l.GetAt(0)).map(|l| l.to_string()).unwrap_or_default()
}
