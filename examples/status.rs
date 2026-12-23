//! Affiche l'état de l'imprimante, sans rien imprimer.
use std::time::Duration;
fn main() {
    let _p = fichero::printer::Printer::start(None, |s| println!("{}", serde_json::to_string(s).unwrap()), |_| {});
    std::thread::sleep(Duration::from_secs(12));
}
