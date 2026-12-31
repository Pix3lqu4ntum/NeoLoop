//! Commands editing an existing association, and the Merise rules they refuse
//! to break.

use std::collections::HashSet;

use crate::{
    Association, AssociationId, Cardinality, Command, CommandError, EntityId, Identification, Leg,
    Model, Position, command::same_name,
};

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

/// Relative identification applies to a `1,1` leg only, and the entities it
/// identifies through each other never form a cycle. `except` is the
/// association being changed.
pub(crate) fn check_identification(
    model: &Model,
    association: &Association,
    weak: EntityId,
    except: Option<AssociationId>,
) -> Result<(), CommandError> {
    let mut weak_legs = association.legs.iter().filter(|l| l.entity_id == weak);
    if weak_legs.clone().next().is_none() {
        return Err(CommandError::UnlinkedWeakEntity);
    }
    if !weak_legs.any(|leg| leg.cardinality == Cardinality::OneOne) {
        return Err(CommandError::IdentificationNotOneOne);
    }
    if association.legs.len() != 2 {
        return Err(CommandError::IdentificationNotBinary);
    }

    // Walk up the owners, looking for the weak entity again.
    let owners = |a: &Association, weak: EntityId| -> Vec<EntityId> {
        let ids = a.legs.iter().map(|l| l.entity_id);
        ids.filter(|&id| id != weak).collect()
    };
    let mut pending = owners(association, weak);
    // Without another entity, it would identify itself.
    if pending.is_empty() {
        return Err(CommandError::IdentificationCycle);
    }
    let mut seen = HashSet::new();
    while let Some(entity) = pending.pop() {
        if entity == weak {
            return Err(CommandError::IdentificationCycle);
        }
        if !seen.insert(entity) {
            continue;
        }
        for (id, other) in &model.associations {
            let identifies = other.identification.as_ref();
            if Some(id) != except && identifies.is_some_and(|i| i.weak_entity == entity) {
                pending.extend(owners(other, entity));
            }
        }
    }
    Ok(())
}

fn existing(model: &Model, id: AssociationId) -> Result<&Association, CommandError> {
    model
        .associations
        .get(id)
        .ok_or(CommandError::UnknownAssociation)
}

fn existing_leg(model: &Model, id: AssociationId, rank: usize) -> Result<&Leg, CommandError> {
    let legs = &existing(model, id)?.legs;
    legs.get(rank).ok_or(CommandError::UnknownLeg)
}

pub struct SetCardinality {
    id: AssociationId,
    leg: usize,
    /// The value to set: the new one before `apply`, the old one after.
    cardinality: Cardinality,
}

impl SetCardinality {
    pub fn new(id: AssociationId, leg: usize, cardinality: Cardinality) -> Self {
        Self {
            id,
            leg,
            cardinality,
        }
    }

    fn swap(&mut self, model: &mut Model) {
        let leg = &mut model.associations[self.id].legs[self.leg];
        std::mem::swap(&mut leg.cardinality, &mut self.cardinality);
    }
}

impl Command for SetCardinality {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let entity = existing_leg(model, self.id, self.leg)?.entity_id;
        let identification = &model.associations[self.id].identification;
        if self.cardinality != Cardinality::OneOne
            && identification
                .as_ref()
                .is_some_and(|i| i.weak_entity == entity)
        {
            return Err(CommandError::IdentificationNotOneOne);
        }
        self.swap(model);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        self.swap(model);
    }
}

/// The CIF of an association whose legs change: their sources are no longer
/// what was stated, so they are all removed.
struct Cifs {
    targets: Vec<usize>,
    positions: Vec<Option<Position>>,
}

impl Cifs {
    fn take(association: &mut Association) -> Self {
        let targets: Vec<_> = association.cif_targets().collect();
        for &rank in &targets {
            association.legs[rank].cif_target = false;
        }
        Self {
            targets,
            positions: std::mem::take(&mut association.cif_positions),
        }
    }

    fn restore(&mut self, association: &mut Association) {
        for &rank in &self.targets {
            association.legs[rank].cif_target = true;
        }
        association.cif_positions = std::mem::take(&mut self.positions);
    }
}

/// Link one more entity to an association, with a `0,n` leg. Returns `true` if
/// CIF were removed with it.
pub struct AddLeg {
    id: AssociationId,
    entity: EntityId,
    cifs: Option<Cifs>,
}

impl AddLeg {
    pub fn new(id: AssociationId, entity: EntityId) -> Self {
        Self {
            id,
            entity,
            cifs: None,
        }
    }
}

impl Command for AddLeg {
    type Output = bool;

    fn apply(&mut self, model: &mut Model) -> Result<bool, CommandError> {
        if existing(model, self.id)?.identification.is_some() {
            return Err(CommandError::IdentifyingAssociation);
        }
        if !model.entities.contains_key(self.entity) {
            return Err(CommandError::UnknownEntity);
        }
        let association = &mut model.associations[self.id];
        let cifs = Cifs::take(association);
        let removed = !cifs.targets.is_empty();
        self.cifs = Some(cifs);
        association.legs.push(Leg {
            entity_id: self.entity,
            cardinality: Cardinality::ZeroMany,
            role: None,
            forced_pk_side: None,
            cif_target: false,
        });
        Ok(removed)
    }

    fn revert(&mut self, model: &mut Model) {
        let association = &mut model.associations[self.id];
        association.legs.pop();
        if let Some(cifs) = &mut self.cifs {
            cifs.restore(association);
        }
    }
}

/// Unlink one leg of an association that keeps at least two. Returns `true` if
/// CIF were removed with it.
pub struct RemoveLeg {
    id: AssociationId,
    rank: usize,
    removed: Option<RemovedLeg>,
}

struct RemovedLeg {
    leg: Leg,
    /// Set if the identification was lost with the leg.
    identification: Option<Identification>,
    cifs: Cifs,
}

impl RemoveLeg {
    pub fn new(id: AssociationId, rank: usize) -> Self {
        Self {
            id,
            rank,
            removed: None,
        }
    }
}

impl Command for RemoveLeg {
    type Output = bool;

    fn apply(&mut self, model: &mut Model) -> Result<bool, CommandError> {
        existing_leg(model, self.id, self.rank)?;
        let association = &mut model.associations[self.id];
        if association.legs.len() <= 2 {
            return Err(CommandError::TooFewLegs);
        }
        // Before the removal, which shifts the ranks.
        let cifs = Cifs::take(association);
        let removed_cifs = !cifs.targets.is_empty();
        let leg = association.legs.remove(self.rank);
        // Only a file written by hand identifies through three legs or more.
        let legs = &association.legs;
        let identification = association.identification.take_if(|identification| {
            !legs.iter().any(|leg| {
                leg.entity_id == identification.weak_entity
                    && leg.cardinality == Cardinality::OneOne
            })
        });
        self.removed = Some(RemovedLeg {
            leg,
            identification,
            cifs,
        });
        Ok(removed_cifs)
    }

    fn revert(&mut self, model: &mut Model) {
        let Some(mut removed) = self.removed.take() else {
            return;
        };
        let association = &mut model.associations[self.id];
        association.legs.insert(self.rank, removed.leg);
        removed.cifs.restore(association);
        if removed.identification.is_some() {
            association.identification = removed.identification;
        }
    }
}

/// Add or remove the CIF that targets a leg.
pub struct SetCif {
    id: AssociationId,
    leg: usize,
    target: bool,
    /// What it replaced: the flag and the positions of the circles.
    previous: Option<(bool, Vec<Option<Position>>)>,
}

impl SetCif {
    pub fn new(id: AssociationId, leg: usize, target: bool) -> Self {
        Self {
            id,
            leg,
            target,
            previous: None,
        }
    }
}

impl Command for SetCif {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        existing_leg(model, self.id, self.leg)?;
        let association = &mut model.associations[self.id];
        if self.target && association.legs.len() < 3 {
            return Err(CommandError::CifOnBinary);
        }
        let was = association.legs[self.leg].cif_target;
        self.previous = Some((was, association.cif_positions.clone()));
        if was == self.target {
            return Ok(());
        }
        // The positions follow their CIF.
        let rank = association.cif_targets().filter(|&t| t < self.leg).count();
        let positions = &mut association.cif_positions;
        if rank < positions.len() {
            if self.target {
                positions.insert(rank, None);
            } else {
                positions.remove(rank);
            }
        }
        association.legs[self.leg].cif_target = self.target;
        association.trim_cif_positions();
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        let Some((target, positions)) = self.previous.take() else {
            return;
        };
        let association = &mut model.associations[self.id];
        association.legs[self.leg].cif_target = target;
        association.cif_positions = positions;
    }
}

/// Move the circle of the CIF that targets a leg.
pub struct MoveCif {
    id: AssociationId,
    leg: usize,
    position: Position,
    previous: Vec<Option<Position>>,
}

impl MoveCif {
    pub fn new(id: AssociationId, leg: usize, position: Position) -> Self {
        Self {
            id,
            leg,
            position,
            previous: Vec::new(),
        }
    }
}

impl Command for MoveCif {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        if !existing_leg(model, self.id, self.leg)?.cif_target {
            return Err(CommandError::UnknownCif);
        }
        let association = &mut model.associations[self.id];
        self.previous = association.cif_positions.clone();
        let rank = association.cif_targets().filter(|&t| t < self.leg).count();
        let positions = &mut association.cif_positions;
        positions.resize(positions.len().max(rank + 1), None);
        positions[rank] = Some(self.position);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        model.associations[self.id].cif_positions = std::mem::take(&mut self.previous);
    }
}

/// Name the role of a leg. A blank role removes it.
pub struct SetRole {
    id: AssociationId,
    leg: usize,
    role: Option<String>,
}

impl SetRole {
    pub fn new(id: AssociationId, leg: usize, role: &str) -> Self {
        let role = Some(role.trim().to_owned()).filter(|role| !role.is_empty());
        Self { id, leg, role }
    }

    fn swap(&mut self, model: &mut Model) {
        let leg = &mut model.associations[self.id].legs[self.leg];
        std::mem::swap(&mut leg.role, &mut self.role);
    }
}

impl Command for SetRole {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        existing_leg(model, self.id, self.leg)?;
        self.swap(model);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        self.swap(model);
    }
}

/// Make an association identify one of its entities relatively to the other,
/// or none.
pub struct SetIdentification {
    id: AssociationId,
    identification: Option<Identification>,
}

impl SetIdentification {
    pub fn new(id: AssociationId, weak: Option<EntityId>) -> Self {
        Self {
            id,
            identification: weak.map(|weak_entity| Identification { weak_entity }),
        }
    }

    fn swap(&mut self, model: &mut Model) {
        let association = &mut model.associations[self.id];
        std::mem::swap(&mut association.identification, &mut self.identification);
    }
}

impl Command for SetIdentification {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let association = existing(model, self.id)?;
        if let Some(identification) = &self.identification {
            check_identification(
                model,
                association,
                identification.weak_entity,
                Some(self.id),
            )?;
        }
        self.swap(model);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        self.swap(model);
    }
}

/// Choose the leg whose entity holds the foreign key of a one-to-one
/// association, or leave the choice to the transformation.
pub struct SetKeySide {
    id: AssociationId,
    /// The flags to set: the new ones before `apply`, the old ones after.
    flags: Vec<Option<bool>>,
    side: Option<usize>,
}

impl SetKeySide {
    pub fn new(id: AssociationId, side: Option<usize>) -> Self {
        Self {
            id,
            flags: Vec::new(),
            side,
        }
    }

    fn swap(&mut self, model: &mut Model) {
        let legs = &mut model.associations[self.id].legs;
        for (leg, flag) in legs.iter_mut().zip(&mut self.flags) {
            std::mem::swap(&mut leg.forced_pk_side, flag);
        }
    }
}

impl Command for SetKeySide {
    type Output = ();

    fn apply(&mut self, model: &mut Model) -> Result<(), CommandError> {
        let legs = &existing(model, self.id)?.legs;
        let one_to_one = legs.len() == 2
            && legs
                .iter()
                .all(|l| matches!(l.cardinality, Cardinality::ZeroOne | Cardinality::OneOne));
        if !one_to_one {
            return Err(CommandError::NotOneToOne);
        }
        if self.side.is_some_and(|side| side >= legs.len()) {
            return Err(CommandError::UnknownLeg);
        }
        self.flags = (0..legs.len())
            .map(|rank| (self.side == Some(rank)).then_some(true))
            .collect();
        self.swap(model);
        Ok(())
    }

    fn revert(&mut self, model: &mut Model) {
        self.swap(model);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AddAssociation, AddAssociationAttribute, AddEntity, Attribute, DataType, Editor,
        UpdateAttribute,
    };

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
                    cif_target: false,
                })
                .collect(),
            comment: String::new(),
            cif_positions: Vec::new(),
            identification: None,
            position: Default::default(),
        }
    }

    fn attribute(name: &str, is_identifier: bool) -> Attribute {
        Attribute {
            conceptual_name: name.into(),
            logic_name: String::new(),
            data_type: DataType::Counter,
            is_nullable: false,
            is_unique: false,
            is_identifier,
            complement: String::new(),
            comment: String::new(),
        }
    }

    /// Entities, and an association between each consecutive pair.
    fn chain(length: usize) -> (Editor, Vec<EntityId>, Vec<AssociationId>) {
        let mut editor = Editor::default();
        let entities: Vec<_> = (0..length)
            .map(|i| editor.execute(AddEntity::new(format!("E{i}"))).unwrap())
            .collect();
        let links = entities
            .windows(2)
            .enumerate()
            .map(|(i, pair)| {
                let add = AddAssociation::new(association(&format!("A{i}"), pair));
                editor.execute(add).unwrap()
            })
            .collect();
        (editor, entities, links)
    }

    fn one_one(editor: &mut Editor, id: AssociationId, leg: usize) {
        let set = SetCardinality::new(id, leg, Cardinality::OneOne);
        editor.execute(set).unwrap();
    }

    #[test]
    fn only_a_one_one_leg_can_identify() {
        let (mut editor, entities, links) = chain(2);
        let identify = || SetIdentification::new(links[0], Some(entities[0]));

        assert_eq!(
            editor.execute(identify()),
            Err(CommandError::IdentificationNotOneOne)
        );
        one_one(&mut editor, links[0], 0);
        editor.execute(identify()).unwrap();
        // Nor can the leg stop being 1,1 while it identifies.
        assert_eq!(
            editor.execute(SetCardinality::new(links[0], 0, Cardinality::ZeroOne)),
            Err(CommandError::IdentificationNotOneOne)
        );
        editor.undo();
        assert!(
            editor.model().associations[links[0]]
                .identification
                .is_none()
        );

        let mut new = association("B", &entities);
        new.identification = Some(Identification {
            weak_entity: entities[0],
        });
        assert_eq!(
            editor.execute(AddAssociation::new(new)),
            Err(CommandError::IdentificationNotOneOne)
        );
    }

    #[test]
    fn identifications_cannot_form_a_cycle() {
        let (mut editor, entities, links) = chain(3);
        let closing = editor
            .execute(AddAssociation::new(association(
                "C",
                &[entities[2], entities[0]],
            )))
            .unwrap();
        // E0 is identified by E1, E1 by E2, so E2 cannot be by E0.
        for id in [links[0], links[1], closing] {
            one_one(&mut editor, id, 0);
        }
        for i in 0..2 {
            let identify = SetIdentification::new(links[i], Some(entities[i]));
            editor.execute(identify).unwrap();
        }
        assert_eq!(
            editor.execute(SetIdentification::new(closing, Some(entities[2]))),
            Err(CommandError::IdentificationCycle)
        );

        let reflexive = editor
            .execute(AddAssociation::new(association(
                "R",
                &[entities[2], entities[2]],
            )))
            .unwrap();
        one_one(&mut editor, reflexive, 0);
        assert_eq!(
            editor.execute(SetIdentification::new(reflexive, Some(entities[2]))),
            Err(CommandError::IdentificationCycle)
        );
    }

    #[test]
    fn an_association_has_no_identifier() {
        let (mut editor, _, links) = chain(2);
        assert_eq!(
            editor.execute(AddAssociationAttribute::new(
                links[0],
                attribute("id", true)
            )),
            Err(CommandError::AssociationIdentifier)
        );
        let date = editor
            .execute(AddAssociationAttribute::new(
                links[0],
                attribute("date", false),
            ))
            .unwrap();
        assert_eq!(
            editor.execute(UpdateAttribute::new(date, attribute("date", true))),
            Err(CommandError::AssociationIdentifier)
        );
    }

    #[test]
    fn roles_and_the_key_side_are_set_and_undone() {
        let (mut editor, _, links) = chain(2);
        editor
            .execute(SetRole::new(links[0], 1, "  chef "))
            .unwrap();
        let role = |editor: &Editor| editor.model().associations[links[0]].legs[1].role.clone();
        assert_eq!(role(&editor).as_deref(), Some("chef"));
        editor.execute(SetRole::new(links[0], 1, " ")).unwrap();
        assert_eq!(role(&editor), None);

        let choose = || SetKeySide::new(links[0], Some(1));
        assert_eq!(editor.execute(choose()), Err(CommandError::NotOneToOne));
        one_one(&mut editor, links[0], 0);
        one_one(&mut editor, links[0], 1);
        editor.execute(choose()).unwrap();
        let flags = |editor: &Editor| -> Vec<_> {
            let legs = &editor.model().associations[links[0]].legs;
            legs.iter().map(|l| l.forced_pk_side).collect()
        };
        assert_eq!(flags(&editor), [None, Some(true)]);
        editor.undo();
        assert_eq!(flags(&editor), [None, None]);
        assert!(editor.redo());
        assert_eq!(flags(&editor), [None, Some(true)]);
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
    fn legs_are_added_and_removed_and_undone() {
        let (mut editor, entities, links) = chain(3);
        let link = links[0];
        let linked = |editor: &Editor| -> Vec<EntityId> {
            let legs = &editor.model().associations[link].legs;
            legs.iter().map(|l| l.entity_id).collect()
        };
        assert_eq!(
            editor.execute(RemoveLeg::new(link, 0)),
            Err(CommandError::TooFewLegs)
        );

        editor.execute(AddLeg::new(link, entities[2])).unwrap();
        // The same entity may be linked again.
        editor.execute(AddLeg::new(link, entities[0])).unwrap();
        editor.execute(RemoveLeg::new(link, 1)).unwrap();
        assert_eq!(linked(&editor), [entities[0], entities[2], entities[0]]);
        editor.undo();
        assert_eq!(
            linked(&editor),
            [entities[0], entities[1], entities[2], entities[0]]
        );
        editor.undo();
        editor.undo();
        assert_eq!(linked(&editor), [entities[0], entities[1]]);
        assert!(editor.redo());
        assert_eq!(linked(&editor), [entities[0], entities[1], entities[2]]);
    }

    /// An association of three legs between three entities.
    fn ternary() -> (Editor, Vec<EntityId>, AssociationId) {
        let (mut editor, entities, links) = chain(3);
        let add = AddLeg::new(links[0], entities[2]);
        editor.execute(add).unwrap();
        (editor, entities, links[0])
    }

    fn targets(editor: &Editor, id: AssociationId) -> Vec<usize> {
        editor.model().associations[id].cif_targets().collect()
    }

    #[test]
    fn a_cif_needs_three_legs() {
        let (mut editor, _, links) = chain(2);
        assert_eq!(
            editor.execute(SetCif::new(links[0], 0, true)),
            Err(CommandError::CifOnBinary)
        );
        assert_eq!(
            editor.execute(MoveCif::new(links[0], 0, Position::default())),
            Err(CommandError::UnknownCif)
        );
    }

    #[test]
    fn a_cif_circle_keeps_its_position_as_others_come_and_go() {
        let (mut editor, _, id) = ternary();
        let at = |x| Position { x, y: 10 };
        let position = |editor: &Editor, leg| editor.model().associations[id].cif_position(leg);

        editor.execute(SetCif::new(id, 2, true)).unwrap();
        editor.execute(MoveCif::new(id, 2, at(5))).unwrap();
        editor.execute(SetCif::new(id, 0, true)).unwrap();
        assert_eq!(targets(&editor, id), [0, 2]);
        assert_eq!(position(&editor, 0), None);
        assert_eq!(position(&editor, 2), Some(at(5)));

        editor.execute(SetCif::new(id, 0, false)).unwrap();
        assert_eq!(position(&editor, 2), Some(at(5)));
        editor.execute(SetCif::new(id, 2, false)).unwrap();
        assert!(editor.model().associations[id].cif_positions.is_empty());

        editor.undo();
        assert_eq!(position(&editor, 2), Some(at(5)));
        editor.undo();
        editor.undo();
        editor.undo();
        assert!(editor.model().associations[id].cif_positions.is_empty());
        assert_eq!(targets(&editor, id), [2]);
    }

    #[test]
    fn changing_the_legs_removes_every_cif_in_one_command() {
        let (mut editor, entities, id) = ternary();
        editor.execute(SetCif::new(id, 1, true)).unwrap();
        let moved = Position { x: 1, y: 2 };
        editor.execute(MoveCif::new(id, 1, moved)).unwrap();

        assert_eq!(editor.execute(AddLeg::new(id, entities[0])), Ok(true));
        assert!(targets(&editor, id).is_empty());
        editor.undo();
        assert_eq!(targets(&editor, id), [1]);

        assert_eq!(editor.execute(RemoveLeg::new(id, 0)), Ok(true));
        assert!(targets(&editor, id).is_empty());
        editor.undo();
        assert_eq!(targets(&editor, id), [1]);
        assert_eq!(editor.model().associations[id].cif_position(1), Some(moved));
    }

    #[test]
    fn identification_is_limited_to_two_legs() {
        let (mut editor, entities, links) = chain(3);
        one_one(&mut editor, links[0], 0);
        let identify = || SetIdentification::new(links[0], Some(entities[0]));
        editor.execute(identify()).unwrap();
        assert_eq!(
            editor.execute(AddLeg::new(links[0], entities[2])),
            Err(CommandError::IdentifyingAssociation)
        );

        editor
            .execute(SetIdentification::new(links[0], None))
            .unwrap();
        editor.execute(AddLeg::new(links[0], entities[2])).unwrap();
        assert_eq!(
            editor.execute(identify()),
            Err(CommandError::IdentificationNotBinary)
        );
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
