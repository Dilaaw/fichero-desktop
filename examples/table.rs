//! Affiche les lignes lues dans un tableau. Outil de développement uniquement.
use fichero::lang::Locale;

fn main() {
    let locale = Locale::choose(std::env::var("FICHERO_LOCALE").as_deref().unwrap_or("fr-FR"), None);
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("fichier");
        match fichero::table::read(&bytes, path.rsplit('.').next().unwrap_or(""), locale) {
            Ok(t) => {
                println!("{path} : {} lignes, suite : {}", t.rows.len(), t.more);
                t.rows.iter().take(6).for_each(|r| println!("  {r:?}"));
            }
            Err(e) => println!("{path} : {e:?}"),
        }
    }
}
