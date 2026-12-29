//! An exploded view (docs/ui/drawing.md#exploded-views): its parts moved away from the middle of
//! what holds them. OpenCutList's (`viewer.js`, `fnExplodeGroup`): each occurrence goes from its
//! module's middle by as many times what separates them, less deeper down, the modules moving
//! what they hold; a component bought stays in one piece.

use std::collections::BTreeMap;

use glam::DVec3;

use super::{Resolved, Subject};
use crate::{Document, Id, PlacedPart, Source};

/// How far apart a view's parts may be moved.
pub const EXPLODE_MAX: f64 = 3.0;

/// What a view shows: its subject, and how far apart its parts are moved.
#[derive(Clone, Copy, Debug)]
pub struct Shown<'a> {
    pub subject: &'a Subject,
    /// Along each of the subject's axes. 0: as in the model; 1: what stands in the model itself
    /// half as far again from its middle.
    pub explode: DVec3,
}

impl<'a> From<&'a Subject> for Shown<'a> {
    fn from(subject: &'a Subject) -> Self {
        Shown { subject, explode: DVec3::ZERO }
    }
}

impl<'a> From<&Resolved<'a>> for Shown<'a> {
    fn from(r: &Resolved<'a>) -> Self {
        Shown { subject: r.subject, explode: r.explode }
    }
}

/// A part to move: its chain, its box where it is placed.
struct Piece {
    chain: Vec<Id>,
    bounds: (DVec3, DVec3),
    shift: DVec3,
}

/// Moves `parts` apart, `explode` times along each axis.
pub(super) fn move_apart(doc: &Document, parts: &mut [PlacedPart], explode: DVec3) {
    if explode == DVec3::ZERO {
        return;
    }
    let mut pieces: Vec<Piece> = parts
        .iter()
        .map(|p| {
            let (lo, hi) = p.shape.bounds().ok().or_else(|| p.shape.vertex_bounds()).unwrap_or_default();
            Piece { chain: p.path.chain().collect(), bounds: crate::kernel::placed_bounds(&p.transform, lo, hi), shift: DVec3::ZERO }
        })
        .collect();
    let all: Vec<usize> = (0..pieces.len()).collect();
    spread(doc, &mut pieces, &all, 0, explode, 1.0);
    for (part, piece) in parts.iter_mut().zip(&pieces) {
        part.transform.translation += piece.shift;
    }
}

/// The middle of the box of pieces `of`.
fn middle(pieces: &[Piece], of: &[usize]) -> DVec3 {
    let boxes = of.iter().map(|&i| pieces[i].bounds);
    boxes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) / 2.0)
}

/// Moves pieces `of`, all in one module at `level` of their chains, from its middle.
fn spread(doc: &Document, pieces: &mut [Piece], of: &[usize], level: usize, explode: DVec3, divider: f64) {
    let mut children: BTreeMap<Id, Vec<usize>> = BTreeMap::new();
    for &i in of {
        if let Some(id) = pieces[i].chain.get(level) {
            children.entry(*id).or_default().push(i);
        }
    }
    let from = middle(pieces, of);
    let divider = divider + f64::from(u8::from(children.len() > 1));
    for list in children.into_values() {
        let shift = (middle(pieces, &list) - from) * explode / divider;
        for &i in &list {
            pieces[i].shift += shift;
        }
        let path = &pieces[list[0]].chain[..=level];
        let bought = doc.component_at(path).ok().and_then(|(c, _)| doc.component(c).ok()).is_some_and(|c| c.source == Source::Bought);
        if !bought {
            spread(doc, pieces, &list, level + 1, explode, divider);
        }
    }
}
