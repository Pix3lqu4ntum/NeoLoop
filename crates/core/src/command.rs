//! Undoable mutations of a [`Model`], described in
//! `docs/adr/0002-command-engine.md`.

use slotmap::{Key, SlotMap};

use crate::{Attribute, AttributeId, Entity, EntityId, Model};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    #[error("the entity does not exist")]
    UnknownEntity,
}

/// A reversible mutation, run through [`Editor::execute`].
pub trait Command {
    /// What the caller gets back, such as the ID of a created object.
    type Output;

    /// Mutate the model. On error the model must be left untouched.
    fn apply(&mut self, model: &mut Model) -> Result<Self::Output, CommandError>;

    /// Cancel the last `apply`.
    fn revert(&mut self, model: &mut Model);
}

/// Object-safe view of [`Command`], used to store commands of any output type.
trait Recorded {
    fn redo(&mut self, model: &mut Model) -> Result<(), CommandError>;
    fn undo(&mut self, model: &mut Model);
}

impl<C: Command> Recorded for C {
    fn redo(&mut self, model: &mut Model) -> Result<(), CommandError> {
        self.apply(model).map(drop)
    }

    fn undo(&mut self, model: &mut Model) {
        self.revert(model);
    }
}

/// Owns a model and its history. The model is only mutable through commands,
/// which keeps the history consistent with it.
#[derive(Default)]
pub struct Editor {
    model: Model,
    done: Vec<Box<dyn Recorded>>,
    undone: Vec<Box<dyn Recorded>>,
}

impl Editor {
    pub fn new(model: Model) -> Self {
        Self {
            model,
            done: Vec::new(),
            undone: Vec::new(),
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn execute<C: Command + 'static>(
        &mut self,
        mut command: C,
    ) -> Result<C::Output, CommandError> {
        let output = command.apply(&mut self.model)?;
        self.done.push(Box::new(command));
        self.undone.clear();
        Ok(output)
    }

    /// Cancel the last command. Returns `false` if there is none.
    pub fn undo(&mut self) -> bool {
        let Some(mut command) = self.done.pop() else {
            return false;
        };
        command.undo(&mut self.model);
        self.undone.push(command);
        true
    }

    /// Apply the last cancelled command again. Returns `false` if there is none.
    pub fn redo(&mut self) -> bool {
        let Some(mut command) = self.undone.pop() else {
            return false;
        };
        command
            .redo(&mut self.model)
            .expect("a reverted command applies again");
        self.done.push(command);
        true
    }
}

/// An object created by a command. Undoing detaches its key instead of freeing
/// it, so that redoing gives the same ID, which later commands may hold.
enum Creation<K, V> {
    Pending(V),
    Applied(K),
    Reverted(K, V),
    /// Only observed while moving from one state to another.
    Moving,
}

impl<K: Key, V> Creation<K, V> {
    fn apply(&mut self, map: &mut SlotMap<K, V>) -> K {
        let id = match std::mem::replace(self, Self::Moving) {
            Self::Pending(value) => map.insert(value),
            Self::Reverted(id, value) => {
                map.reattach(id, value);
                id
            }
            Self::Applied(_) | Self::Moving => unreachable!("the object already exists"),
        };
        *self = Self::Applied(id);
        id
    }

    fn revert(&mut self, map: &mut SlotMap<K, V>) -> K {
        let Self::Applied(id) = *self else {
            unreachable!("only an applied command is reverted");
        };
        let value = map.detach(id).expect("the created object exists");
        *self = Self::Reverted(id, value);
        id
    }
}

pub struct AddEntity(Creation<EntityId, Entity>);

impl AddEntity {
    pub fn new(name: impl Into<String>) -> Self {
        Self(Creation::Pending(Entity::new(name)))
    }
}

impl Command for AddEntity {
    type Output = EntityId;

    fn apply(&mut self, model: &mut Model) -> Result<EntityId, CommandError> {
        Ok(self.0.apply(&mut model.entities))
    }

    fn revert(&mut self, model: &mut Model) {
        self.0.revert(&mut model.entities);
    }
}

pub struct RenameEntity {
    id: EntityId,
    /// The name to set: the new one before `apply`, the old one after.
    name: String,
}

impl RenameEntity {
    pub fn new(id: EntityId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
        }
    }
}

impl Command for RenameEntity {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let entity = model
            .entities
            .get_mut(self.id)
            .ok_or(CommandError::UnknownEntity)?;
        std::mem::swap(&mut entity.name, &mut self.name);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        std::mem::swap(&mut model.entities[self.id].name, &mut self.name);
    }
}

pub struct AddAttribute {
    entity: EntityId,
    attribute: Creation<AttributeId, Attribute>,
}

impl AddAttribute {
    pub fn new(entity: EntityId, attribute: Attribute) -> Self {
        Self {
            entity,
            attribute: Creation::Pending(attribute),
        }
    }
}

impl Command for AddAttribute {
    type Output = AttributeId;

    fn apply(&mut self, model: &mut Model) -> Result<AttributeId, CommandError> {
        let entity = model
            .entities
            .get_mut(self.entity)
            .ok_or(CommandError::UnknownEntity)?;
        let id = self.attribute.apply(&mut model.attributes);
        entity.attributes.push(id);
        Ok(id)
    }

    fn revert(&mut self, model: &mut Model) {
        let id = self.attribute.revert(&mut model.attributes);
        model.entities[self.entity]
            .attributes
            .retain(|attribute| *attribute != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DataType;

    fn attribute(name: &str) -> Attribute {
        Attribute {
            conceptual_name: name.into(),
            logic_name: name.into(),
            data_type: DataType::Counter,
            is_nullable: false,
            is_unique: false,
            is_identifier: false,
            complement: String::new(),
            comment: String::new(),
        }
    }

    #[test]
    fn undo_and_redo_replay_the_history_with_the_same_ids() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Customer")).unwrap();
        editor.execute(RenameEntity::new(entity, "Client")).unwrap();
        let email = editor
            .execute(AddAttribute::new(entity, attribute("email")))
            .unwrap();

        assert!(editor.undo());
        assert!(editor.model().entities[entity].attributes.is_empty());
        assert!(editor.undo());
        assert_eq!(editor.model().entities[entity].name, "Customer");
        assert!(editor.undo());
        assert_eq!(editor.model(), &Model::new());
        assert!(!editor.undo());

        while editor.redo() {}
        assert_eq!(editor.model().entities[entity].name, "Client");
        assert_eq!(editor.model().entities[entity].attributes, vec![email]);
        assert_eq!(editor.model().attributes[email].conceptual_name, "email");
    }

    #[test]
    fn a_new_command_clears_the_redo_stack() {
        let mut editor = Editor::default();
        editor.execute(AddEntity::new("A")).unwrap();
        editor.undo();
        editor.execute(AddEntity::new("B")).unwrap();

        assert!(!editor.redo());
        assert_eq!(editor.model().entities.len(), 1);
    }

    #[test]
    fn a_failed_command_is_not_recorded() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("A")).unwrap();
        editor.undo();

        assert_eq!(
            editor.execute(RenameEntity::new(entity, "B")),
            Err(CommandError::UnknownEntity)
        );
        assert_eq!(
            editor.execute(AddAttribute::new(entity, attribute("x"))),
            Err(CommandError::UnknownEntity)
        );
        assert_eq!(editor.model(), &Model::new());
        assert!(!editor.undo());
        // The redo stack survives a failed command.
        assert!(editor.redo());
    }

    #[test]
    fn a_model_saved_after_an_undo_loads_equal() {
        let mut editor = Editor::default();
        editor.execute(AddEntity::new("Kept")).unwrap();
        editor.execute(AddEntity::new("Undone")).unwrap();
        editor.undo();

        let json = editor.model().to_json().expect("valid model");
        assert_eq!(&Model::from_json(&json).expect("loadable"), editor.model());
    }
}
