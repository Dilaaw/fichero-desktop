//! Interface dans un navigateur, avec une imprimante simulée. Outil de développement uniquement.
use fichero::api::{App, Host};
use fichero::lang::Lang;
use fichero::printer::Ctl;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

struct Dev(PathBuf);
impl Host for Dev {
    fn pick(&self, table: bool) -> Vec<PathBuf> {
        std::env::var(if table { "FICHERO_TABLE" } else { "FICHERO_PICK" }).map(|p| vec![p.into()]).unwrap_or_default()
    }
    fn save_as(&self, name: &str) -> Option<PathBuf> {
        Some(self.0.join(name))
    }
    fn service(&self) -> Option<bool> {
        Some(false)
    }
    fn set_service(&self, _: bool, _: Lang) {}
    fn locale(&self) -> String {
        std::env::var("FICHERO_LOCALE").unwrap_or_else(|_| "fr-FR".into())
    }
}

/// Imprimante reliée et état de la liaison. `FICHERO_PRINTERS=1` simule trois imprimantes à choisir.
static LINK: Mutex<(&str, String)> = Mutex::new(("ready", String::new()));

fn state(job: &str) -> String {
    let several = std::env::var_os("FICHERO_PRINTERS").is_some();
    let (link, id) = LINK.lock().unwrap().clone();
    let id = if several { id } else { "A-1F2A".into() };
    let (battery, off) = if link == "ready" { ("83", "20") } else { ("null", "null") };
    let mut printers = r#"{"id":"A-1F2A","name":"Fichero 6181","supported":true}"#.to_owned();
    if several {
        printers += r#",{"id":"B-9C40","name":"Fichero 6181","supported":true},{"id":"C-77D1","name":"Fichero 5836","supported":false}"#;
    }
    format!(r#"{{"link":"{link}","id":"{id}","name":"Fichero 6181","printers":[{printers}],"firmware":"V3.0.0_YC","battery":{battery},"charging":false,"fault":null,"density":2,"auto_off":{off},"job":{job}}}"#)
}

fn link(to: &'static str, id: String) {
    *LINK.lock().unwrap() = (to, id);
    APP.get().unwrap().set_state(state("null"));
}

static APP: OnceLock<Arc<App>> = OnceLock::new();

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("dossier de données"));
    std::fs::create_dir_all(&root).unwrap();
    if std::env::var_os("FICHERO_PRINTERS").is_some() {
        LINK.lock().unwrap().0 = "choose";
    }
    let out = root.clone();
    let app = App::new(
        &root,
        Box::new(move |c| match c {
            Ctl::Connect(id) => {
                link("connecting", id.clone());
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(600));
                    link("ready", id);
                });
            }
            Ctl::Disconnect => link("paused", String::new()),
            Ctl::Forget(id) if LINK.lock().unwrap().1 == id => link("paused", String::new()),
            Ctl::Print(j) => {
                std::fs::write(out.join("dernier.bits"), j.pages[0].bits()).unwrap();
                for (i, p) in j.pages.iter().enumerate().take(60) {
                    std::fs::write(out.join(format!("page{i}.bits")), p.bits()).unwrap();
                }
                std::fs::write(out.join("ordre.json"), format!("{:?}", j.order)).unwrap();
                println!("tâche {} : {} page(s), {} sortie(s), {:?}, intensité {}", j.id, j.pages.len(), j.order.len(), j.paper, j.density);
                std::thread::spawn(move || {
                    for p in 0..=20 {
                        let n = j.order.len();
                        APP.get().unwrap().set_state(state(&format!(r#"{{"id":{},"page":{},"pages":{n},"percent":{},"cancelling":false}}"#, j.id, 1 + (p * n / 21), p * 5)));
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    APP.get().unwrap().set_state(state("null"));
                });
            }
            _ => {}
        }),
        Box::new(Dev(root.clone())),
    );
    let app = Arc::new(app.unwrap());
    app.set_state(state("null"));
    let _ = APP.set(app.clone());
    let server = TcpListener::bind(format!("127.0.0.1:{}", std::env::var("FICHERO_PORT").as_deref().unwrap_or("4181"))).unwrap();
    for stream in server.incoming().flatten() {
        let app = app.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stream);
            let mut line = String::new();
            if r.read_line(&mut line).is_err() {
                return;
            }
            let mut it = line.split_whitespace();
            let (Some(method), Some(url)) = (it.next(), it.next()) else { return };
            let (method, url) = (method.to_owned(), url.to_owned());
            let mut len = 0;
            loop {
                let mut h = String::new();
                if r.read_line(&mut h).is_err() || h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let (path, query) = url.split_once('?').unwrap_or((&url, ""));
            let file = std::fs::read(format!("{}/ui{path}", env!("CARGO_MANIFEST_DIR")));
            let (status, mime, body) = match file {
                Ok(f) => {
                    let mime = match path.rsplit('.').next() {
                        Some("css") => "text/css",
                        _ => "text/javascript",
                    };
                    (200, mime, f)
                }
                _ => {
                    let a = app.handle(method == "POST", path, query, body);
                    let mut body = a.body.into_owned();
                    // Dans l'app, l'état est poussé par le moteur ; ici, on l'interroge.
                    if path == "/" {
                        body.extend(b"<script>let j=null;setInterval(async()=>{const s=await(await fetch('/api/state')).json();window.fichero?.state(s);if(j&&!s.job)fichero.finished(j,'done');j=s.job?.id},150)</script>");
                    }
                    (a.status, a.mime, body)
                }
            };
            let mut s = r.into_inner();
            let _ = write!(s, "HTTP/1.1 {status} X\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(&body);
        });
    }
}
