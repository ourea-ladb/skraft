//! The occurrence paths a drawing holds (what its views show, where its dimensions are anchored,
//! which marks were moved), kept leading to the same parts when these change place in the model's
//! tree (docs/ui/drawing.md#where-parts-stand).

use std::sync::Arc;

use super::{Drawing, ElementKind, Subject, ViewKind};
use crate::{Document, EntityPath, FastMap, Id};

/// The paths a path from a module (the root, or a view's component) is replaced by: none when it
/// stays, several when what it leads to was split.
pub(crate) type Route<'a> = &'a dyn Fn(&Document, Id, &[Id]) -> Vec<Vec<Id>>;

impl Document {
    /// Every path the drawing holds, through `route`.
    pub(crate) fn reroute_drawing(&mut self, route: Route) {
        if self.drawing.is_empty() {
            return;
        }
        let mut next = Drawing::clone(&self.drawing);
        // The module the paths of what hangs on each view start from.
        let mut starts: FastMap<Id, Option<Id>> = FastMap::default();
        let mut start = |view: Id| {
            *starts.entry(view).or_insert_with(|| match self.drawing.resolve(view)?.subject {
                Subject::Component(c) => self.module(*c).is_ok().then_some(*c),
                _ => Some(self.root),
            })
        };
        // One path for another: what is anchored to a part cannot be split.
        let one = |from: Option<Id>, path: &[Id]| match route(self, from?, path).as_mut_slice() {
            [path] => Some(std::mem::take(path)),
            _ => None,
        };
        for el in next.lists_mut().flatten() {
            match &mut el.kind {
                ElementKind::View(v) => {
                    let ViewKind::Base { subject, .. } = &mut v.kind else { continue };
                    let (Subject::Occurrences(paths) | Subject::Groups { within: paths, .. }) = subject else { continue };
                    *paths = paths.drain(..).flat_map(|p| self.rerouted_paths(p, route)).collect();
                }
                ElementKind::Dimension(d) => {
                    let from = start(d.view);
                    for a in d.kind.anchors_mut() {
                        a.path = one(from, &a.path).unwrap_or_else(|| std::mem::take(&mut a.path));
                    }
                }
                ElementKind::Marks(m) => {
                    let from = start(m.view);
                    for moved in &mut m.moved {
                        let chain: Vec<Id> = moved.of.chain().collect();
                        if let Some(of) = one(from, &chain).and_then(|p| EntityPath::from_chain(&p)) {
                            moved.of = of;
                        }
                    }
                }
                _ => {}
            }
        }
        if next != *self.drawing {
            self.drawing = Arc::new(next);
        }
    }

    /// `path`, from the root, through `route`.
    fn rerouted_paths(&self, path: EntityPath, route: Route) -> Vec<EntityPath> {
        let chain: Vec<Id> = path.chain().collect();
        let to = route(self, self.root, &chain);
        if to.is_empty() {
            return vec![path];
        }
        let into = |c: &Vec<Id>| Some(EntityPath { composition: path.composition.clone(), ..EntityPath::from_chain(c)? });
        to.iter().filter_map(into).collect()
    }
}
