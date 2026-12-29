//! What the parts list asks of the drawing (docs/ui/parts-list.md#laying-out): a sheet with a view
//! of some parts, their marks, their parts list.

use skraft_model::Subject;

#[derive(Clone, Debug, PartialEq)]
pub struct LayOut {
    pub subject: Subject,
    pub explode: glam::DVec3,
    pub marks: MarksAsked,
    pub table: TableAsked,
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
    ByMaterial,
}
