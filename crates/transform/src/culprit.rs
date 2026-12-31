//! Finds the object of the conceptual model that a [`TransformError`] is about.

use neoloop_core::{AssociationId, EntityId, Model};

use crate::{TransformError, logical_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Object {
    Entity(EntityId),
    Association(AssociationId),
}

/// The object to fix. Errors carry names, so this must be called on the model
/// that was refused.
pub fn culprit(model: &Model, error: &TransformError) -> Option<Object> {
    let association = |name: &str| {
        let mut all = model.associations.iter();
        all.find(|(_, a)| a.name == name)
            .map(|(id, _)| Object::Association(id))
    };
    let entities_of_table = |table: &str| {
        model
            .entities
            .iter()
            .filter(|(_, e)| logical_name(&e.logic_name, &e.name) == table)
            .map(|(id, _)| Object::Entity(id))
            .collect::<Vec<_>>()
    };
    let association_of_table = |table: &str| {
        let mut all = model.associations.iter();
        all.find(|(_, a)| logical_name(&a.logic_name, &a.name) == table)
            .map(|(id, _)| Object::Association(id))
    };
    match error {
        TransformError::MissingIdentifier(name) => model
            .entities
            .iter()
            .find(|(_, e)| e.name == *name)
            .map(|(id, _)| Object::Entity(id)),
        // The later of the two objects is the one that clashes.
        TransformError::DuplicateTable(table) => match entities_of_table(table)[..] {
            [_, .., last] => Some(last),
            ref one => association_of_table(table).or(one.first().copied()),
        },
        TransformError::DuplicateColumn { table, .. } => entities_of_table(table)
            .first()
            .copied()
            .or_else(|| association_of_table(table)),
        TransformError::UnsupportedAssociation(name)
        | TransformError::InvalidIdentification(name)
        | TransformError::ConflictingForcedSide(name) => association(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::to_mld;

    fn refused(model: &Model) -> Option<Object> {
        culprit(model, &to_mld(model).expect_err("refused model"))
    }

    #[test]
    fn an_entity_without_identifier_is_found() {
        let mut model = Model::new();
        let id = model.add_entity("Note");

        assert_eq!(refused(&model), Some(Object::Entity(id)));
    }

    #[test]
    fn an_unsupported_association_is_found() {
        let mut model = Model::new();
        let id = model.add_association(neoloop_core::Association {
            name: "Owns".into(),
            logic_name: String::new(),
            attributes: vec![],
            legs: vec![],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        });

        assert_eq!(refused(&model), Some(Object::Association(id)));
    }
}
