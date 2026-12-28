//! Compares names on paper with the tenant's medicines. The model has no part in this.
use laravel::db;

/// Words and numbers, in lower case. `Dolo-650` and `DOLO 650` are the same. A decimal point stays, because
/// 2.5 mg isn't 25 mg.
fn words(text: &str) -> Vec<String> {
    let characters: Vec<_> = text.to_lowercase().chars().collect();
    let mut words: Vec<String> = Vec::new();
    let mut before = ' ';
    for (index, &character) in characters.iter().enumerate() {
        let digit = |at: Option<&char>| at.is_some_and(char::is_ascii_digit);
        let point =
            character == '.' && index > 0 && digit(characters.get(index - 1)) && digit(characters.get(index + 1));
        if character.is_alphanumeric() || point {
            let numeric = |c: char| c.is_ascii_digit() || c == '.';
            match words.last_mut() {
                Some(word) if before != ' ' && numeric(before) == numeric(character) => word.push(character),
                _ => words.push(character.to_string()),
            }
            before = character;
        } else {
            before = ' ';
        }
    }

    words
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The one medicine with this very name.
    pub same: Option<i64>,
    /// Up to 5 to choose from, the likeliest first.
    pub similar: Vec<i64>,
}

pub struct Names(Vec<(i64, Vec<String>)>);

impl Names {
    /// shortcut: reads every active name of the tenant, use a search index when that takes too long.
    pub async fn of(tenant_id: i64) -> laravel::Result<Self> {
        let names = db::query!(
            "SELECT id, name FROM medicines WHERE tenant_id = {tenant_id} AND status = 'active' ORDER BY id"
        )
        .select_as::<(i64, String)>()
        .await?;

        Ok(Self::new(names))
    }

    fn new(names: Vec<(i64, String)>) -> Self {
        Self(names.into_iter().map(|(id, name)| (id, words(&name))).collect())
    }

    pub fn find(&self, written: &str) -> Found {
        let written = words(written);
        if written.is_empty() {
            return Found::default();
        }
        let same: Vec<_> = self.0.iter().filter(|(_, name)| *name == written).collect();

        // Alike means that the brand, the first real word of the name, is on the paper...
        let mut similar: Vec<_> = self
            .0
            .iter()
            .filter(|(_, name)| {
                name.iter()
                    .find(|word| word.chars().count() > 2)
                    .is_some_and(|brand| written.contains(brand))
            })
            .map(|(id, name)| {
                let shared = name.iter().filter(|word| written.contains(word)).count();
                (name.len() - shared, usize::MAX - shared, *id)
            })
            .collect();
        similar.sort_unstable();
        similar.truncate(5);

        Found {
            same: (same.len() == 1).then(|| same[0].0),
            similar: similar.into_iter().map(|(_, _, id)| id).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_matches_only_itself() {
        let names = Names::new(
            [
                "Dolo 650",
                "Dolo 500",
                "Amlo 2.5 mg",
                "Amlo 25 mg",
                "Telma 40",
                "Combi 5/40",
                "Combi 540",
                "Twin",
                "TWIN",
            ]
            .iter()
            .enumerate()
            .map(|(id, name)| (id as i64, name.to_string()))
            .collect(),
        );
        for (written, same) in [
            ("DOLO-650", Some(0)),
            ("Dolo650", Some(0)),
            ("Dolo", None),
            ("Dolo 65", None),
            ("Amlo 2.5mg", Some(2)),
            ("AMLO 25MG", Some(3)),
            ("Combi 5-40", Some(5)),
            ("Combi540", Some(6)),
            // Two medicines have this name, so a person must say which...
            ("Twin", None),
            ("", None),
        ] {
            assert_eq!(names.find(written).same, same, "{written}");
        }
        assert_eq!(names.find("Tab Dolo 500 strip of 15").similar, [1, 0]);
        assert!(names.find("Paracetamol 650").similar.is_empty());
    }
}
