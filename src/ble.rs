//! Liaison Bluetooth LE avec les imprimantes.
//!
//! Ce module annonce les imprimantes à portée et tient une liaison à la fois. Le choix de
//! l'imprimante, les reprises et les délais appartiennent au pilote.

#[cfg_attr(target_os = "macos", path = "ble/mac.rs")]
#[cfg_attr(windows, path = "ble/windows.rs")]
mod system;
pub use system::Ble;

const SERVICE: u16 = 0xFF00;
const CHAR_WRITE: u16 = 0xFF02;
const CHAR_REPLY: u16 = 0xFF01;
const CHAR_FLOW: u16 = 0xFF03;

/// Toutes les imprimantes de la marque s'annoncent ainsi, suivi du numéro de modèle.
fn ours(name: &str) -> bool {
    name.to_uppercase().starts_with("FICHERO")
}

#[derive(Debug, Clone)]
pub enum Event {
    PoweredOff,
    PoweredOn,
    Unauthorized,
    /// Une imprimante à portée : identifiant stable sur cet ordinateur et nom annoncé.
    Found(String, String),
    /// Prête à recevoir ; contient la taille maximale d'une écriture.
    Ready(usize),
    Lost,
    Reply(Vec<u8>),
    Flow(Vec<u8>),
    CanWrite,
}
