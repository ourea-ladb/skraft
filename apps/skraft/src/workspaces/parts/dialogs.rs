//! The boxes only « Liste des pièces » opens.

pub(crate) mod cutting;
pub(crate) mod lay_out;
pub(crate) mod options;
pub(crate) mod print;

/// The notice of a box that acts on some parts of a group alone, those `limit` tells, none when it
/// acts on all: `text` of the count, set in bold.
fn limited_scope(text: impl Fn(&str) -> String, limit: super::table::Limit) -> Option<Vec<(String, bool)>> {
    use super::table::Limit;
    // Where the count goes in the text.
    const MARK: &str = "\u{1}";
    let parts = match limit {
        Limit::None => return None,
        Limit::Shown(n) => skraft_i18n::tp!("lay_out.scope_shown", n),
        Limit::Checked(n) => skraft_i18n::tp!("cutting.scope_parts", n),
    };
    Some(crate::kit::widgets::notice_parts(&text(MARK), MARK, &parts))
}
