//! Documents et images, enregistrés en fichiers simples dans « Application Support ».

use std::collections::HashSet;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

pub struct Store {
    docs: PathBuf,
    assets: PathBuf,
}

/// Les noms viennent de l'interface : on n'accepte rien qui puisse sortir du dossier.
fn safe(id: &str) -> io::Result<&str> {
    let ok = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if ok { Ok(id) } else { Err(io::ErrorKind::InvalidInput.into()) }
}

/// Écrit à côté puis renomme, pour ne jamais laisser un document à moitié enregistré.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)
}

impl Store {
    pub fn open(root: &Path) -> io::Result<Self> {
        let s = Self { docs: root.join("docs"), assets: root.join("assets") };
        fs::create_dir_all(&s.docs)?;
        fs::create_dir_all(&s.assets)?;
        Ok(s)
    }

    fn doc_path(&self, id: &str) -> io::Result<PathBuf> {
        Ok(self.docs.join(format!("{}.json", safe(id)?)))
    }

    /// Tous les documents, sans décoder les fichiers abîmés.
    pub fn list(&self) -> Vec<serde_json::Value> {
        let files = fs::read_dir(&self.docs).into_iter().flatten().flatten();
        files.filter_map(|f| serde_json::from_slice(&fs::read(f.path()).ok()?).ok()).collect()
    }

    pub fn save(&self, id: &str, json: &[u8]) -> io::Result<()> {
        write(&self.doc_path(id)?, json)
    }

    pub fn delete(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.doc_path(id)?)
    }

    pub fn add_asset(&self, bytes: &[u8]) -> io::Result<String> {
        let mut h = DefaultHasher::new();
        bytes.hash(&mut h);
        let id = format!("{:x}-{:016x}", bytes.len(), h.finish());
        let path = self.assets.join(&id);
        if !path.exists() {
            write(&path, bytes)?;
        }
        Ok(id)
    }

    pub fn asset(&self, id: &str) -> io::Result<Vec<u8>> {
        fs::read(self.assets.join(safe(id)?))
    }

    /// Supprime les images qu'aucun document n'utilise plus. À n'appeler qu'au démarrage.
    pub fn sweep(&self) -> io::Result<()> {
        let mut used = HashSet::new();
        for f in fs::read_dir(&self.docs)?.flatten() {
            // Un document illisible pourrait citer des images : dans le doute, on ne supprime rien.
            let doc: serde_json::Value = serde_json::from_slice(&fs::read(f.path())?).map_err(io::Error::other)?;
            collect_assets(&doc, &mut used);
        }
        for f in fs::read_dir(&self.assets)?.flatten() {
            if !used.contains(&*f.file_name().to_string_lossy()) {
                fs::remove_file(f.path())?;
            }
        }
        Ok(())
    }
}

fn collect_assets(v: &serde_json::Value, used: &mut HashSet<String>) {
    match v {
        serde_json::Value::Array(a) => a.iter().for_each(|v| collect_assets(v, used)),
        serde_json::Value::Object(o) => {
            if let Some(id) = o.get("asset").and_then(|a| a.as_str()) {
                used.insert(id.to_owned());
            }
            o.values().for_each(|v| collect_assets(v, used));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fichero-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn sweep_keeps_used_images_only() {
        let dir = temp("sweep");
        let s = Store::open(&dir).unwrap();
        let (kept, lost) = (s.add_asset(b"gardee").unwrap(), s.add_asset(b"orpheline").unwrap());
        s.save("a", format!(r#"{{"pages":[{{"objects":[{{"asset":"{kept}"}}]}}]}}"#).as_bytes()).unwrap();
        s.sweep().unwrap();
        assert!(s.asset(&kept).is_ok());
        assert!(s.asset(&lost).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sweep_touches_nothing_if_a_document_is_damaged() {
        let dir = temp("damaged");
        let s = Store::open(&dir).unwrap();
        let id = s.add_asset(b"image").unwrap();
        s.save("a", b"{abime").unwrap();
        assert!(s.sweep().is_err());
        assert!(s.asset(&id).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        let dir = temp("names");
        let s = Store::open(&dir).unwrap();
        for id in ["../x", "a/b", "", "."] {
            assert!(s.save(id, b"{}").is_err(), "{id:?}");
            assert!(s.asset(id).is_err(), "{id:?}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
