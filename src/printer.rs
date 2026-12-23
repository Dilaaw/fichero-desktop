//! Pilote des Fichero A4 6181 (famille AiYin A4, SDK LuckPrinter) et choix de l'imprimante.
//!
//! Un seul fil possède l'imprimante et traite tout dans l'ordre : événements
//! Bluetooth et demandes de l'interface arrivent par le même canal.

use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};

use crate::ble::{Ble, Event};

/// Largeur de la tête : 1648 points, 8 points par millimètre.
pub const ROW_BYTES: usize = 206;
/// Bas de feuille laissé blanc : au-delà, l'impression déborderait sur la suivante.
pub const SHEET_FOOT: usize = 16;
/// Distance entre la tête et le bord de coupe.
pub const TEAR_ROWS: usize = 160;

const MODEL: [u8; 4] = [0x10, 0xFF, 0x20, 0xF1];
const BATTERY: [u8; 4] = [0x10, 0xFF, 0x50, 0xF1];
const STATUS: [u8; 3] = [0x10, 0xFF, 0x40];
const DENSITY: [u8; 3] = [0x10, 0xFF, 0x11];
const AUTO_OFF: [u8; 3] = [0x10, 0xFF, 0x13];
const WAKE: [u8; 12] = [0; 12];
const ENABLE: [u8; 4] = [0x10, 0xFF, 0xFE, 0x01];
const STOP: [u8; 4] = [0x10, 0xFF, 0xFE, 0x45];
const NEXT_SHEET: [u8; 2] = [0x1D, 0x0C];
/// Charge, en %, sous laquelle la batterie est vraiment faible.
const LOW_BATTERY: u8 = 15;
/// Le temps que les autres imprimantes à portée s'annoncent.
const SETTLE_TIME: Duration = Duration::from_secs(2);
const CONNECT_TIME: Duration = Duration::from_secs(10);
const SCAN_TIME: Duration = Duration::from_secs(4);
const GONE_TIME: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    Roll = 1,
    Sheet = 3,
    Tattoo = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkState {
    /// Bluetooth du Mac éteint.
    Off,
    /// Accès Bluetooth refusé dans les réglages.
    Denied,
    /// Liaison coupée par l'utilisateur.
    Paused,
    Searching,
    /// Des imprimantes sont là, à l'utilisateur de choisir.
    Choose,
    Connecting,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fault {
    Cover,
    Paper,
    Hot,
    Battery,
    /// Liaison perdue pendant l'impression.
    Lost,
    /// L'imprimante ne répond plus.
    Silent,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// Les autres modèles de la marque ont une tête et des commandes différentes.
    pub supported: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct State {
    pub link: LinkState,
    /// Imprimante reliée ou en cours de connexion, vide sinon.
    pub id: String,
    pub name: String,
    /// Imprimantes à portée, y compris celle qui est reliée.
    pub printers: Vec<Device>,
    pub firmware: String,
    pub battery: Option<u8>,
    pub charging: bool,
    pub fault: Option<Fault>,
    pub density: Option<u8>,
    pub auto_off: Option<u16>,
    pub job: Option<Progress>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    pub id: u32,
    pub page: usize,
    pub pages: usize,
    pub percent: u8,
    pub cancelling: bool,
}

/// Une page prête à imprimer : 1 bit par point, bit de poids fort à gauche, 1 = noir.
/// Gardée compressée : une longue série tient dans quelques mégaoctets.
#[derive(Clone)]
pub struct Page {
    packed: Vec<u8>,
    rows: usize,
}

impl Page {
    pub fn new(bits: &[u8]) -> Self {
        Self { packed: crate::png::zlib(bits), rows: bits.len() / ROW_BYTES }
    }
    pub fn bits(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.rows * ROW_BYTES);
        ZlibDecoder::new(&self.packed[..]).read_to_end(&mut out).expect("lecture en mémoire");
        out
    }
}

pub struct Job {
    pub id: u32,
    pub pages: Vec<Page>,
    /// Pages dans leur ordre de sortie, répétées autant que voulu.
    pub order: Vec<usize>,
    pub density: u8,
    pub paper: Paper,
}

pub enum Ctl {
    Print(Job),
    Cancel,
    Refresh,
    Feed(Paper),
    AutoOff(u16),
    /// Se relier à cette imprimante.
    Connect(String),
    Disconnect,
    /// Ne plus reprendre cette imprimante d'office.
    Forget(String),
    /// Tenir la liste des imprimantes à jour, même reliée.
    Watch(bool),
}

pub enum Outcome {
    Done(u32),
    Cancelled(u32),
    Failed(u32, Fault),
}

enum Msg {
    Ble(Event),
    Ctl(Ctl),
}

#[derive(Clone)]
pub struct Printer(Sender<Msg>);

impl Printer {
    /// `last` : dernière imprimante utilisée, reprise d'office dès qu'elle est à portée.
    pub fn start(last: Option<String>, on_state: impl Fn(&State) + Send + 'static, on_outcome: impl Fn(Outcome) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let ble_tx = tx.clone();
        std::thread::Builder::new()
            .name("printer".into())
            .spawn(move || {
                let ble = Ble::start(move |e| drop(ble_tx.send(Msg::Ble(e))));
                let mut w = Worker::new(ble, rx, Box::new(on_state), Box::new(on_outcome));
                w.wanted = last;
                w.run()
            })
            .expect("fil imprimante");
        Self(tx)
    }

    pub fn send(&self, c: Ctl) {
        let _ = self.0.send(Msg::Ctl(c));
    }
}

struct Worker {
    ble: Ble,
    rx: Receiver<Msg>,
    pending: VecDeque<Ctl>,
    replies: VecDeque<Vec<u8>>,
    credits: usize,
    packet: usize,
    cancel: bool,
    /// La feuille est arrivée en place (trame `FE nn`).
    landed: bool,
    /// Incrémenté à chaque perte de liaison, pour qu'une tâche sache qu'elle a été coupée.
    epoch: u32,
    powered: bool,
    /// Imprimante à reprendre d'office.
    wanted: Option<String>,
    /// Une imprimante a déjà été reliée depuis l'ouverture.
    met: bool,
    watch: bool,
    /// Dernier renouvellement de la recherche, `None` si elle est arrêtée.
    scanned: Option<Instant>,
    /// Début de l'étape en cours : recherche ou connexion.
    since: Instant,
    /// Première et dernière annonce de chaque imprimante.
    heard: HashMap<String, (Instant, Instant)>,
    state: State,
    shown: Option<State>,
    on_state: Box<dyn Fn(&State) + Send>,
    on_outcome: Box<dyn Fn(Outcome) + Send>,
}

type Res<T> = Result<T, Fault>;

impl Worker {
    fn new(ble: Ble, rx: Receiver<Msg>, on_state: Box<dyn Fn(&State) + Send>, on_outcome: Box<dyn Fn(Outcome) + Send>) -> Self {
        Self {
            ble,
            rx,
            pending: VecDeque::new(),
            replies: VecDeque::new(),
            credits: 0,
            packet: 20,
            cancel: false,
            landed: false,
            epoch: 0,
            powered: false,
            wanted: None,
            met: false,
            watch: false,
            scanned: None,
            since: Instant::now(),
            heard: HashMap::new(),
            state: State {
                link: LinkState::Searching,
                id: String::new(),
                name: String::new(),
                printers: vec![],
                firmware: String::new(),
                battery: None,
                charging: false,
                fault: None,
                density: None,
                auto_off: None,
                job: None,
            },
            shown: None,
            on_state,
            on_outcome,
        }
    }

    fn run(mut self) {
        loop {
            self.publish();
            if let Some(c) = self.pending.pop_front() {
                self.control(c);
                continue;
            }
            // Reliée et sans liste à tenir, le fil dort jusqu'au prochain message.
            let nap = if self.scanned.is_some() || self.state.link == LinkState::Connecting { 250 } else { 3_600_000 };
            let was = self.state.link;
            match self.rx.recv_timeout(Duration::from_millis(nap)) {
                Ok(m) => self.absorb(m),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if was != LinkState::Ready && self.state.link == LinkState::Ready {
                self.met = true;
                self.wanted = Some(self.state.id.clone());
                let _ = self.identify();
            }
            self.steer();
        }
    }

    /// Choisit l'imprimante, surveille la connexion et tient la liste à jour.
    fn steer(&mut self) {
        if !self.powered {
            self.scanned = None;
            return;
        }
        let now = Instant::now();
        match self.state.link {
            LinkState::Connecting if now - self.since > CONNECT_TIME => {
                self.ble.disconnect();
                let id = std::mem::take(&mut self.state.id);
                self.forget(|d| d.id == id);
                self.search();
            }
            LinkState::Searching | LinkState::Choose => {
                let known = |d: &&Device| d.supported;
                let first = self.state.printers.iter().filter(known).filter_map(|d| self.heard.get(&d.id)).map(|h| h.0).min();
                let waited = first.map_or(Duration::ZERO, |t| now - t.max(self.since));
                match pick(&self.state.printers, self.wanted.as_deref(), self.met, waited) {
                    Pick::Wait => self.state.link = LinkState::Searching,
                    Pick::Ask => self.state.link = LinkState::Choose,
                    Pick::Connect(id) => self.connect(&id),
                }
            }
            _ => {}
        }

        let looking = matches!(self.state.link, LinkState::Searching | LinkState::Choose);
        // Juste après la connexion, on finit de repérer les autres imprimantes.
        let settling = matches!(self.state.link, LinkState::Connecting | LinkState::Ready) && now - self.since < GONE_TIME;
        if !(self.watch || looking || settling) {
            if self.scanned.take().is_some() {
                self.ble.scan(false);
            }
            return;
        }
        match self.scanned {
            None => self.heard.values_mut().for_each(|h| h.1 = now),
            Some(t) if now - t < SCAN_TIME => return,
            Some(_) => {}
        }
        self.scanned = Some(now);
        self.ble.scan(true);
        // Une imprimante reliée ne s'annonce plus : elle reste dans la liste.
        let gone: Vec<_> = self.heard.iter().filter(|(id, h)| now - h.1 > GONE_TIME && **id != self.state.id).map(|(id, _)| id.clone()).collect();
        self.forget(|d| gone.contains(&d.id));
    }

    fn connect(&mut self, id: &str) {
        let Some(d) = self.state.printers.iter().find(|d| d.id == id && d.supported).cloned() else {
            // Disparue de la liste entre-temps : on l'attend.
            return if self.state.link == LinkState::Paused { self.search() };
        };
        if !self.ble.connect(id) {
            return self.forget(|d| d.id == id);
        }
        // Les crédits arrivent dès l'abonnement, avant `Ready`.
        self.credits = 0;
        self.packet = 185;
        self.since = Instant::now();
        self.set_link(LinkState::Connecting);
        (self.state.id, self.state.name) = (d.id, d.name);
    }

    fn search(&mut self) {
        self.since = Instant::now();
        self.set_link(LinkState::Searching);
    }

    fn forget(&mut self, gone: impl Fn(&Device) -> bool) {
        let heard = &mut self.heard;
        self.state.printers.retain(|d| {
            let out = gone(d);
            if out {
                heard.remove(&d.id);
            }
            !out
        });
    }

    fn publish(&mut self) {
        if self.shown.as_ref() != Some(&self.state) {
            (self.on_state)(&self.state);
            self.shown = Some(self.state.clone());
        }
    }

    /// Range un message : l'état est mis à jour tout de suite, les demandes attendent leur tour.
    fn absorb(&mut self, m: Msg) {
        match m {
            Msg::Ctl(Ctl::Cancel) => self.cancel = true,
            Msg::Ctl(c) => self.pending.push_back(c),
            Msg::Ble(e) => match e {
                // Émise d'elle-même en fin de feuille : ce n'est la réponse d'aucune demande.
                Event::Reply(b) if matches!(b[..], [0xFE, _]) => self.landed = true,
                Event::Reply(b) => {
                    if let Some(f) = fault_frame(&b).filter(|f| credible(*f, self.state.battery)) {
                        self.state.fault = Some(f);
                    }
                    self.replies.push_back(b);
                }
                Event::Flow(b) => self.flow(&b),
                Event::CanWrite => {}
                Event::Ready(max) => {
                    self.packet = self.packet.max(20).min(max);
                    self.set_link(LinkState::Ready);
                }
                Event::Found(id, name) => {
                    let now = Instant::now();
                    self.heard.entry(id.clone()).or_insert((now, now)).1 = now;
                    let list = &mut self.state.printers;
                    if !list.iter().any(|d| d.id == id) {
                        list.push(device(id, &name));
                        list.sort_by(|a, b| (!a.supported, &a.name, &a.id).cmp(&(!b.supported, &b.name, &b.id)));
                    }
                }
                Event::PoweredOn => {
                    self.powered = true;
                    self.search();
                }
                Event::PoweredOff => self.power_off(LinkState::Off),
                Event::Unauthorized => self.power_off(LinkState::Denied),
                Event::Lost => self.search(),
            },
        }
    }

    fn set_link(&mut self, link: LinkState) {
        if self.state.link == LinkState::Ready && link != LinkState::Ready {
            self.epoch += 1;
            self.state.battery = None;
            self.state.fault = None;
        }
        if link != LinkState::Ready {
            self.state.id.clear();
        }
        self.state.link = link;
    }

    fn power_off(&mut self, link: LinkState) {
        self.powered = false;
        self.forget(|_| true);
        self.set_link(link);
    }

    /// FF03 : `01 n` accorde n paquets, `02 lo hi` fixe leur taille maximale.
    fn flow(&mut self, b: &[u8]) {
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                1 if i + 1 < b.len() => {
                    self.credits += b[i + 1] as usize;
                    i += 2;
                }
                2 if i + 2 < b.len() => {
                    self.packet = (b[i + 1] as usize | (b[i + 2] as usize) << 8).max(20);
                    i += 3;
                }
                _ => return,
            }
        }
    }

    /// Attend le prochain message. `false` si le délai est dépassé.
    fn pump(&mut self, until: Instant) -> bool {
        match self.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(m) => {
                self.absorb(m);
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => std::process::exit(0),
        }
    }

    fn write(&mut self, bytes: &[u8], patience: Duration) -> Res<()> {
        let epoch = self.epoch;
        for chunk in bytes.chunks(self.packet) {
            let deadline = Instant::now() + patience;
            loop {
                if self.epoch != epoch || self.state.link != LinkState::Ready {
                    return Err(Fault::Lost);
                }
                if self.credits > 0 {
                    match self.ble.write(chunk) {
                        Some(true) => break,
                        Some(false) => {}
                        None => return Err(Fault::Lost),
                    }
                }
                let step = (Instant::now() + Duration::from_millis(250)).min(deadline);
                if !self.pump(step) && Instant::now() >= deadline {
                    return Err(self.state.fault.unwrap_or(Fault::Silent));
                }
                self.publish();
            }
            self.credits -= 1;
        }
        Ok(())
    }

    fn command(&mut self, bytes: &[u8]) -> Res<()> {
        self.write(bytes, Duration::from_secs(5))
    }

    fn ask(&mut self, bytes: &[u8], wait_ms: u64) -> Res<Option<Vec<u8>>> {
        self.replies.clear();
        self.command(bytes)?;
        self.reply(Duration::from_millis(wait_ms))
    }

    /// Comme `ask`, en écartant les réponses tardives d'une demande précédente.
    fn query<T>(&mut self, bytes: &[u8], read: impl Fn(&[u8]) -> Option<T>) -> Res<Option<T>> {
        let end = Instant::now() + Duration::from_secs(1);
        let mut got = self.ask(bytes, 1000)?;
        while let Some(r) = got {
            if let Some(v) = read(&r) {
                return Ok(Some(v));
            }
            got = self.reply(end.saturating_duration_since(Instant::now()))?;
        }
        Ok(None)
    }

    fn reply(&mut self, wait: Duration) -> Res<Option<Vec<u8>>> {
        let (epoch, deadline) = (self.epoch, Instant::now() + wait);
        loop {
            if let Some(r) = self.replies.pop_front() {
                return Ok(Some(r));
            }
            if self.epoch != epoch {
                return Err(Fault::Lost);
            }
            if !self.pump(deadline) {
                return Ok(None);
            }
        }
    }

    fn identify(&mut self) -> Res<()> {
        if let Some(r) = self.ask(&MODEL, 1000)? {
            self.state.firmware = String::from_utf8_lossy(&r).trim().to_owned();
        }
        if let Some([level, ..]) = self.ask(&DENSITY, 1000)?.as_deref() {
            self.state.density = Some(*level);
        }
        if let Some([hi, lo, ..]) = self.ask(&AUTO_OFF, 1000)?.as_deref() {
            self.state.auto_off = Some(u16::from_be_bytes([*hi, *lo]));
        }
        self.refresh()
    }

    fn refresh(&mut self) -> Res<()> {
        if let Some(level) = self.query(&BATTERY, battery_level)? {
            self.state.battery = Some(level);
        }
        if let Some(flags) = self.query(&STATUS, |r| if let [b] = r { Some(*b) } else { None })? {
            let (fault, charging) = decode_status(flags);
            self.state.fault = fault.filter(|f| credible(*f, self.state.battery));
            self.state.charging = charging;
        }
        Ok(())
    }

    fn control(&mut self, c: Ctl) {
        let ready = self.state.link == LinkState::Ready;
        match c {
            Ctl::Print(job) => {
                self.cancel = false;
                // La radio est toute à l'impression ; la recherche reprend ensuite.
                if self.scanned.take().is_some() {
                    self.ble.scan(false);
                }
                let id = job.id;
                let result = if ready { self.print(&job) } else { Err(Fault::Lost) };
                self.state.job = None;
                if result.is_ok() || matches!(result, Err(f) if f != Fault::Lost) {
                    let _ = self.refresh();
                }
                self.publish();
                (self.on_outcome)(match result {
                    Ok(true) => Outcome::Done(id),
                    Ok(false) => Outcome::Cancelled(id),
                    Err(f) => Outcome::Failed(id, f),
                });
            }
            Ctl::Refresh if ready => drop(self.refresh()),
            Ctl::Feed(paper) if ready => {
                self.cancel = false;
                let _ = self.feed(paper);
                self.state.job = None;
                let _ = self.refresh();
            }
            Ctl::AutoOff(min) if ready => {
                let [hi, lo] = min.to_be_bytes();
                if matches!(self.ask(&[0x10, 0xFF, 0x12, hi, lo], 1500), Ok(Some(r)) if r.starts_with(b"OK")) {
                    self.state.auto_off = Some(min);
                }
            }
            Ctl::Connect(id) if !ready || id != self.state.id => {
                self.wanted = Some(id.clone());
                self.connect(&id);
            }
            Ctl::Disconnect => {
                self.ble.disconnect();
                self.set_link(LinkState::Paused);
            }
            Ctl::Forget(id) => {
                self.wanted.take_if(|w| *w == id);
                if self.state.id == id {
                    self.ble.disconnect();
                    self.set_link(LinkState::Paused);
                }
            }
            Ctl::Watch(on) => self.watch = on,
            _ => {}
        }
    }

    fn feed(&mut self, paper: Paper) -> Res<()> {
        if paper == Paper::Roll {
            // Une image vide : seule l'avance jusqu'au bord de coupe reste.
            let blank = Page::new(&[]);
            let density = self.state.density.unwrap_or(2);
            return self.print_page(&Job { id: 0, pages: vec![], order: vec![], density, paper }, &blank, 0, 1, true);
        }
        self.ask(&[0x10, 0xFF, 0x10, 0x03, paper as u8], 600)?;
        self.landed = false;
        self.command(&NEXT_SHEET)?;
        self.settle()
    }

    /// Attend la fin du mouvement du papier. En rouleau l'imprimante répond `OK` ou `AA` ; en feuilles
    /// elle ne répond rien : son état reste « occupée » (bit 0x01), puis elle émet `FE nn`.
    fn settle(&mut self) -> Res<()> {
        let end = Instant::now() + Duration::from_secs(120);
        let mut idle = 0;
        while Instant::now() < end {
            let turn = Instant::now() + Duration::from_millis(500);
            while let Some(r) = self.reply(turn.saturating_duration_since(Instant::now()))? {
                match page_end(&r) {
                    PageEnd::Done => return Ok(()),
                    PageEnd::Failed(f) if credible(f, self.state.battery) => return Err(f),
                    PageEnd::Failed(_) => {}
                    PageEnd::Idle => idle += 1,
                    PageEnd::Busy => idle = 0,
                }
            }
            if self.landed || idle >= 2 {
                return Ok(());
            }
            self.command(&STATUS)?;
        }
        Err(Fault::Silent)
    }

    /// `Ok(false)` : annulée par l'utilisateur.
    fn print(&mut self, job: &Job) -> Res<bool> {
        self.refresh()?;
        if let Some(f) = self.state.fault.filter(|f| *f != Fault::Battery) {
            return Err(f);
        }
        self.ask(&[0x10, 0xFF, 0x10, 0x00, job.density], 1500)?;
        let total = job.order.len();
        for (n, page) in job.order.iter().enumerate() {
            let last = n + 1 == total;
            self.print_page(job, &job.pages[*page], n, total, last)?;
            if self.cancel {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn print_page(&mut self, job: &Job, page: &Page, n: usize, total: usize, last: bool) -> Res<()> {
        let media = [0x10, 0xFF, 0x10, 0x03, job.paper as u8];
        // L'ordre exact diffère entre feuilles et rouleau dans le SDK du fabricant.
        if job.paper == Paper::Roll {
            self.ask(&ENABLE, 600)?;
            self.command(&WAKE)?;
            self.ask(&media, 600)?;
        } else {
            self.ask(&media, 600)?;
            self.command(&WAKE)?;
            self.ask(&ENABLE, 600)?;
        }

        let data = raster(page, job.paper, last);
        self.replies.clear();
        self.landed = false;
        let blank = [0u8; 4096];
        let step = self.packet * 7;
        let mut sent = 0;
        while sent < data.len() {
            let end = (sent + step).min(data.len());
            // L'imprimante attend toutes les lignes annoncées : une page annulée finit en blanc.
            let part = if self.cancel && sent > 0 { &blank[..end - sent] } else { &data[sent..end] };
            self.write(part, Duration::from_secs(60))?;
            sent = end;
            self.state.job = Some(Progress {
                id: job.id,
                page: n + 1,
                pages: total,
                percent: ((n as f32 + sent as f32 / data.len() as f32) / total as f32 * 100.0) as u8,
                cancelling: self.cancel,
            });
            self.publish();
        }
        if job.paper != Paper::Roll {
            self.command(&NEXT_SHEET)?;
        }
        self.replies.clear();
        self.command(&STOP)?;
        match self.settle() {
            // Dernière feuille de la pile : la page est sortie, il n'y a simplement plus rien derrière.
            Err(Fault::Paper) if last && job.paper != Paper::Roll => Ok(()),
            r => r,
        }
    }
}

fn device(id: String, name: &str) -> Device {
    let name = name.to_uppercase();
    let model = name.trim_end_matches("_BLE").trim_start_matches("FICHERO").trim_matches('_');
    Device { id, name: format!("Fichero {model}").trim_end().to_owned(), supported: model == "6181" }
}

enum Pick {
    Wait,
    Ask,
    Connect(String),
}

/// La dernière imprimante utilisée passe d'abord. À défaut, une imprimante seule est évidente à
/// l'ouverture ; ensuite, ou s'il y en a plusieurs, on ne change jamais d'imprimante sans demander.
fn pick(found: &[Device], wanted: Option<&str>, met: bool, waited: Duration) -> Pick {
    let usable: Vec<_> = found.iter().filter(|d| d.supported).collect();
    if let Some(d) = usable.iter().find(|d| Some(d.id.as_str()) == wanted) {
        return Pick::Connect(d.id.clone());
    }
    match usable[..] {
        [] => Pick::Wait,
        _ if waited < SETTLE_TIME => Pick::Wait,
        [d] if !met => Pick::Connect(d.id.clone()),
        _ => Pick::Ask,
    }
}

enum PageEnd {
    Done,
    Busy,
    Idle,
    Failed(Fault),
}

/// Lit une réponse reçue après la fin d'une page : accusé, erreur, ou octet d'état.
fn page_end(r: &[u8]) -> PageEnd {
    if r.first() == Some(&0xAA) || r.starts_with(b"OK") {
        return PageEnd::Done;
    }
    if let Some(f) = fault_frame(r) {
        return PageEnd::Failed(f);
    }
    match r {
        [b] => match decode_status(*b).0 {
            Some(f) if f != Fault::Battery => PageEnd::Failed(f),
            _ if b & 0x01 != 0 => PageEnd::Busy,
            _ => PageEnd::Idle,
        },
        _ => PageEnd::Busy,
    }
}

/// En-tête `GS v 0` suivi des lignes, avec l'avance jusqu'au bord de coupe en fin de rouleau.
fn raster(page: &Page, paper: Paper, last: bool) -> Vec<u8> {
    let rows = match paper {
        Paper::Roll => page.rows,
        _ => page.rows.saturating_sub(SHEET_FOOT).max(1),
    }
    .min(u16::MAX as usize - TEAR_ROWS);
    let tail = if paper == Paper::Roll && last { TEAR_ROWS } else { 0 };
    let mut out = Vec::with_capacity(8 + (rows + tail) * ROW_BYTES);
    out.extend([0x1D, 0x76, 0x30, 0x00]);
    out.extend((ROW_BYTES as u16).to_le_bytes());
    out.extend(((rows + tail) as u16).to_le_bytes());
    out.extend(&page.bits()[..(rows * ROW_BYTES).min(page.rows * ROW_BYTES)]);
    out.resize(8 + (rows + tail) * ROW_BYTES, 0);
    out
}

/// `00 nn`, nn en %.
fn battery_level(r: &[u8]) -> Option<u8> {
    match r {
        [0, n @ 1..=100] => Some(*n),
        _ => None,
    }
}

/// La tête tire beaucoup de courant sur les zones noires : la tension chute un instant et l'imprimante
/// se dit « batterie faible » alors qu'elle est chargée. Seule la charge mesurée fait foi.
fn credible(f: Fault, battery: Option<u8>) -> bool {
    f != Fault::Battery || battery.is_some_and(|n| n <= LOW_BATTERY)
}

fn decode_status(b: u8) -> (Option<Fault>, bool) {
    let fault = match b {
        b if b & 0x02 != 0 => Some(Fault::Cover),
        b if b & 0x04 != 0 => Some(Fault::Paper),
        b if b & 0x50 != 0 => Some(Fault::Hot),
        b if b & 0x08 != 0 => Some(Fault::Battery),
        _ => None,
    };
    (fault, b & 0x20 != 0)
}

/// Trame d'erreur spontanée : `FF nn`.
fn fault_frame(b: &[u8]) -> Option<Fault> {
    match b {
        [0xFF, f] if f & 0x02 != 0 => Some(Fault::Cover),
        [0xFF, f] if f & 0x04 != 0 => Some(Fault::Paper),
        [0xFF, f] if f & 0x01 != 0 => Some(Fault::Hot),
        [0xFF, f] if f & 0x08 != 0 => Some(Fault::Battery),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(rows: usize) -> Page {
        Page::new(&vec![0xA5; rows * ROW_BYTES])
    }

    #[test]
    fn sheet_raster_has_exact_header_and_length() {
        let r = raster(&page(100 + SHEET_FOOT), Paper::Sheet, true);
        assert_eq!(r[..8], [0x1D, 0x76, 0x30, 0, 206, 0, 100, 0]);
        assert_eq!(r.len(), 8 + 100 * ROW_BYTES);
    }

    #[test]
    fn sheet_never_spills_onto_the_next_one() {
        // Étiquette de 40 mm, A5, A4, Légal.
        for (rows, sent) in [(320, 304), (1680, 1664), (2376, 2360), (2848, 2832)] {
            let r = raster(&page(rows), Paper::Sheet, true);
            assert_eq!(u16::from_le_bytes([r[6], r[7]]), sent);
            assert_eq!(r.len(), 8 + sent as usize * ROW_BYTES);
        }
    }

    #[test]
    fn roll_feeds_to_the_tear_bar_only_at_the_end() {
        assert_eq!(raster(&page(10), Paper::Roll, false).len(), 8 + 10 * ROW_BYTES);
        let r = raster(&page(10), Paper::Roll, true);
        assert_eq!(r.len(), 8 + (10 + TEAR_ROWS) * ROW_BYTES);
        assert!(r[8 + 10 * ROW_BYTES..].iter().all(|b| *b == 0));
    }

    #[test]
    fn end_of_page_is_read_from_every_known_reply() {
        assert!(matches!(page_end(&[0xAA]), PageEnd::Done));
        assert!(matches!(page_end(b"OK\r\n"), PageEnd::Done));
        assert!(matches!(page_end(&[0x01]), PageEnd::Busy));
        assert!(matches!(page_end(&[0x00]), PageEnd::Idle));
        assert!(matches!(page_end(&[0x08]), PageEnd::Idle));
        assert!(matches!(page_end(&[0x05]), PageEnd::Failed(Fault::Paper)));
        assert!(matches!(page_end(&[0xFF, 0x02]), PageEnd::Failed(Fault::Cover)));
    }

    #[test]
    fn the_right_printer_is_picked() {
        let d = |id: &str, name| device(id.into(), name);
        let (a, b, label) = (d("a", "FICHERO_6181_BLE"), d("b", "FICHERO_6181_BLE"), d("c", "FICHERO_5836"));
        let (soon, late) = (Duration::from_millis(500), Duration::from_secs(3));
        let connects = |p: Pick, id: &str| matches!(p, Pick::Connect(x) if x == id);
        assert_eq!((a.name.as_str(), a.supported, label.name.as_str(), label.supported), ("Fichero 6181", true, "Fichero 5836", false));
        // La dernière utilisée est reprise tout de suite, même parmi d'autres.
        assert!(connects(pick(&[a.clone(), b.clone()], Some("b"), false, soon), "b"));
        // Seule : on laisse le temps aux autres d'apparaître, puis on la prend.
        assert!(matches!(pick(std::slice::from_ref(&a), None, false, soon), Pick::Wait));
        assert!(connects(pick(&[a.clone(), label.clone()], None, false, late), "a"));
        // Plusieurs, ou une autre que celle qu'on vient de perdre : l'utilisateur choisit.
        assert!(matches!(pick(&[a.clone(), b.clone()], None, false, late), Pick::Ask));
        assert!(matches!(pick(&[a], Some("b"), true, late), Pick::Ask));
        assert!(matches!(pick(&[label], None, false, late), Pick::Wait));
    }

    #[test]
    fn a_voltage_dip_is_not_a_low_battery() {
        assert!(!credible(Fault::Battery, Some(77)));
        assert!(!credible(Fault::Battery, None));
        assert!(credible(Fault::Battery, Some(15)));
        assert!(credible(Fault::Paper, Some(77)));
    }

    #[test]
    fn only_a_battery_reply_sets_the_battery() {
        assert_eq!(battery_level(&[0x00, 0x52]), Some(82));
        assert_eq!(battery_level(&[0x00]), None); // état
        assert_eq!(battery_level(&[0x01]), None);
        assert_eq!(battery_level(b"OK"), None);
        assert_eq!(battery_level(b"OK\r\n"), None);
    }

    #[test]
    fn status_reports_the_most_useful_fault() {
        assert_eq!(decode_status(0x00), (None, false));
        assert_eq!(decode_status(0x20), (None, true));
        assert_eq!(decode_status(0x06).0, Some(Fault::Cover));
        assert_eq!(decode_status(0x0C).0, Some(Fault::Paper));
        assert_eq!(decode_status(0x40).0, Some(Fault::Hot));
    }

    #[test]
    fn replies_are_not_mistaken_for_errors() {
        assert_eq!(fault_frame(b"OK"), None);
        assert_eq!(fault_frame(&[0xAA]), None);
        assert_eq!(fault_frame(&[0x02, 0x0F, 0x00, 0xFF]), None);
        assert_eq!(fault_frame(&[0xFF, 0x04]), Some(Fault::Paper));
    }
}
