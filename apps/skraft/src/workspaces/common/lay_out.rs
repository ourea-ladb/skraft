//! What the parts list asks of the drawing (docs/ui/parts-list.md#laying-out): a sheet with a view
//! of some parts, their marks, their parts list.

use skraft_model::{Id, Paper, Subject};

#[derive(Clone, Debug, PartialEq)]
pub struct LayOut {
    pub subject: Subject,
    pub views: ViewsAsked,
    pub marks: MarksAsked,
    pub table: TableAsked,
    /// The presentation its sheet goes to; none: a new one.
    pub presentation: Option<Id>,
    pub paper: Paper,
    /// Its sheet's name, written at its top.
    pub title: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewsAsked {
    Iso,
    /// A view and two projected from it.
    Three,
    ThreeAndIso,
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
