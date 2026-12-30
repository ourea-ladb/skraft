//! What the parts list asks of the drawing (docs/ui/parts-list.md#laying-out): a sheet with a view
//! of some parts, their marks, their parts list.

use skraft_model::{Id, Paper, Subject};

#[derive(Clone, Debug, PartialEq)]
pub struct LayOut {
    pub subject: Subject,
    pub marks: MarksAsked,
    pub table: TableAsked,
    /// The presentation its sheet goes to; none: a new one.
    pub presentation: Option<Id>,
    pub paper: Paper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarksAsked {
    None,
    /// One an occurrence.
    Occurrences,
    /// One a part.
    Parts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAsked {
    None,
    One,
    ByGroup,
}
