//! Automatic layout of the MCD: a force-directed placement, in the manner of
//! Fruchterman and Reingold, adapted to rectangles of real size.
//!
//! The result depends on the model and the sizes only, not on the current
//! positions: the same model is always laid out the same way. Cards never
//! overlap, their top left corners are on the grid and every coordinate is at
//! least one grid step.
//!
//! ```
//! use layout::AutoLayout;
//! use neoloop_core::{AddEntity, Editor};
//!
//! let mut editor = Editor::default();
//! editor.execute(AddEntity::new("Client")).unwrap();
//! let command = AutoLayout::new(editor.model());
//! editor.execute(command).unwrap();
//! ```

mod simulation;

use neoloop_core::{AssociationId, Command, CommandError, EntityId, Model, Position};

/// The step of the grid cards are placed on, in model units.
pub const GRID: f32 = 40.0;
/// Minimum widths of the cards.
pub const ENTITY_WIDTH: f32 = 200.0;
pub const ASSOCIATION_WIDTH: f32 = 140.0;
/// Height of a card without attributes.
pub const CARD_HEIGHT: f32 = 44.0;
/// Height added by each attribute.
pub const ROW_HEIGHT: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Object {
    Entity(EntityId),
    Association(AssociationId),
}

/// Size of a card, in model units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

pub fn card_height(attributes: usize) -> f32 {
    CARD_HEIGHT + ROW_HEIGHT * attributes as f32
}

/// An estimate of the size of a card, for callers which cannot measure texts.
/// It errs on the wide side, so that cards drawn from it do not overlap.
///
/// # Panics
///
/// If the object is not in the model.
pub fn default_size(model: &Model, object: Object) -> Size {
    let (name, attributes, minimum, type_room) = match object {
        Object::Entity(id) => {
            let entity = &model.entities[id];
            (&entity.name, &entity.attributes, ENTITY_WIDTH, 120.0)
        }
        Object::Association(id) => {
            let association = &model.associations[id];
            let attributes = &association.attributes;
            (&association.name, attributes, ASSOCIATION_WIDTH, 0.0)
        }
    };
    let longest = attributes
        .iter()
        .filter_map(|&id| model.attributes.get(id))
        .map(|a| 8.0 * a.conceptual_name.chars().count() as f32 + type_room)
        .fold(9.0 * name.chars().count() as f32, f32::max);
    Size {
        width: ((longest + 36.0).max(minimum) / GRID).ceil() * GRID,
        height: card_height(attributes.len()),
    }
}

/// The new position of every entity and association of the model, given the
/// size of each card.
pub fn arrange(model: &Model, size: impl Fn(Object) -> Size) -> Vec<(Object, Position)> {
    let objects: Vec<Object> = model
        .entities
        .keys()
        .map(Object::Entity)
        .chain(model.associations.keys().map(Object::Association))
        .collect();
    let sizes: Vec<Size> = objects.iter().map(|&object| size(object)).collect();
    let entity_count = model.entities.len();
    let legs: Vec<Vec<usize>> = model
        .associations
        .values()
        .map(|association| {
            let mut linked: Vec<usize> = association
                .legs
                .iter()
                .filter_map(|leg| model.entities.keys().position(|id| id == leg.entity_id))
                .collect();
            linked.sort_unstable();
            linked.dedup();
            linked
        })
        .collect();
    let positions = simulation::place(&sizes, entity_count, &legs);
    objects.into_iter().zip(positions).collect()
}

/// Moves every object to its place in the layout, as one step of the history.
pub struct AutoLayout {
    /// The positions to set: the new ones before `apply`, the old ones after.
    moves: Vec<(Object, Position)>,
    /// The moved CIF circles, which go back to their association: none before
    /// `apply`, what was removed after.
    circles: Vec<(AssociationId, Vec<Option<Position>>)>,
}

impl AutoLayout {
    /// A layout from estimated card sizes.
    pub fn new(model: &Model) -> Self {
        Self::with_sizes(model, |object| default_size(model, object))
    }

    pub fn with_sizes(model: &Model, size: impl Fn(Object) -> Size) -> Self {
        let moved = model.associations.iter();
        Self {
            moves: arrange(model, size),
            circles: moved
                .filter(|(_, a)| !a.cif_positions.is_empty())
                .map(|(id, _)| (id, Vec::new()))
                .collect(),
        }
    }

    /// Whether every object already is where the command would put it.
    pub fn is_noop(&self, model: &Model) -> bool {
        let placed = |&(object, target): &(Object, Position)| {
            let current = match object {
                Object::Entity(id) => model.entities.get(id).map(|e| e.position),
                Object::Association(id) => model.associations.get(id).map(|a| a.position),
            };
            current == Some(target)
        };
        self.circles.is_empty() && self.moves.iter().all(placed)
    }

    fn swap(&mut self, model: &mut Model) {
        for (object, position) in &mut self.moves {
            let current = match *object {
                Object::Entity(id) => &mut model.entities[id].position,
                Object::Association(id) => &mut model.associations[id].position,
            };
            std::mem::swap(current, position);
        }
        for (id, circles) in &mut self.circles {
            std::mem::swap(&mut model.associations[*id].cif_positions, circles);
        }
    }
}

impl Command for AutoLayout {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        // Checked first, so that a refused command changes nothing.
        for &(object, _) in &self.moves {
            match object {
                Object::Entity(id) if !model.entities.contains_key(id) => {
                    return Err(CommandError::UnknownEntity);
                }
                Object::Association(id) if !model.associations.contains_key(id) => {
                    return Err(CommandError::UnknownAssociation);
                }
                _ => {}
            }
        }
        self.swap(model);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        self.swap(model);
    }
}

#[cfg(test)]
mod tests;
