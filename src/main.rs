//! Fichero : la fenêtre. Tout le travail est fait par la bibliothèque.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::future::Future;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{Thread, current, park};
use std::time::{Duration, Instant};

use fichero::api::{App, Host, Reply, embedded};
use fichero::lang::Lang;
use fichero::printer::{Outcome, Printer};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Theme, WindowBuilder};
use wry::WebViewBuilder;
use wry::http::{Method, Request, Response};

#[cfg_attr(target_os = "macos", path = "shell/mac.rs")]
#[cfg_attr(windows, path = "shell/windows.rs")]
mod shell;

enum Ui {
    Script(String),
    Ipc(String),
    Finished,
    Pick(bool, Sender<Vec<PathBuf>>),
    SaveAs(String, Sender<Option<PathBuf>>),
}

struct Desktop(EventLoopProxy<Ui>);

impl Desktop {
    /// Les panneaux de fichiers s'ouvrent depuis le fil principal ; l'appelant attend la réponse.
    fn ask<T: Default>(&self, make: impl FnOnce(Sender<T>) -> Ui) -> T {
        let (tx, rx) = channel();
        let _ = self.0.send_event(make(tx));
        rx.recv().unwrap_or_default()
    }
}

impl Host for Desktop {
    fn pick(&self, table: bool) -> Vec<PathBuf> {
        self.ask(|tx| Ui::Pick(table, tx))
    }
    fn save_as(&self, name: &str) -> Option<PathBuf> {
        self.ask(|tx| Ui::SaveAs(name.to_owned(), tx))
    }
    fn service(&self) -> Option<bool> {
        shell::service()
    }
    fn set_service(&self, on: bool, lang: Lang) {
        shell::set_service(on, lang);
    }
    fn locale(&self) -> String {
        test_env("FICHERO_LOCALE").map_or_else(shell::locale, |l| l.to_string_lossy().into_owned())
    }
}

/// `None` : l'apparence du système.
fn theme(name: &str) -> Option<Theme> {
    match name {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    }
}

fn main() {
    shell::only_one();
    let event_loop = EventLoopBuilder::<Ui>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let root = test_env("FICHERO_DATA").unwrap_or_else(shell::data);
    static APP: OnceLock<Arc<App>> = OnceLock::new();
    let (on_state, on_outcome) = (proxy.clone(), proxy.clone());
    let prefs: serde_json::Value =
        std::fs::read(root.join("prefs.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let last = prefs["printer"].as_str().map(str::to_owned);
    let printer = Printer::start(
        last,
        move |s| {
            let json = serde_json::to_string(s).unwrap_or_default();
            if let Some(app) = APP.get() {
                app.set_state(json.clone());
            }
            let _ = on_state.send_event(Ui::Script(format!("fichero.state({json})")));
        },
        move |o| {
            let (id, end) = match o {
                Outcome::Done(id) => (id, "\"done\"".to_owned()),
                Outcome::Cancelled(id) => (id, "\"cancelled\"".to_owned()),
                Outcome::Failed(id, f) => (id, serde_json::to_string(&f).unwrap_or_default()),
            };
            let _ = on_outcome.send_event(Ui::Script(format!("fichero.finished({id},{end})")));
            let _ = on_outcome.send_event(Ui::Finished);
        },
    );
    let app = App::new(&root, Box::new(move |c| printer.send(c)), Box::new(Desktop(proxy.clone())))
        .expect("dossier de données inaccessible");
    let app = APP.get_or_init(|| Arc::new(app)).clone();

    // Sur un petit écran, la fenêtre laisse la place au dock ou à la barre des tâches.
    let screen = event_loop.primary_monitor().map_or(LogicalSize::new(1440.0, 940.0), |m| m.size().to_logical::<f64>(m.scale_factor()));
    let window = shell::window(WindowBuilder::new())
        .with_title("Fichero")
        .with_theme(prefs["theme"].as_str().and_then(theme))
        .with_inner_size(LogicalSize::new(screen.width.min(1280.0) - 40.0, screen.height.min(940.0) - 120.0))
        .with_min_inner_size(LogicalSize::new(920.0, 600.0))
        .with_visible(false)
        .build(&event_loop)
        .expect("fenêtre");
    shell::dress(&window, &proxy);
    shell::speak(app.locale().lang());

    let dark = window.theme() == Theme::Dark;
    let (assets, ipc) = (app.clone(), proxy.clone());
    let mut context = shell::context();
    let webview = shell::view(WebViewBuilder::new_with_web_context(&mut context))
        .with_background_color(if dark { (23, 25, 28, 255) } else { (228, 230, 233, 255) })
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(|url| ["fichero://", "https://fichero."].iter().any(|own| url.starts_with(own)))
        .with_ipc_handler(move |r: Request<String>| drop(ipc.send_event(Ui::Ipc(r.into_body()))))
        .with_asynchronous_custom_protocol("fichero".into(), move |_, req, responder| {
            let app = assets.clone();
            std::thread::spawn(move || {
                let (head, body) = req.into_parts();
                let path = head.uri.path();
                let reply = match embedded(path) {
                    Some((mime, bytes)) => Reply { status: 200, mime, body: bytes.into() },
                    None => app.handle(head.method == Method::POST, path, head.uri.query().unwrap_or(""), body),
                };
                responder.respond(
                    Response::builder()
                        .status(reply.status)
                        .header("Content-Type", format!("{}; charset=utf-8", reply.mime))
                        .body(reply.body)
                        .expect("réponse"),
                );
            });
        })
        .with_url("fichero://app/")
        .build(&window)
        .expect("vue");

    // « Ouvrir avec » passe les fichiers en arguments sous Windows, par un événement sur Mac.
    let mut waiting: Option<Vec<PathBuf>> = Some(std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.is_file()).collect());
    let mut printing = false;
    let mut leaving = false;
    event_loop.run(move |event, _, flow| {
        let run = |js: &str| drop(webview.evaluate_script(js));
        if let Event::NewEvents(StartCause::ResumeTimeReached { .. }) = event {
            *flow = ControlFlow::Exit;
            return;
        }
        if !leaving {
            *flow = ControlFlow::Wait;
        }
        // Avant de quitter, l'interface enregistre le document puis répond « bye ».
        // Une impression en cours se termine d'abord, fenêtre fermée.
        macro_rules! leave {
            () => {{
                window.set_visible(false);
                leaving = true;
                if !printing {
                    run("fichero.flush()");
                    *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(3));
                }
            }};
        }
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => leave!(),
            Event::WindowEvent { event: WindowEvent::Focused(true), .. } => run("window.fichero?.focus()"),
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::ThemeChanged(_), .. } => shell::paint(&window),
            Event::Opened { urls } => {
                let paths: Vec<_> = urls.iter().filter_map(|u| u.to_file_path().ok()).collect();
                match &mut waiting {
                    Some(w) => w.extend(paths),
                    None => open(&app, &proxy, paths),
                }
            }
            Event::UserEvent(ui) => match ui {
                Ui::Script(js) => {
                    if js.starts_with("fichero.state") {
                        printing = !js.contains("\"job\":null");
                    }
                    run(&format!("window.fichero&&{js}"));
                }
                Ui::Finished => {
                    printing = false;
                    if leaving {
                        leave!();
                    }
                }
                Ui::Ipc(cmd) => match cmd.as_str() {
                    "ready" => {
                        window.set_visible(true);
                        window.set_focus();
                        if let Some(paths) = waiting.take().filter(|p| !p.is_empty()) {
                            open(&app, &proxy, paths);
                        }
                        if let Some(js) = test_env("FICHERO_SCRIPT").and_then(|p| std::fs::read_to_string(p).ok()) {
                            run(&js);
                        }
                    }
                    log if log.starts_with("log:") => println!("{log}"),
                    "bye" if leaving => *flow = ControlFlow::Exit,
                    "lang" => shell::speak(app.locale().lang()),
                    t if t.starts_with("theme-") => shell::set_theme(&window, &webview, theme(&t[6..])),
                    "drag" => drop(window.drag_window()),
                    "zoom" => window.set_maximized(!window.is_maximized()),
                    "quit" | "close" => leave!(),
                    other => run(&format!("fichero.command({})", serde_json::json!(other))),
                },
                Ui::Pick(table, tx) => {
                    const TABLES: [&str; 8] = ["xlsx", "xlsm", "csv", "tsv", "txt", "xls", "numbers", "ods"];
                    const DOCUMENTS: [&str; 20] = [
                        "pdf", "png", "jpg", "jpeg", "heic", "heif", "webp", "gif", "bmp", "tif", "tiff", "svg", "avif", "docx",
                        "doc", "rtf", "odt", "txt", "md", "csv",
                    ];
                    let dialog = rfd::AsyncFileDialog::new().set_parent(&window);
                    let (tables, documents) = match app.locale().lang() {
                        Lang::Fr => ("Tableaux", "Documents et images"),
                        Lang::En => ("Spreadsheets", "Documents and images"),
                    };
                    let one = table.then(|| dialog.clone().add_filter(tables, &TABLES).pick_file());
                    let many = (!table).then(|| dialog.add_filter(documents, &[&DOCUMENTS[..], &TABLES[..2]].concat()).pick_files());
                    std::thread::spawn(move || {
                        let files = match (one, many) {
                            (Some(f), _) => block_on(f).map(|f| vec![f]),
                            (_, Some(f)) => block_on(f),
                            _ => None,
                        }
                        .unwrap_or_default();
                        let _ = tx.send(files.iter().map(|f| f.path().to_owned()).collect());
                    });
                }
                Ui::SaveAs(name, tx) => {
                    let save = rfd::AsyncFileDialog::new().set_parent(&window).set_file_name(name).save_file();
                    std::thread::spawn(move || {
                        let _ = tx.send(block_on(save).map(|f| f.path().to_owned()));
                    });
                }
            },
            _ => {}
        }
    });
}

/// Chemins réservés aux essais ; sans effet dans la version finale.
fn test_env(name: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) { std::env::var_os(name).map(PathBuf::from) } else { None }
}

/// Convertit hors du fil principal : un long PDF ne doit pas figer la fenêtre.
fn open(app: &Arc<App>, proxy: &EventLoopProxy<Ui>, paths: Vec<PathBuf>) {
    let (app, proxy) = (app.clone(), proxy.clone());
    std::thread::spawn(move || {
        let json = String::from_utf8_lossy(&app.read_files(&paths, "").body).into_owned();
        // Le menu PDF du système passe par un fichier temporaire : on va droit à l'impression.
        let print = paths.iter().all(|p| ["/private/", "/var/", "/tmp/"].iter().any(|d| p.starts_with(d)));
        let _ = proxy.send_event(Ui::Script(format!("fichero.opened({json},{print})")));
    });
}

struct Unpark(Thread);
impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Attend la réponse d'un panneau de fichiers, hors du fil principal.
fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let waker = Waker::from(Arc::new(Unpark(current())));
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(&waker)) {
            return v;
        }
        park();
    }
}
