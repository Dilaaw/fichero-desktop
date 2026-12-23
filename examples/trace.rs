//! Journal brut des échanges en mode feuille. L'image envoyée est blanche : le papier avance sans être imprimé.
//! Sans argument : relit seulement l'état et la batterie.
//! Arguments : nombre de lignes, attente après l'image (ms), attente après « feuille suivante » (ms).
use fichero::ble::{Ble, Event};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

struct Trace {
    ble: Ble,
    rx: Receiver<Event>,
    t0: Instant,
    credits: usize,
    packet: usize,
    linked: bool,
}

impl Trace {
    fn log(&self, what: &str) {
        println!("{:>7.2} s  {what}", self.t0.elapsed().as_secs_f32());
    }
    fn take(&mut self, wait: Duration) -> Option<bool> {
        match self.rx.recv_timeout(wait).ok()? {
            Event::Flow(b) => {
                match b[..] {
                    [1, n, ..] => self.credits += n as usize,
                    [2, lo, hi, ..] => self.packet = lo as usize | (hi as usize) << 8,
                    _ => self.log(&format!("flux inconnu {b:02X?}")),
                }
                Some(false)
            }
            Event::Reply(b) => {
                self.log(&format!("   ← {b:02X?}  {:?}", String::from_utf8_lossy(&b)));
                Some(false)
            }
            Event::PoweredOn => {
                self.ble.scan(true);
                Some(false)
            }
            Event::Found(id, name) => {
                self.log(&format!("trouvée : {name} ({id})"));
                if !self.linked && name.contains("6181") {
                    self.linked = self.ble.connect(&id);
                }
                Some(false)
            }
            Event::Ready(_) => Some(true),
            Event::Lost => {
                self.log("liaison perdue");
                Some(false)
            }
            _ => Some(false),
        }
    }
    fn listen(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.take(end.saturating_duration_since(Instant::now()));
        }
    }
    fn send(&mut self, name: &str, bytes: &[u8]) {
        self.log(&format!("→ {name}"));
        for c in bytes.chunks(self.packet) {
            while self.credits == 0 || self.ble.write(c) != Some(true) {
                self.take(Duration::from_millis(100));
            }
            self.credits -= 1;
        }
    }
}

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).map(|s| s.parse().expect("nombre")).collect();
    let (rows, after_image, after_next) = if a.is_empty() { (0, 0, 0) } else { (a[0] as usize, a[1], a[2]) };
    let (tx, rx) = channel();
    let ble = Ble::start(move |e| drop(tx.send(e)));
    let mut t = Trace { ble, rx, t0: Instant::now(), credits: 0, packet: 185, linked: false };
    while !t.take(Duration::from_secs(15)).expect("imprimante introuvable") {}
    t.listen(300);
    t.log(&format!("prête, {} crédits, paquets de {}", t.credits, t.packet));
    t.send("état", &[0x10, 0xFF, 0x40]);
    t.listen(300);
    if a.is_empty() {
        for _ in 0..6 {
            t.listen(1500);
            t.send("état", &[0x10, 0xFF, 0x40]);
            t.listen(200);
            t.send("batterie", &[0x10, 0xFF, 0x50, 0xF1]);
        }
        return t.listen(500);
    }
    t.send("papier : feuille", &[0x10, 0xFF, 0x10, 3, 3]);
    t.listen(300);
    t.send("réveil", &[0; 12]);
    t.send("début", &[0x10, 0xFF, 0xFE, 1]);
    t.listen(300);
    let mut img = vec![0x1D, 0x76, 0x30, 0, 206, 0];
    img.extend((rows as u16).to_le_bytes());
    img.resize(8 + rows * 206, 0);
    t.send("image blanche", &img);
    t.log("image envoyée");
    t.listen(after_image);
    t.send("feuille suivante", &[0x1D, 0x0C]);
    t.listen(after_next);
    t.send("fin", &[0x10, 0xFF, 0xFE, 0x45]);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(50) {
        t.send("état", &[0x10, 0xFF, 0x40]);
        t.listen(500);
    }
}
