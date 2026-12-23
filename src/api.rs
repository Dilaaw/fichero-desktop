//! Pont entre l'interface et le moteur : des routes HTTP servies en mémoire, sans réseau.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::import;
use crate::lang::{Lang, Locale};
use crate::png::Pdf;
use crate::printer::{Ctl, Job, Page, Paper, ROW_BYTES};
use crate::store::Store;
use crate::table;

/// Ce que seule la fenêtre sait faire.
pub trait Host: Send + Sync {
    /// Choix de documents, ou d'un tableau.
    fn pick(&self, table: bool) -> Vec<PathBuf>;
    fn save_as(&self, name: &str) -> Option<PathBuf>;
    /// Présence dans le menu PDF des autres apps ; `None` si l'app n'est pas installée.
    fn service(&self) -> Option<bool>;
    fn set_service(&self, on: bool, lang: Lang);
    /// Langue de l'ordinateur, comme « fr-FR ».
    fn locale(&self) -> String;
}

pub struct App {
    store: Store,
    prefs: PathBuf,
    ctl: Box<dyn Fn(Ctl) + Send + Sync>,
    host: Box<dyn Host>,
    state: Mutex<String>,
    jobs: Mutex<HashMap<u32, Vec<Page>>>,
    exports: Mutex<HashMap<u32, Pdf>>,
}

pub struct Reply {
    pub status: u16,
    pub mime: &'static str,
    pub body: Cow<'static, [u8]>,
}

impl Reply {
    fn ok(mime: &'static str, body: impl Into<Cow<'static, [u8]>>) -> Self {
        Self { status: 200, mime, body: body.into() }
    }
    fn json(v: Value) -> Self {
        Self::ok("application/json", v.to_string().into_bytes())
    }
    fn error(status: u16, code: &str) -> Self {
        Self { status, ..Self::json(json!({ "error": code })) }
    }
}

#[derive(Deserialize)]
struct PrintOrder {
    job: u32,
    order: Vec<usize>,
    density: u8,
    paper: Paper,
}

macro_rules! ui {
    ($($path:literal $mime:literal),* $(,)?) => {
        /// L'interface est incluse dans l'exécutable.
        pub fn embedded(path: &str) -> Option<(&'static str, &'static [u8])> {
            match path {
                $($path => Some(($mime, include_bytes!(concat!("../ui", $path)))),)*
                _ => None,
            }
        }
    };
}
ui! {
    "/app.css" "text/css",
    "/js/app.js" "text/javascript",
    "/js/api.js" "text/javascript",
    "/js/platform.js" "text/javascript",
    "/js/lang.js" "text/javascript",
    "/js/en.js" "text/javascript",
    "/js/ui.js" "text/javascript",
    "/js/icons.js" "text/javascript",
    "/js/model.js" "text/javascript",
    "/js/paper.js" "text/javascript",
    "/js/papers.js" "text/javascript",
    "/js/machine.js" "text/javascript",
    "/js/solid.js" "text/javascript",
    "/js/series.js" "text/javascript",
    "/js/templates.js" "text/javascript",
    "/js/raster.js" "text/javascript",
    "/js/render.js" "text/javascript",
    "/js/home.js" "text/javascript",
    "/js/editor.js" "text/javascript",
    "/js/inspector.js" "text/javascript",
    "/js/print.js" "text/javascript",
    "/js/settings.js" "text/javascript",
    "/js/printer.js" "text/javascript",
}

impl App {
    pub fn new(root: &Path, ctl: Box<dyn Fn(Ctl) + Send + Sync>, host: Box<dyn Host>) -> std::io::Result<Self> {
        let store = Store::open(root)?;
        let _ = store.sweep();
        Ok(Self {
            store,
            prefs: root.join("prefs.json"),
            ctl,
            host,
            state: Mutex::new("null".into()),
            jobs: Mutex::default(),
            exports: Mutex::default(),
        })
    }

    fn prefs(&self) -> Value {
        std::fs::read(&self.prefs).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Langue des réglages, sinon celle de l'ordinateur.
    pub fn locale(&self) -> Locale {
        Locale::choose(&self.host.locale(), self.prefs()["lang"].as_str())
    }

    /// La page arrive dans la bonne langue : l'interface la lit avant d'afficher quoi que ce soit.
    fn index(&self) -> Vec<u8> {
        include_str!("../ui/index.html").replace("lang=\"fr\"", &format!("lang=\"{}\"", self.locale().tag())).into_bytes()
    }

    pub fn set_state(&self, json: String) {
        *self.state.lock().unwrap() = json;
    }

    pub fn handle(&self, post: bool, path: &str, query: &str, body: Vec<u8>) -> Reply {
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        let done = |r: std::io::Result<()>| match r {
            Ok(()) => Reply::json(json!({})),
            Err(_) => Reply::error(500, "disk"),
        };
        match (post, parts.as_slice()) {
            (false, [""]) => Reply::ok("text/html", self.index()),
            (false, ["asset", id]) => match self.store.asset(id) {
                Ok(b) => Reply::ok(sniff(&b), b),
                Err(_) => Reply::error(404, "missing"),
            },
            (false, ["api", "state"]) => {
                Reply::ok("application/json", self.state.lock().unwrap().clone().into_bytes())
            }
            (false, ["api", "prefs"]) => {
                Reply::ok("application/json", std::fs::read(&self.prefs).unwrap_or_else(|_| b"{}".to_vec()))
            }
            (true, ["api", "prefs"]) => done(std::fs::write(&self.prefs, body)),
            (false, ["api", "docs"]) => Reply::json(self.store.list().into()),
            (true, ["api", "doc", id]) => done(self.store.save(id, &body)),
            (true, ["api", "doc", id, "delete"]) => done(self.store.delete(id)),
            (false, ["api", "fonts"]) => Reply::json(import::fonts().into()),
            (true, ["api", "asset"]) => match self.store.add_asset(&body) {
                Ok(id) => Reply::json(json!({ "asset": id })),
                Err(_) => Reply::error(500, "disk"),
            },
            (true, ["api", "import"]) => self.import(&param(query, "name").unwrap_or_default(), &body, self.paper(query)),
            (true, ["api", "pick"]) => self.read_files(&self.host.pick(false), query),
            (true, ["api", "table"]) => match self.host.pick(true).first() {
                Some(p) => match std::fs::read(p) {
                    Ok(bytes) => rows(&p.file_name().unwrap_or_default().to_string_lossy(), &bytes, self.locale()),
                    Err(_) => Reply::error(422, "unreadable"),
                },
                None => Reply::json(json!({})),
            },
            (true, ["api", "code", kind]) => match crate::codes::encode(kind, &String::from_utf8_lossy(&body)) {
                Some(m) => Reply::json(json!(m)),
                None => Reply::error(422, "code"),
            },
            (true, ["api", "page", job]) => {
                let Ok(job) = job.parse() else { return Reply::error(400, "job") };
                if body.is_empty() || !body.len().is_multiple_of(ROW_BYTES) {
                    return Reply::error(400, "page");
                }
                self.jobs.lock().unwrap().entry(job).or_default().push(Page::new(&body));
                Reply::json(json!({}))
            }
            (true, ["api", "page", job, "drop"]) => {
                self.jobs.lock().unwrap().retain(|id, _| id.to_string() != *job);
                Reply::json(json!({}))
            }
            (true, ["api", "print"]) => self.print(&body),
            (true, ["api", "printer", action]) => {
                (self.ctl)(match *action {
                    "cancel" => Ctl::Cancel,
                    "refresh" => Ctl::Refresh,
                    "feed" => Ctl::Feed(if param(query, "paper").as_deref() == Some("roll") { Paper::Roll } else { Paper::Sheet }),
                    "connect" => Ctl::Connect(param(query, "id").unwrap_or_default()),
                    "disconnect" => Ctl::Disconnect,
                    "forget" => Ctl::Forget(param(query, "id").unwrap_or_default()),
                    "watch" => Ctl::Watch(param(query, "on").as_deref() == Some("1")),
                    "off" => match param(query, "min").and_then(|m| m.parse().ok()) {
                        Some(min @ 1..=480) => Ctl::AutoOff(min),
                        _ => return Reply::error(400, "min"),
                    },
                    _ => return Reply::error(404, "action"),
                });
                Reply::json(json!({}))
            }
            (true, ["api", "export", "page", id]) => {
                let n = |k| param(query, k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                let mm = param(query, "mm").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
                let (Ok(id), w, h) = (id.parse::<u32>(), n("w"), n("h")) else {
                    return Reply::error(400, "page");
                };
                if w == 0 || h == 0 || !(1.0..=5000.0).contains(&mm) || body.len() != w * h {
                    return Reply::error(400, "page");
                }
                self.exports.lock().unwrap().entry(id).or_default().page(&body, w, h, mm);
                Reply::json(json!({}))
            }
            (true, ["api", "export", "pdf", id]) => {
                let pdf = id.parse().ok().and_then(|id: u32| self.exports.lock().unwrap().remove(&id));
                match pdf {
                    Some(p) => self.save_as(query, "pdf", &p.finish()),
                    None => Reply::error(400, "page"),
                }
            }
            (true, ["api", "export", "png"]) => self.save_as(query, "png", &body),
            (false, ["api", "service"]) => Reply::json(json!({ "on": self.host.service() })),
            (true, ["api", "service", on]) => {
                self.host.set_service(*on == "on", self.locale().lang());
                Reply::json(json!({ "on": self.host.service() }))
            }
            _ => Reply::error(404, "route"),
        }
    }

    fn print(&self, body: &[u8]) -> Reply {
        let Ok(o) = serde_json::from_slice::<PrintOrder>(body) else { return Reply::error(400, "order") };
        let Some(pages) = self.jobs.lock().unwrap().remove(&o.job) else { return Reply::error(400, "page") };
        if o.order.is_empty() || o.order.len() > 20_000 || o.order.iter().any(|i| *i >= pages.len()) {
            return Reply::error(400, "order");
        }
        (self.ctl)(Ctl::Print(Job {
            id: o.job,
            pages,
            order: o.order,
            density: o.density.min(4),
            paper: o.paper,
        }));
        Reply::json(json!({}))
    }

    fn save_as(&self, query: &str, ext: &str, bytes: &[u8]) -> Reply {
        let name = param(query, "name").unwrap_or_default().replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
        match self.host.save_as(&format!("{name}.{ext}")) {
            Some(path) => match std::fs::write(path, bytes) {
                Ok(()) => Reply::json(json!({ "saved": true })),
                Err(_) => Reply::error(500, "disk"),
            },
            None => Reply::json(json!({ "saved": false })),
        }
    }

    pub fn read_files(&self, paths: &[PathBuf], query: &str) -> Reply {
        let paper = self.paper(query);
        let items: Vec<Value> = paths
            .iter()
            .map(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                match std::fs::read(p) {
                    Ok(bytes) => serde_json::from_slice(&self.import(&name, &bytes, paper).body).unwrap_or_default(),
                    Err(_) => json!({ "error": "unreadable" }),
                }
            })
            .collect();
        Reply::json(items.into())
    }

    /// Papier, en millimètres : celui du document ouvert, sinon celui des réglages.
    fn paper(&self, query: &str) -> (f64, f64) {
        let asked = |k| param(query, k).and_then(|v| v.parse::<f64>().ok());
        let (w, h) = asked("w").zip(asked("h")).unwrap_or_else(|| {
            let prefs = self.prefs();
            let kind = if prefs["media"] == "roll" { "roll" } else { "sheet" };
            let long = if kind == "roll" { 0.0 } else { 297.0 };
            (prefs[kind]["w"].as_f64().unwrap_or(210.0), prefs[kind]["h"].as_f64().unwrap_or(long))
        });
        (w.clamp(13.0, 2000.0), if h > 0.0 { h.clamp(13.0, 2000.0) } else { 0.0 })
    }

    fn import(&self, file: &str, bytes: &[u8], paper: (f64, f64)) -> Reply {
        let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        let pages = match ext.to_ascii_lowercase().as_str() {
            _ if bytes.starts_with(b"%PDF") => import::pdf(bytes),
            "xlsx" | "xlsm" | "xls" | "numbers" | "ods" | "csv" | "tsv" => return rows(file, bytes, self.locale()),
            "docx" | "doc" | "rtf" | "odt" | "txt" | "md" => import::text_document(bytes, paper),
            _ if sniff(bytes) != "application/octet-stream" => {
                let own = import::image(bytes);
                return match self.store.add_asset(own.as_deref().unwrap_or(bytes)) {
                    Ok(id) => Reply::json(json!({ "name": name, "image": id })),
                    Err(_) => Reply::error(500, "disk"),
                };
            }
            _ => Err(import::Error::Unreadable),
        };
        match pages {
            Ok(sheets) => {
                let saved: std::io::Result<Vec<Value>> = sheets
                    .iter()
                    .map(|s| Ok(json!({ "asset": self.store.add_asset(&s.png)?, "w": s.width_mm, "h": s.height_mm })))
                    .collect();
                match saved {
                    Ok(pages) => Reply::json(json!({ "name": name, "pages": pages })),
                    Err(_) => Reply::error(500, "disk"),
                }
            }
            Err(import::Error::Locked) => Reply::error(422, "locked"),
            Err(import::Error::Word) => Reply::error(422, "word"),
            Err(import::Error::Unreadable) => Reply::error(422, "unreadable"),
        }
    }
}

/// Lignes d'un tableau, pour une série.
fn rows(file: &str, bytes: &[u8], locale: Locale) -> Reply {
    let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    match table::read(bytes, ext, locale) {
        Ok(t) => Reply::json(json!({ "name": name, "rows": t.rows, "more": t.more })),
        Err(table::Error::Format) => Reply::error(422, "table"),
        Err(table::Error::Empty) => Reply::error(422, "empty"),
    }
}

fn sniff(b: &[u8]) -> &'static str {
    match b {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'B', b'M', ..] => "image/bmp",
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => "image/tiff",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', ..] => "image/avif",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "image/heic",
        _ if b[..b.len().min(1024)].windows(4).any(|w| w == b"<svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn param(query: &str, key: &str) -> Option<String> {
    let raw = query.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))?;
    let mut out = Vec::with_capacity(raw.len());
    let mut bytes = raw.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let hex = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_interface_file_is_embedded() {
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/js")).unwrap() {
            let path = format!("/js/{}", f.unwrap().file_name().to_string_lossy());
            assert!(embedded(&path).is_some(), "{path} manque dans le binaire");
        }
    }

    #[test]
    fn query_parameters_are_decoded() {
        assert_eq!(param("a=1&name=D%C3%A9part%20%26%20co", "name").as_deref(), Some("Départ & co"));
        assert_eq!(param("name=%zz", "name"), None);
        assert_eq!(param("nom=x", "name"), None);
    }
}
