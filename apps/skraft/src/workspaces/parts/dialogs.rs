//! The boxes only « Liste des pièces » opens.

pub(crate) mod cutting;
pub(crate) mod lay_out;
pub(crate) mod options;
pub(crate) mod print;

/// The notice of a box that acts on the `checked` parts of a group alone (decision 0083), none
/// when none is: `text` of the count, set in bold.
fn checked_scope(text: impl Fn(&str) -> String, checked: usize) -> Option<Vec<(String, bool)>> {
    // Where the count goes in the text.
    const MARK: &str = "\u{1}";
    (checked > 0).then(|| crate::kit::widgets::notice_parts(&text(MARK), MARK, &skraft_i18n::tp!("cutting.scope_parts", checked)))
}
