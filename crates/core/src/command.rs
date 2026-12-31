//! Undoable mutations of a [`Model`], described in
//! `docs/adr/0002-command-engine.md`.

use slotmap::{Key, SlotMap};

use crate::association_commands::{check_association_name, check_identification};

use crate::{
    Association, AssociationId, Attribute, AttributeId, DataType, Entity, EntityId, Model, Position,
};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    #[error("the name is empty")]
    EmptyName,
    #[error("the name is already used")]
    DuplicateName,
    #[error("an identifier cannot be nullable")]
    NullableIdentifier,
    #[error("a length must be between 1 and 65535")]
    InvalidLength,
    #[error(
        "the precision must be between 1 and 65, and the scale between 2 and 14 without exceeding it"
    )]
    InvalidDecimal,
    #[error("there is no such position")]
    InvalidPosition,
    #[error("the entity does not exist")]
    UnknownEntity,
    #[error("the attribute does not exist")]
    UnknownAttribute,
    #[error("the association does not exist")]
    UnknownAssociation,
    #[error("an association links at least two legs")]
    TooFewLegs,
    #[error("there is no such leg")]
    UnknownLeg,
    #[error("relative identification applies to an association of two legs only")]
    IdentificationNotBinary,
    #[error("no leg can be added to an identifying association")]
    IdentifyingAssociation,
    #[error("a CIF belongs to an association of three legs or more")]
    CifOnBinary,
    #[error("there is no CIF on this leg")]
    UnknownCif,
    #[error("relative identification applies to a 1,1 leg only")]
    IdentificationNotOneOne,
    #[error("relative identifications cannot form a cycle")]
    IdentificationCycle,
    #[error("the key side can only be chosen for a one-to-one association")]
    NotOneToOne,
    #[error("an association has no identifier")]
    AssociationIdentifier,
    #[error("the weak entity is not linked by the association")]
    UnlinkedWeakEntity,
    #[error("attributes must be added once the association exists")]
    AttributesOnNewAssociation,
}

/// Names are compared without case or surrounding spaces.
pub(crate) fn same_name(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// Entity names are unique in the model.
fn check_entity_name(
    model: &Model,
    name: &str,
    except: Option<EntityId>,
) -> Result<(), CommandError> {
    if name.trim().is_empty() {
        return Err(CommandError::EmptyName);
    }
    let taken = model
        .entities
        .iter()
        .any(|(id, entity)| Some(id) != except && same_name(&entity.name, name));
    if taken {
        return Err(CommandError::DuplicateName);
    }
    Ok(())
}

/// Ranges of the type parameters. A length may be left unbounded.
fn check_data_type(data_type: &DataType) -> Result<(), CommandError> {
    match data_type {
        DataType::Variable(text) | DataType::Fixed(text) => match text.length {
            Some(length) if !(1..=65535).contains(&length) => Err(CommandError::InvalidLength),
            _ => Ok(()),
        },
        &DataType::Decimal { precision, scale } => {
            if (1..=65).contains(&precision) && (2..=14).contains(&scale) && scale <= precision {
                Ok(())
            } else {
                Err(CommandError::InvalidDecimal)
            }
        }
        DataType::Array(item) => check_data_type(item),
        _ => Ok(()),
    }
}

/// Attribute names are unique in the whole model, as in a Merise data
/// dictionary.
fn check_attribute(
    model: &Model,
    attribute: &Attribute,
    except: Option<AttributeId>,
) -> Result<(), CommandError> {
    let name = &attribute.conceptual_name;
    if name.trim().is_empty() {
        return Err(CommandError::EmptyName);
    }
    let taken = model
        .attributes
        .iter()
        .any(|(id, other)| Some(id) != except && same_name(&other.conceptual_name, name));
    if taken {
        return Err(CommandError::DuplicateName);
    }
    if attribute.is_identifier && attribute.is_nullable {
        return Err(CommandError::NullableIdentifier);
    }
    // A type read from a file is kept as it is until it is changed.
    let previous = except.and_then(|id| model.attributes.get(id));
    if previous.is_none_or(|previous| previous.data_type != attribute.data_type) {
        check_data_type(&attribute.data_type)?;
    }
    Ok(())
}

/// A reversible mutation, run through [`Editor::execute`]. Commands are `Send`,
/// so that an [`Editor`] can be served from any thread.
pub trait Command: Send {
    /// What the caller gets back, such as the ID of a created object.
    type Output;

    /// Mutate the model. On error the model must be left untouched.
    fn apply(&mut self, model: &mut Model) -> Result<Self::Output, CommandError>;

    /// Cancel the last `apply`.
    fn revert(&mut self, model: &mut Model);
}

/// Object-safe view of [`Command`], used to store commands of any output type.
trait Recorded: Send {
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
    done: Vec<(u64, Box<dyn Recorded>)>,
    undone: Vec<(u64, Box<dyn Recorded>)>,
    last_revision: u64,
}

impl Editor {
    pub fn new(model: Model) -> Self {
        Self {
            model,
            done: Vec::new(),
            undone: Vec::new(),
            last_revision: 0,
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
        self.last_revision += 1;
        self.done.push((self.last_revision, Box::new(command)));
        self.undone.clear();
        Ok(output)
    }

    /// Identifies the state of the model: undoing back to a state gives its
    /// revision again, and a new command never reuses one.
    pub fn revision(&self) -> u64 {
        self.done.last().map_or(0, |(revision, _)| *revision)
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// Cancel the last command. Returns `false` if there is none.
    pub fn undo(&mut self) -> bool {
        let Some((revision, mut command)) = self.done.pop() else {
            return false;
        };
        command.undo(&mut self.model);
        self.undone.push((revision, command));
        true
    }

    /// Apply the last cancelled command again. Returns `false` if there is none.
    pub fn redo(&mut self) -> bool {
        let Some((revision, mut command)) = self.undone.pop() else {
            return false;
        };
        command
            .redo(&mut self.model)
            .expect("a reverted command applies again");
        self.done.push((revision, command));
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

    pub fn at(name: impl Into<String>, position: Position) -> Self {
        let mut entity = Entity::new(name);
        entity.position = position;
        Self(Creation::Pending(entity))
    }
}

impl Command for AddEntity {
    type Output = EntityId;

    fn apply(&mut self, model: &mut Model) -> Result<EntityId, CommandError> {
        if let Creation::Pending(entity) = &self.0 {
            check_entity_name(model, &entity.name, None)?;
        }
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
        if !model.entities.contains_key(self.id) {
            return Err(CommandError::UnknownEntity);
        }
        check_entity_name(model, &self.name, Some(self.id))?;
        let entity = &mut model.entities[self.id];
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
        if !model.entities.contains_key(self.entity) {
            return Err(CommandError::UnknownEntity);
        }
        if let Creation::Pending(attribute) = &self.attribute {
            check_attribute(model, attribute, None)?;
        }
        let id = self.attribute.apply(&mut model.attributes);
        model.entities[self.entity].attributes.push(id);
        Ok(id)
    }

    fn revert(&mut self, model: &mut Model) {
        let id = self.attribute.revert(&mut model.attributes);
        model.entities[self.entity]
            .attributes
            .retain(|attribute| *attribute != id);
    }
}

/// Remove an entity, its attributes, and the associations referencing it along
/// with their attributes.
pub struct RemoveEntity {
    id: EntityId,
    removed: Option<RemovedEntity>,
}

struct RemovedEntity {
    entity: Entity,
    associations: Vec<(AssociationId, Association)>,
    attributes: Vec<(AttributeId, Attribute)>,
}

impl RemoveEntity {
    pub fn new(id: EntityId) -> Self {
        Self { id, removed: None }
    }
}

impl Command for RemoveEntity {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let entity = model
            .entities
            .detach(self.id)
            .ok_or(CommandError::UnknownEntity)?;

        let referencing: Vec<AssociationId> = model
            .associations
            .iter()
            .filter(|(_, association)| association.legs.iter().any(|leg| leg.entity_id == self.id))
            .map(|(id, _)| id)
            .collect();
        let associations: Vec<(AssociationId, Association)> = referencing
            .into_iter()
            .filter_map(|id| Some((id, model.associations.detach(id)?)))
            .collect();

        let attributes = entity
            .attributes
            .iter()
            .chain(associations.iter().flat_map(|(_, a)| &a.attributes))
            .filter_map(|&id| Some((id, model.attributes.detach(id)?)))
            .collect();

        self.removed = Some(RemovedEntity {
            entity,
            associations,
            attributes,
        });
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        let removed = self.removed.take().expect("the command was applied");
        model.entities.reattach(self.id, removed.entity);
        for (id, association) in removed.associations {
            model.associations.reattach(id, association);
        }
        for (id, attribute) in removed.attributes {
            model.attributes.reattach(id, attribute);
        }
    }
}

/// Remove an attribute and detach it from whatever lists it.
pub struct RemoveAttribute {
    id: AttributeId,
    removed: Option<RemovedAttribute>,
}

struct RemovedAttribute {
    attribute: Attribute,
    /// Where the ID was listed, to restore the order.
    in_entities: Vec<(EntityId, usize)>,
    in_associations: Vec<(AssociationId, usize)>,
}

impl RemoveAttribute {
    pub fn new(id: AttributeId) -> Self {
        Self { id, removed: None }
    }
}

/// Remove `id` from the list and return the positions it had, in order.
fn take_positions(list: &mut Vec<AttributeId>, id: AttributeId) -> Vec<usize> {
    let positions = list
        .iter()
        .enumerate()
        .filter(|(_, listed)| **listed == id)
        .map(|(position, _)| position)
        .collect();
    list.retain(|listed| *listed != id);
    positions
}

impl Command for RemoveAttribute {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let attribute = model
            .attributes
            .detach(self.id)
            .ok_or(CommandError::UnknownAttribute)?;

        let mut in_entities = Vec::new();
        for (owner, entity) in &mut model.entities {
            let positions = take_positions(&mut entity.attributes, self.id);
            in_entities.extend(positions.into_iter().map(|position| (owner, position)));
        }
        let mut in_associations = Vec::new();
        for (owner, association) in &mut model.associations {
            let positions = take_positions(&mut association.attributes, self.id);
            in_associations.extend(positions.into_iter().map(|position| (owner, position)));
        }

        self.removed = Some(RemovedAttribute {
            attribute,
            in_entities,
            in_associations,
        });
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        let removed = self.removed.take().expect("the command was applied");
        model.attributes.reattach(self.id, removed.attribute);
        for (owner, position) in removed.in_entities {
            model.entities[owner].attributes.insert(position, self.id);
        }
        for (owner, position) in removed.in_associations {
            model.associations[owner]
                .attributes
                .insert(position, self.id);
        }
    }
}

/// Replace the properties of an attribute: name, type and options.
pub struct UpdateAttribute {
    id: AttributeId,
    /// The value to set: the new one before `apply`, the old one after.
    attribute: Attribute,
}

impl UpdateAttribute {
    pub fn new(id: AttributeId, attribute: Attribute) -> Self {
        Self { id, attribute }
    }
}

impl Command for UpdateAttribute {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        if !model.attributes.contains_key(self.id) {
            return Err(CommandError::UnknownAttribute);
        }
        let in_association = model
            .associations
            .values()
            .any(|a| a.attributes.contains(&self.id));
        if in_association && self.attribute.is_identifier {
            return Err(CommandError::AssociationIdentifier);
        }
        check_attribute(model, &self.attribute, Some(self.id))?;
        std::mem::swap(&mut model.attributes[self.id], &mut self.attribute);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        std::mem::swap(&mut model.attributes[self.id], &mut self.attribute);
    }
}

/// Move an attribute to another rank among those of its entity or association.
pub struct MoveAttribute {
    id: AttributeId,
    /// The rank to set: the new one before `apply`, the old one after.
    rank: usize,
}

impl MoveAttribute {
    pub fn new(id: AttributeId, rank: usize) -> Self {
        Self { id, rank }
    }
}

/// The list of the entity or association that owns the attribute.
fn owning_list(model: &mut Model, id: AttributeId) -> Option<&mut Vec<AttributeId>> {
    let entities = model.entities.values_mut().map(|e| &mut e.attributes);
    let associations = model.associations.values_mut().map(|a| &mut a.attributes);
    entities.chain(associations).find(|list| list.contains(&id))
}

/// Move `id` to `rank` and return the rank it had.
fn move_in(list: &mut Vec<AttributeId>, id: AttributeId, rank: usize) -> Option<usize> {
    let old = list.iter().position(|&listed| listed == id)?;
    if rank >= list.len() {
        return None;
    }
    list.remove(old);
    list.insert(rank, id);
    Some(old)
}

impl Command for MoveAttribute {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let list = owning_list(model, self.id).ok_or(CommandError::UnknownAttribute)?;
        self.rank = move_in(list, self.id, self.rank).ok_or(CommandError::InvalidPosition)?;
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        let list = owning_list(model, self.id).expect("the attribute is listed");
        self.rank = move_in(list, self.id, self.rank).expect("the rank existed");
    }
}

/// Add an association between existing entities. It must not list attributes
/// yet: they are added with [`AddAssociationAttribute`].
pub struct AddAssociation(Creation<AssociationId, Association>);

impl AddAssociation {
    pub fn new(association: Association) -> Self {
        Self(Creation::Pending(association))
    }
}

impl Command for AddAssociation {
    type Output = AssociationId;

    fn apply(&mut self, model: &mut Model) -> Result<AssociationId, CommandError> {
        if let Creation::Pending(association) = &self.0 {
            let legs = &association.legs;
            if !legs
                .iter()
                .all(|l| model.entities.contains_key(l.entity_id))
            {
                return Err(CommandError::UnknownEntity);
            }
            if let Some(identification) = &association.identification
                && !legs
                    .iter()
                    .any(|l| l.entity_id == identification.weak_entity)
            {
                return Err(CommandError::UnlinkedWeakEntity);
            }
            if !association.attributes.is_empty() {
                return Err(CommandError::AttributesOnNewAssociation);
            }
            if legs.len() < 2 {
                return Err(CommandError::TooFewLegs);
            }
            check_association_name(model, &association.name, None)?;
            if let Some(identification) = &association.identification {
                check_identification(model, association, identification.weak_entity, None)?;
            }
        }
        Ok(self.0.apply(&mut model.associations))
    }

    fn revert(&mut self, model: &mut Model) {
        self.0.revert(&mut model.associations);
    }
}

pub struct AddAssociationAttribute {
    association: AssociationId,
    attribute: Creation<AttributeId, Attribute>,
}

impl AddAssociationAttribute {
    pub fn new(association: AssociationId, attribute: Attribute) -> Self {
        Self {
            association,
            attribute: Creation::Pending(attribute),
        }
    }
}

impl Command for AddAssociationAttribute {
    type Output = AttributeId;

    fn apply(&mut self, model: &mut Model) -> Result<AttributeId, CommandError> {
        if !model.associations.contains_key(self.association) {
            return Err(CommandError::UnknownAssociation);
        }
        if let Creation::Pending(attribute) = &self.attribute {
            if attribute.is_identifier {
                return Err(CommandError::AssociationIdentifier);
            }
            check_attribute(model, attribute, None)?;
        }
        let id = self.attribute.apply(&mut model.attributes);
        model.associations[self.association].attributes.push(id);
        Ok(id)
    }

    fn revert(&mut self, model: &mut Model) {
        let id = self.attribute.revert(&mut model.attributes);
        model.associations[self.association]
            .attributes
            .retain(|attribute| *attribute != id);
    }
}

/// Remove an association and its attributes.
pub struct RemoveAssociation {
    id: AssociationId,
    removed: Option<(Association, Vec<(AttributeId, Attribute)>)>,
}

impl RemoveAssociation {
    pub fn new(id: AssociationId) -> Self {
        Self { id, removed: None }
    }
}

impl Command for RemoveAssociation {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let association = model
            .associations
            .detach(self.id)
            .ok_or(CommandError::UnknownAssociation)?;
        let attributes = association
            .attributes
            .iter()
            .filter_map(|&id| Some((id, model.attributes.detach(id)?)))
            .collect();
        self.removed = Some((association, attributes));
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        let (association, attributes) = self.removed.take().expect("the command was applied");
        model.associations.reattach(self.id, association);
        for (id, attribute) in attributes {
            model.attributes.reattach(id, attribute);
        }
    }
}

pub struct MoveEntity {
    id: EntityId,
    /// The position to set: the new one before `apply`, the old one after.
    position: Position,
}

impl MoveEntity {
    pub fn new(id: EntityId, position: Position) -> Self {
        Self { id, position }
    }
}

impl Command for MoveEntity {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let object = model
            .entities
            .get_mut(self.id)
            .ok_or(CommandError::UnknownEntity)?;
        std::mem::swap(&mut object.position, &mut self.position);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        std::mem::swap(&mut model.entities[self.id].position, &mut self.position);
    }
}

pub struct MoveAssociation {
    id: AssociationId,
    /// The position to set: the new one before `apply`, the old one after.
    position: Position,
}

impl MoveAssociation {
    pub fn new(id: AssociationId, position: Position) -> Self {
        Self { id, position }
    }
}

impl Command for MoveAssociation {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let object = model
            .associations
            .get_mut(self.id)
            .ok_or(CommandError::UnknownAssociation)?;
        std::mem::swap(&mut object.position, &mut self.position);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        std::mem::swap(
            &mut model.associations[self.id].position,
            &mut self.position,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cardinality, Leg, TextProperties};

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
    fn a_revision_comes_back_with_undo_and_is_never_reused() {
        let mut editor = Editor::default();
        assert_eq!(editor.revision(), 0);
        editor
            .execute(AddEntity::at("A", Position::default()))
            .expect("added");
        let first = editor.revision();
        editor.undo();
        assert_eq!(editor.revision(), 0);
        editor.redo();
        assert_eq!(editor.revision(), first);
        editor.undo();
        editor
            .execute(AddEntity::at("B", Position::default()))
            .expect("added");
        assert_ne!(editor.revision(), first);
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

    /// Two entities linked by an association that carries an attribute.
    fn linked_model() -> (Model, EntityId, AssociationId) {
        let mut model = Model::new();
        let order = model.add_entity("Order");
        let product = model.add_entity("Product");
        for name in ["first", "second", "third"] {
            model.add_attribute(order, attribute(name));
        }
        let quantity = model.attributes.insert(attribute("quantity"));
        let leg = |entity_id| Leg {
            entity_id,
            cardinality: Cardinality::ZeroMany,
            role: None,
            forced_pk_side: None,
            cif_target: false,
        };
        let association = model.add_association(Association {
            name: "Contains".into(),
            logic_name: "contains".into(),
            attributes: vec![quantity],
            legs: vec![leg(order), leg(product)],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        });
        (model, order, association)
    }

    /// Run a command on a fresh copy of `linked_model`, then check that undo
    /// restores it and that redo gives the same result again.
    fn assert_reversible<C: Command<Output = ()> + 'static>(command: C) -> Editor {
        let mut editor = Editor::new(linked_model().0);
        editor.execute(command).unwrap();
        let after = editor.model().to_json().expect("no dangling reference");

        assert!(editor.undo());
        assert_eq!(editor.model(), &linked_model().0);
        assert!(editor.redo());
        assert_eq!(editor.model().to_json().expect("valid model"), after);
        editor
    }

    #[test]
    fn removing_an_entity_cascades_and_is_reversible() {
        let (_, order, _) = linked_model();

        let editor = assert_reversible(RemoveEntity::new(order));

        assert_eq!(editor.model().entities.len(), 1);
        assert!(editor.model().associations.is_empty());
        assert!(editor.model().attributes.is_empty());
    }

    #[test]
    fn removing_an_attribute_is_reversible_and_keeps_the_order() {
        let (model, order, association) = linked_model();
        let middle = model.entities[order].attributes[1];
        let quantity = model.associations[association].attributes[0];

        let editor = assert_reversible(RemoveAttribute::new(middle));
        assert_eq!(editor.model().entities[order].attributes.len(), 2);

        let editor = assert_reversible(RemoveAttribute::new(quantity));
        assert!(
            editor.model().associations[association]
                .attributes
                .is_empty()
        );
    }

    #[test]
    fn removals_of_missing_objects_fail() {
        let (model, order, association) = linked_model();
        let quantity = model.associations[association].attributes[0];
        let mut editor = Editor::new(model);
        editor.execute(RemoveEntity::new(order)).unwrap();

        assert_eq!(
            editor.execute(RemoveEntity::new(order)),
            Err(CommandError::UnknownEntity)
        );
        assert_eq!(
            editor.execute(RemoveAttribute::new(quantity)),
            Err(CommandError::UnknownAttribute)
        );
    }

    fn association(entities: &[EntityId]) -> Association {
        Association {
            name: "Link".into(),
            logic_name: "link".into(),
            attributes: vec![],
            legs: entities
                .iter()
                .map(|&entity_id| Leg {
                    entity_id,
                    cardinality: Cardinality::OneOne,
                    role: None,
                    forced_pk_side: None,
                    cif_target: false,
                })
                .collect(),
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        }
    }

    #[test]
    fn adding_an_association_and_its_attribute_is_reversible() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Node")).unwrap();
        let link = editor
            .execute(AddAssociation::new(association(&[entity, entity])))
            .unwrap();
        let weight = editor
            .execute(AddAssociationAttribute::new(link, attribute("weight")))
            .unwrap();
        editor
            .execute(UpdateAttribute::new(weight, attribute("cost")))
            .unwrap();

        while editor.undo() {}
        assert_eq!(editor.model(), &Model::new());
        while editor.redo() {}

        let model = editor.model();
        assert_eq!(model.associations[link].attributes, vec![weight]);
        assert_eq!(model.attributes[weight].conceptual_name, "cost");
    }

    #[test]
    fn removing_an_association_removes_its_attributes_and_is_reversible() {
        let (_, _, id) = linked_model();

        let editor = assert_reversible(RemoveAssociation::new(id));

        assert!(editor.model().associations.is_empty());
        assert_eq!(editor.model().attributes.len(), 3);
    }

    #[test]
    fn commands_cannot_create_dangling_references() {
        let (model, order, existing) = linked_model();
        let quantity = model.associations[existing].attributes[0];
        let mut editor = Editor::new(model);
        let gone = editor.execute(AddEntity::new("Gone")).unwrap();
        editor.undo();

        assert_eq!(
            editor.execute(AddAssociation::new(association(&[order, gone]))),
            Err(CommandError::UnknownEntity)
        );
        let mut weak = association(&[order]);
        weak.identification = Some(crate::Identification { weak_entity: gone });
        assert_eq!(
            editor.execute(AddAssociation::new(weak)),
            Err(CommandError::UnlinkedWeakEntity)
        );
        let mut shared = association(&[order]);
        shared.attributes.push(quantity);
        assert_eq!(
            editor.execute(AddAssociation::new(shared)),
            Err(CommandError::AttributesOnNewAssociation)
        );
        assert_eq!(editor.model(), &linked_model().0);
    }

    #[test]
    fn moving_objects_is_reversible() {
        let (model, order, association) = linked_model();
        let target = Position { x: 120, y: -40 };
        let mut editor = Editor::new(model);

        editor.execute(MoveEntity::new(order, target)).unwrap();
        editor
            .execute(MoveAssociation::new(association, target))
            .unwrap();
        assert_eq!(editor.model().entities[order].position, target);

        while editor.undo() {}
        assert_eq!(editor.model(), &linked_model().0);
        while editor.redo() {}
        assert_eq!(editor.model().associations[association].position, target);
    }

    #[test]
    fn a_new_entity_can_be_placed() {
        let mut editor = Editor::default();
        let position = Position { x: 8, y: 16 };

        let id = editor.execute(AddEntity::at("Client", position)).unwrap();

        assert_eq!(editor.model().entities[id].position, position);
    }

    #[test]
    fn names_are_unique_as_in_a_data_dictionary() {
        let mut editor = Editor::default();
        let client = editor.execute(AddEntity::new("Client")).unwrap();
        let product = editor.execute(AddEntity::new("Product")).unwrap();
        editor
            .execute(AddAttribute::new(client, attribute("nom")))
            .unwrap();

        assert_eq!(
            editor.execute(AddAttribute::new(product, attribute(" NOM "))),
            Err(CommandError::DuplicateName)
        );
        assert_eq!(
            editor.execute(AddAttribute::new(product, attribute("  "))),
            Err(CommandError::EmptyName)
        );
        assert_eq!(
            editor.execute(AddEntity::new("client")),
            Err(CommandError::DuplicateName)
        );
        assert_eq!(
            editor.execute(RenameEntity::new(product, "CLIENT")),
            Err(CommandError::DuplicateName)
        );
        // Changing only the case of a name is allowed.
        editor.execute(RenameEntity::new(client, "CLIENT")).unwrap();
    }

    #[test]
    fn an_identifier_cannot_be_nullable() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Client")).unwrap();
        let mut id = attribute("id");
        id.is_identifier = true;
        id.is_nullable = true;

        assert_eq!(
            editor.execute(AddAttribute::new(entity, id)),
            Err(CommandError::NullableIdentifier)
        );
        assert!(editor.model().attributes.is_empty());
    }

    #[test]
    fn type_parameters_must_be_in_range() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Client")).unwrap();
        let id = editor
            .execute(AddAttribute::new(entity, attribute("x")))
            .unwrap();
        let typed = |data_type| Attribute {
            data_type,
            ..attribute("x")
        };
        let text = |length| {
            DataType::Variable(TextProperties {
                length,
                collation: None,
            })
        };
        let decimal = |precision, scale| DataType::Decimal { precision, scale };

        for valid in [
            text(None),
            text(Some(1)),
            text(Some(65535)),
            decimal(2, 2),
            decimal(65, 14),
        ] {
            editor
                .execute(UpdateAttribute::new(id, typed(valid)))
                .unwrap();
        }
        for (invalid, error) in [
            (text(Some(0)), CommandError::InvalidLength),
            (text(Some(65536)), CommandError::InvalidLength),
            (decimal(0, 2), CommandError::InvalidDecimal),
            (decimal(66, 2), CommandError::InvalidDecimal),
            (decimal(15, 1), CommandError::InvalidDecimal),
            (decimal(20, 15), CommandError::InvalidDecimal),
            (decimal(3, 4), CommandError::InvalidDecimal),
        ] {
            assert_eq!(
                editor.execute(UpdateAttribute::new(id, typed(invalid))),
                Err(error)
            );
        }
        assert_eq!(editor.model().attributes[id].data_type, decimal(65, 14));
        let mut other = typed(text(Some(0)));
        other.conceptual_name = "y".into();
        assert_eq!(
            editor.execute(AddAttribute::new(entity, other)),
            Err(CommandError::InvalidLength)
        );
    }

    #[test]
    fn an_out_of_range_type_from_a_file_survives_other_changes() {
        let mut model = Model::new();
        let entity = model.add_entity("Client");
        let mut loaded = attribute("x");
        loaded.data_type = DataType::Decimal {
            precision: 10,
            scale: 0,
        };
        let id = model.add_attribute(entity, loaded.clone()).unwrap();
        let mut editor = Editor::new(model);
        loaded.conceptual_name = "y".into();

        editor.execute(UpdateAttribute::new(id, loaded)).unwrap();
    }

    #[test]
    fn moving_an_attribute_is_reversible_and_stays_in_its_list() {
        let (model, order, association) = linked_model();
        let [first, second, third] = model.entities[order].attributes[..] else {
            panic!("three attributes");
        };
        let quantity = model.associations[association].attributes[0];

        let editor = assert_reversible(MoveAttribute::new(third, 0));
        assert_eq!(
            editor.model().entities[order].attributes,
            [third, first, second]
        );

        let mut editor = Editor::new(model);
        assert_eq!(
            editor.execute(MoveAttribute::new(third, 3)),
            Err(CommandError::InvalidPosition)
        );
        assert_eq!(
            editor.execute(MoveAttribute::new(quantity, 1)),
            Err(CommandError::InvalidPosition)
        );
        assert_eq!(editor.model(), &linked_model().0);
        assert!(!editor.can_undo());
    }
}
