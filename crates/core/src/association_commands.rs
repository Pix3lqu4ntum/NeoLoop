//! Commands editing an existing association, and the Merise rules they refuse
//! to break.

use crate::{AssociationId, Command, CommandError, Model, command::same_name};

/// Association names are unique in the model.
pub(crate) fn check_association_name(
    model: &Model,
    name: &str,
    except: Option<AssociationId>,
) -> Result<(), CommandError> {
    if name.trim().is_empty() {
        return Err(CommandError::EmptyName);
    }
    let taken = model
        .associations
        .iter()
        .any(|(id, other)| Some(id) != except && same_name(&other.name, name));
    if taken {
        return Err(CommandError::DuplicateName);
    }
    Ok(())
}

pub struct RenameAssociation {
    id: AssociationId,
    /// The name to set: the new one before `apply`, the old one after.
    name: String,
}

impl RenameAssociation {
    pub fn new(id: AssociationId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }
}

impl Command for RenameAssociation {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        if !model.associations.contains_key(self.id) {
            return Err(CommandError::UnknownAssociation);
        }
        check_association_name(model, &self.name, Some(self.id))?;
        std::mem::swap(&mut model.associations[self.id].name, &mut self.name);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        std::mem::swap(&mut model.associations[self.id].name, &mut self.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AddAssociation, AddEntity, Association, Cardinality, Editor, EntityId, Leg};

    fn association(name: &str, entities: &[EntityId]) -> Association {
        Association {
            name: name.into(),
            logic_name: String::new(),
            attributes: Vec::new(),
            legs: entities
                .iter()
                .map(|&entity_id| Leg {
                    entity_id,
                    cardinality: Cardinality::ZeroMany,
                    role: None,
                    forced_pk_side: None,
                })
                .collect(),
            comment: String::new(),
            identification: None,
            position: Default::default(),
        }
    }

    #[test]
    fn association_names_are_unique_and_not_empty() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Client")).unwrap();
        let legs = [entity, entity];
        let first = editor
            .execute(AddAssociation::new(association("Passe", &legs)))
            .unwrap();
        let second = editor
            .execute(AddAssociation::new(association("Paie", &legs)))
            .unwrap();

        assert_eq!(
            editor.execute(AddAssociation::new(association(" passe ", &legs))),
            Err(CommandError::DuplicateName)
        );
        assert_eq!(
            editor.execute(RenameAssociation::new(second, "PASSE")),
            Err(CommandError::DuplicateName)
        );
        assert_eq!(
            editor.execute(RenameAssociation::new(second, "  ")),
            Err(CommandError::EmptyName)
        );
        editor
            .execute(RenameAssociation::new(first, "passe"))
            .unwrap();
        editor.undo();
        assert_eq!(editor.model().associations[first].name, "Passe");
    }

    #[test]
    fn an_association_links_at_least_two_legs() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Client")).unwrap();

        assert_eq!(
            editor.execute(AddAssociation::new(association("Seule", &[entity]))),
            Err(CommandError::TooFewLegs)
        );
        assert!(editor.model().associations.is_empty());
    }
}
