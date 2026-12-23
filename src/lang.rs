//! Langue de l'app et façon d'écrire de la région : dates, nombres, monnaie.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Fr,
    En,
}

/// Étiquette de langue suivie telle quelle par l'interface, comme « fr-FR » ou « en-US ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Locale(&'static str);

/// La première de chaque langue sert aux autres pays : jour avant le mois, prix en euros.
const KNOWN: [&str; 13] =
    ["fr-FR", "fr-BE", "fr-CH", "fr-CA", "fr-LU", "en-IE", "en-GB", "en-US", "en-AU", "en-CA", "en-IN", "en-NZ", "en-ZA"];

impl Locale {
    /// `system` : langue de l'ordinateur ; `asked` : celle des réglages, qui l'emporte.
    /// L'anglais sert à tous ceux qui ne lisent pas le français.
    pub fn choose(system: &str, asked: Option<&str>) -> Self {
        let mut parts = system.split(['-', '_']);
        let french = match asked {
            Some("fr") => true,
            Some("en") => false,
            _ => parts.clone().next().is_some_and(|l| l.eq_ignore_ascii_case("fr")),
        };
        let lang = if french { "fr" } else { "en" };
        let region = parts.nth(1).into_iter().chain(parts).find(|p| p.len() == 2);
        let same = |k: &&&str| k.starts_with(lang) && region.is_none_or(|r| k[3..].eq_ignore_ascii_case(r));
        Self(KNOWN.iter().find(same).or_else(|| KNOWN.iter().find(|k| k.starts_with(lang))).unwrap_or(&KNOWN[0]))
    }

    pub fn tag(self) -> &'static str {
        self.0
    }

    pub fn lang(self) -> Lang {
        if self.0.starts_with("fr") { Lang::Fr } else { Lang::En }
    }

    /// Mois avant le jour, heures de 1 à 12.
    pub fn american(self) -> bool {
        self.0 == "en-US"
    }

    pub fn currency(self) -> &'static str {
        match &self.0[3..] {
            "GB" => "£",
            "US" | "AU" | "CA" | "NZ" => "$",
            "CH" => "CHF",
            "IN" => "₹",
            "ZA" => "R",
            _ => "€",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_decides_unless_asked() {
        let tag = |system, asked| Locale::choose(system, asked).tag();
        assert_eq!(tag("fr-FR", None), "fr-FR");
        assert_eq!(tag("fr", None), "fr-FR");
        assert_eq!(tag("fr_CA", None), "fr-CA");
        assert_eq!(tag("fr-MA", None), "fr-FR");
        assert_eq!(tag("en-US", None), "en-US");
        assert_eq!(tag("en-FR", None), "en-IE");
        assert_eq!(tag("nl-NL", None), "en-IE");
        assert_eq!(tag("zh-Hans-CN", None), "en-IE");
        assert_eq!(tag("", None), "en-IE");
        assert_eq!(tag("fr-FR", Some("en")), "en-IE");
        assert_eq!(tag("en-GB", Some("fr")), "fr-FR");
        assert_eq!(tag("en-CA", Some("fr")), "fr-CA");
        assert_eq!(tag("de-DE", Some("auto")), "en-IE");
    }

    /// Chaque texte de l'interface a sa version anglaise, et aucune ne reste sans emploi.
    #[test]
    fn every_text_has_an_english_version() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/ui/js");
        let english = std::fs::read_to_string(format!("{dir}/en.js")).unwrap();
        let literal = |s: &str| {
            let quote = s.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
            let end = s[1..].char_indices().scan('\0', |before, (i, c)| Some((i, c, std::mem::replace(before, c)))).find(|(_, c, before)| *c == quote && *before != '\\')?;
            Some(s[1..=end.0].to_owned())
        };
        let known: Vec<String> = english.lines().filter_map(|l| literal(l.trim_start())).collect();
        let mut used = vec![];
        for f in std::fs::read_dir(dir).unwrap() {
            let path = f.unwrap().path();
            let code = std::fs::read_to_string(&path).unwrap();
            for (i, _) in code.match_indices("tr(").filter(|(i, _)| !code[..*i].ends_with(|c: char| c.is_alphanumeric() || c == '.')) {
                let Some(text) = literal(&code[i + 3..]) else { continue };
                assert!(known.contains(&text), "{} : « {text} » n'est pas traduit", path.display());
                used.push(text);
            }
        }
        for text in &known {
            assert!(used.contains(text), "« {text} » ne sert plus");
        }
        assert!(used.len() > 100);
    }
}
