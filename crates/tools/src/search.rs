//! The search shared by the « Composants » card and the navigator (docs/ui/components-library.md#search):
//! a name typed, matched without case nor diacritics.

use skraft_i18n::fold;

/// What is typed in a search field, ready to match: trimmed, folded once.
#[derive(Clone, Debug, Default)]
pub struct Matcher {
    needle: String,
}

impl Matcher {
    pub fn new(text: &str) -> Matcher {
        Matcher { needle: fold(text.trim()) }
    }

    /// Does it filter anything out (something typed)?
    pub fn is_active(&self) -> bool {
        !self.needle.is_empty()
    }

    /// Does one of `names` hold the text typed (case and diacritics ignored)? Any, when none is.
    pub fn name<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> bool {
        self.needle.is_empty() || names.into_iter().any(|n| fold(n).contains(&self.needle))
    }

    /// Does each word typed stand in one of `names` (case and diacritics ignored)? « chêne 18 »:
    /// an oak part named « … 18 », or one in « Chêne 18 ». Any, when none is typed.
    pub fn words<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> bool {
        let names: Vec<String> = names.into_iter().map(fold).collect();
        self.needle.split_whitespace().all(|w| names.iter().any(|n| n.contains(w)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_stands_in_one_name() {
        let m = Matcher::new("  chene 18 ");
        assert!(m.words(["Tablette 18", "Chêne massif"]), "each word in a name of its own");
        assert!(!m.words(["Tablette 22", "Chêne massif"]), "a word missing");
        assert!(Matcher::new("").words(["x"]), "nothing typed: all");
        assert!(Matcher::new("ÉTA").words(["etagere"]), "case and accents ignored");
    }

    #[test]
    fn names_match_without_case_nor_accents() {
        let m = Matcher::new(" etag ");
        assert!(m.is_active() && m.name(["Étagère#2"]));
        assert!(m.name(["Gauche", "ÉTAGÈRE"]), "any of the names");
        assert!(!m.name(["Pied"]));
        let none = Matcher::new("  ");
        assert!(!none.is_active() && none.name(["Pied"]), "nothing typed: everything");
    }
}
