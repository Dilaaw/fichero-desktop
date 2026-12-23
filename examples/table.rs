//! Affiche les lignes lues dans un tableau. Outil de développement uniquement.
fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("fichier");
        match fichero::table::read(&bytes, path.rsplit('.').next().unwrap_or("")) {
            Ok(t) => {
                println!("{path} : {} lignes, suite : {}", t.rows.len(), t.more);
                t.rows.iter().take(6).for_each(|r| println!("  {r:?}"));
            }
            Err(e) => println!("{path} : {e:?}"),
        }
    }
}
