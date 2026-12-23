//! Imprime une petite bande de réglage : cadre au bord de la tête, règle en centimètres, aplats.
use fichero::printer::*;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() {
    let (tx, rx) = mpsc::channel::<Result<State, String>>();
    let tx2 = tx.clone();
    let p = Printer::start(
        None,
        move |s| drop(tx.send(Ok(s.clone()))),
        move |o| {
            drop(tx2.send(Err(match o {
                Outcome::Done(_) => "terminée".into(),
                Outcome::Cancelled(_) => "annulée".into(),
                Outcome::Failed(_, f) => format!("échec : {f:?}"),
            })))
        },
    );
    let (w, h) = (ROW_BYTES * 8, 200usize);
    let mut bits = vec![0u8; ROW_BYTES * h];
    let mut dot = |x: usize, y: usize| bits[y * ROW_BYTES + x / 8] |= 0x80 >> (x % 8);
    for y in 0..h {
        for x in 0..w {
            let frame = x < 3 || x >= w - 3 || y < 3 || y >= h - 3;
            let tick = x % 80 < 2 && y < if x % 400 < 2 { 60 } else { 30 };
            let patch = (90..150).contains(&y)
                && match x / 200 {
                    1 => true,
                    2 => (x + y) % 2 == 0,
                    3 => x % 4 == 0 && y % 4 == 0,
                    4 => x % 8 == 0,
                    5 => y % 8 == 0,
                    _ => false,
                };
            if frame || tick || patch {
                dot(x, y);
            }
        }
    }
    let end = Instant::now() + Duration::from_secs(40);
    let mut started = None;
    while let Ok(m) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        match m {
            Ok(s) if s.link == LinkState::Ready && s.battery.is_some() && started.is_none() => {
                started = Some(Instant::now());
                println!("prête, défaut : {:?}", s.fault);
                p.send(Ctl::Print(Job { id: 1, pages: vec![Page::new(&bits)], order: vec![0], density: 2, paper: Paper::Roll }));
            }
            Ok(s) => {
                if let (Some(j), Some(t)) = (s.job, started) {
                    println!("{:>5} ms  {} %", t.elapsed().as_millis(), j.percent)
                }
            }
            Err(o) => {
                println!("{:>5} ms  {o}", started.unwrap().elapsed().as_millis());
                return;
            }
        }
    }
    println!("délai dépassé");
}
