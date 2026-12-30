//! What the parts list asks of the drawing (docs/ui/parts-list.md#laying-out): a sheet with
//! views of some parts, their marks, their parts list, or one a part.

use skraft_model::{Id, Paper, Subject};

#[derive(Clone, Debug, PartialEq)]
pub struct LayOut {
    /// In their order; one at least.
    pub sheets: Vec<SheetAsked>,
    /// Each sheet's name written at its top.
    pub titled: bool,
    pub views: ViewsAsked,
    /// On three views only.
    pub dims: DimsAsked,
    pub marks: MarksAsked,
    pub table: TableAsked,
    /// The presentation its sheets go to; none: a new one.
    pub presentation: Option<Id>,
    pub paper: Paper,
}

/// One of its sheets.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetAsked {
    pub subject: Subject,
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewsAsked {
    Iso,
    /// A view and two projected from it.
    Three,
    ThreeAndIso,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimsAsked {
    None,
    Overall,
    /// The overall ones, and where and what a part's machinings are.
    Machinings,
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
