//! What the window does with associations.

use neoloop_core::{
    AddAssociation, AddLeg, Association, AssociationId, Cardinality, CommandError, EntityId, Leg,
    Model, MoveAssociation, MoveCif, Position, RemoveLeg, SetCardinality, SetCif,
    SetIdentification, SetKeySide,
};

use super::{AttributeData, Controller, Linking, Target, attribute_data, position, warning};
use crate::geometry::{self, CARD_HEIGHT, CIF_SIZE, Card, GRID};

const CIF_REMOVED: &str = "CIF supprimée : les pattes ont changé.";

/// In the order the panel lists them.
const CARDINALITIES: [Cardinality; 4] = [
    Cardinality::ZeroOne,
    Cardinality::OneOne,
    Cardinality::ZeroMany,
    Cardinality::OneMany,
];

#[derive(PartialEq)]
pub struct LegData {
    /// Rank of the entity.
    pub entity: usize,
    pub entity_name: String,
    /// Written next to the entity: the cardinality, `(R)` and the role.
    pub label: String,
    /// Rank in [`CARDINALITIES`].
    pub cardinality: usize,
    pub role: String,
    pub identifying: bool,
    pub bend: f32,
    /// A CIF targets this leg.
    pub cif: bool,
}

/// The circle of a CIF and what it links.
#[derive(PartialEq)]
pub struct CifData {
    /// Rank of the association.
    pub association: usize,
    /// Rank of the targeted leg.
    pub leg: usize,
    /// Top left corner of the circle.
    pub position: Position,
    /// Placed by the user, so it does not follow the association.
    pub moved: bool,
    /// Rank of the targeted entity.
    pub target: usize,
    /// Ranks of the entities that determine it, once each.
    pub sources: Vec<usize>,
}

#[derive(PartialEq)]
pub struct AssociationData {
    pub name: String,
    pub position: Position,
    pub width: f32,
    pub attributes: Vec<AttributeData>,
    pub legs: Vec<LegData>,
    /// Who may hold the key of a one-to-one association, "automatic" first.
    /// Empty when there is no choice.
    pub key_sides: Vec<String>,
    pub key_side: usize,
    pub warnings: Vec<&'static str>,
}

pub fn cardinality_name(cardinality: &Cardinality) -> &'static str {
    match cardinality {
        Cardinality::ZeroOne => "0,1",
        Cardinality::OneOne => "1,1",
        Cardinality::ZeroMany => "0,n",
        Cardinality::OneMany => "1,n",
    }
}

impl Controller {
    /// Like entities, the window refers to associations by their rank.
    fn association_ids(&self) -> Vec<AssociationId> {
        self.editor.model().associations.keys().collect()
    }

    fn association_at(&self, index: i32) -> Option<AssociationId> {
        let index = usize::try_from(index).ok()?;
        self.association_ids().get(index).copied()
    }

    pub(super) fn association_width(&self, association: &Association) -> f32 {
        let model = self.editor.model();
        let attributes = association
            .attributes
            .iter()
            .filter_map(|&id| model.attributes.get(id))
            .map(|a| a.conceptual_name.as_str());
        geometry::association_width(self.measure(), &association.name, attributes)
    }

    pub fn associations(&self) -> Vec<AssociationData> {
        let model = self.editor.model();
        let entities = self.ids();
        model
            .associations
            .iter()
            .map(|(id, association)| {
                let (key_sides, key_side) = key_sides(model, association);
                AssociationData {
                    key_sides,
                    key_side,
                    warnings: model.association_warnings(id).iter().map(warning).collect(),
                    name: association.name.clone(),
                    position: association.position,
                    width: self.association_width(association),
                    attributes: association
                        .attributes
                        .iter()
                        .filter_map(|&id| Some((id, model.attributes.get(id)?)))
                        .map(|(id, attribute)| AttributeData {
                            fresh: self.added == Some(id),
                            ..attribute_data(attribute)
                        })
                        .collect(),
                    legs: association
                        .legs
                        .iter()
                        .enumerate()
                        .filter_map(|(rank, leg)| {
                            let identifying =
                                association.identification.as_ref().is_some_and(|i| {
                                    i.weak_entity == leg.entity_id
                                        && leg.cardinality == Cardinality::OneOne
                                });
                            let role = leg.role.clone().unwrap_or_default();
                            let marker = if identifying { "(R)" } else { "" };
                            let label =
                                format!("{}{marker} {role}", cardinality_name(&leg.cardinality));
                            Some(LegData {
                                entity: entities.iter().position(|&id| id == leg.entity_id)?,
                                entity_name: model.entities[leg.entity_id].name.clone(),
                                label: label.trim_end().to_owned(),
                                cardinality: CARDINALITIES
                                    .iter()
                                    .position(|&c| c == leg.cardinality)
                                    .expect("every cardinality is listed"),
                                role,
                                identifying,
                                bend: bend(&association.legs, rank),
                                cif: leg.cif_target,
                            })
                        })
                        .collect(),
                }
            })
            .collect()
    }

    pub fn cifs(&self) -> Vec<CifData> {
        let model = self.editor.model();
        let entities = self.ids();
        let rank = |id| entities.iter().position(|&other| other == id);
        let mut cifs = Vec::new();
        for (index, (_, association)) in model.associations.iter().enumerate() {
            let card = Card {
                x: association.position.x as f32,
                y: association.position.y as f32,
                width: self.association_width(association),
                height: CARD_HEIGHT + 24.0 * association.attributes.len() as f32,
            };
            // The legs, then the circles placed so far.
            let mut taken: Vec<_> = association
                .legs
                .iter()
                .map(|leg| self.entity_center(leg.entity_id))
                .collect();
            for leg in association.cif_targets() {
                let moved = association.cif_position(leg);
                let place = moved.unwrap_or_else(|| {
                    let (x, y) = geometry::cif_place(card, &taken);
                    position(x, y)
                });
                taken.push((
                    place.x as f32 + CIF_SIZE / 2.0,
                    place.y as f32 + CIF_SIZE / 2.0,
                ));
                let mut sources = Vec::new();
                for (other, source) in association.legs.iter().enumerate() {
                    if let Some(source) = rank(source.entity_id)
                        && other != leg
                        && !sources.contains(&source)
                    {
                        sources.push(source);
                    }
                }
                let Some(target) = rank(association.legs[leg].entity_id) else {
                    continue;
                };
                cifs.push(CifData {
                    association: index,
                    leg,
                    position: place,
                    moved: moved.is_some(),
                    target,
                    sources,
                });
            }
        }
        cifs
    }

    /// Rank of the selected circle in [`Controller::cifs`]. Its association is
    /// selected too, so that the panel shows the legs.
    pub fn selected_cif(&self) -> Option<usize> {
        let selected = (self.selected_association()?, self.selected_cif?);
        let cifs = self.cifs();
        cifs.iter()
            .position(|cif| (cif.association, cif.leg) == selected)
    }

    pub fn select_cif(&mut self, index: i32) {
        let cifs = self.cifs();
        let found = usize::try_from(index).ok().and_then(|i| cifs.get(i));
        if let Some(cif) = found {
            self.select_association(cif.association as i32);
            self.selected_cif = Some(cif.leg);
        }
    }

    pub fn move_cif(&mut self, index: i32, x: f32, y: f32) {
        self.commit_draft();
        let cifs = self.cifs();
        let found = usize::try_from(index).ok().and_then(|i| cifs.get(i));
        let Some(cif) = found else { return };
        let target = position(x, y);
        if let Some(id) = self.association_at(cif.association as i32)
            && cif.position != target
        {
            self.execute(MoveCif::new(id, cif.leg, target));
        }
    }

    /// The check box of a leg of the selected association.
    pub fn set_cif(&mut self, leg: i32, target: bool) {
        self.commit_draft();
        self.selected_cif = None;
        if let Some((id, rank, current)) = self.selected_leg(leg)
            && current.cif_target != target
        {
            self.execute(SetCif::new(id, rank, target));
        }
    }

    /// Rank of the association that waits for the target of a CIF.
    pub fn adding_cif(&self) -> Option<usize> {
        match self.linking {
            Some(Linking::Cif(adding)) => {
                self.association_ids().iter().position(|&id| id == adding)
            }
            _ => None,
        }
    }

    /// Click an association with the CIF tool.
    pub fn start_cif(&mut self, index: i32) {
        self.select_association(index);
        self.linking = None;
        let Some(id) = self.selected_association else {
            return;
        };
        if self.editor.model().associations[id].legs.len() < 3 {
            self.message = Some(super::explain(&CommandError::CifOnBinary));
        } else {
            self.message = None;
            self.linking = Some(Linking::Cif(id));
        }
    }

    /// Click an entity with the CIF tool. Returns `true` once the CIF is there
    /// or the panel has to designate the leg, so that the tool is left.
    pub fn pick_cif(&mut self, index: i32) -> bool {
        self.commit_draft();
        let (Some(Linking::Cif(id)), Some(entity)) = (self.linking, self.id_at(index)) else {
            return false;
        };
        let Some(association) = self.editor.model().associations.get(id) else {
            return false;
        };
        let legs: Vec<_> = (0..association.legs.len())
            .filter(|&rank| association.legs[rank].entity_id == entity)
            .collect();
        match legs[..] {
            [] => {
                self.message = Some("Cette entité n'est pas liée à l'association.");
                return false;
            }
            [rank] => {
                if !association.legs[rank].cif_target {
                    self.execute(SetCif::new(id, rank, true));
                }
            }
            _ => {
                self.message = Some(
                    "Cette entité a plusieurs pattes : cochez « Cible d'une CIF » sur la bonne.",
                );
            }
        }
        self.linking = None;
        true
    }

    pub fn selected_association(&self) -> Option<usize> {
        let selected = self.selected_association?;
        self.association_ids().iter().position(|&id| id == selected)
    }

    pub fn select_association(&mut self, index: i32) {
        self.commit_draft();
        self.added = None;
        self.cancel_adding_leg();
        self.selected = None;
        self.selected_cif = None;
        self.selected_association = self.association_at(index);
        self.stamp += 1;
    }

    /// Rank of the first entity clicked with the association tool.
    pub fn linking(&self) -> Option<usize> {
        match self.linking {
            Some(Linking::From(first)) => self.ids().iter().position(|&id| id == first),
            _ => None,
        }
    }

    /// Rank of the association that waits for the entity of a new leg.
    pub fn adding_leg(&self) -> Option<usize> {
        match self.linking {
            Some(Linking::Leg(adding)) => {
                self.association_ids().iter().position(|&id| id == adding)
            }
            _ => None,
        }
    }

    /// Ask for the entity of a new leg.
    pub fn add_leg(&mut self, index: i32) {
        self.select_association(index);
        self.linking = None;
        let Some(id) = self.selected_association else {
            return;
        };
        if self.editor.model().associations[id]
            .identification
            .is_some()
        {
            self.message = Some(super::explain(&CommandError::IdentifyingAssociation));
        } else {
            self.message = None;
            self.linking = Some(Linking::Leg(id));
        }
    }

    pub fn remove_leg(&mut self, leg: i32) {
        self.commit_draft();
        self.linking = None;
        self.selected_cif = None;
        if let Some((id, rank, _)) = self.selected_leg(leg) {
            if self.execute(RemoveLeg::new(id, rank)) == Some(true) {
                self.message = Some(CIF_REMOVED);
            }
            // The rows below now show other legs.
            self.stamp += 1;
        }
    }

    /// Click an entity with the association tool, or for a new leg. Returns
    /// `true` once something is linked.
    pub fn pick(&mut self, index: i32, snap: bool) -> bool {
        self.commit_draft();
        let Some(entity) = self.id_at(index) else {
            return false;
        };
        match self.linking.take() {
            Some(Linking::Leg(id)) if self.editor.model().associations.contains_key(id) => {
                if self.execute(AddLeg::new(id, entity)) == Some(true) {
                    self.message = Some(CIF_REMOVED);
                }
                self.stamp += 1;
                true
            }
            Some(Linking::From(first)) if self.editor.model().entities.contains_key(first) => {
                self.create_association(first, entity, snap);
                true
            }
            _ => {
                self.linking = Some(Linking::From(entity));
                false
            }
        }
    }

    pub fn cancel_linking(&mut self) {
        self.linking = None;
    }

    /// Selecting something else gives up the new leg. The first entity of a new
    /// association stays: the tool only leaves it on `Esc` or another tool.
    pub(super) fn cancel_adding_leg(&mut self) {
        if matches!(self.linking, Some(Linking::Leg(_) | Linking::Cif(_))) {
            self.linking = None;
        }
    }

    fn create_association(&mut self, first: EntityId, second: EntityId, snap: bool) {
        let model = self.editor.model();
        let (number, name) = (self.last_association_number + 1..)
            .map(|number| (number, format!("Association {number}")))
            .find(|(_, name)| {
                let mut all = model.associations.values();
                all.all(|a| a.name.to_lowercase() != name.to_lowercase())
            })
            .expect("there are more numbers than associations");
        self.last_association_number = number;
        let leg = |entity_id| Leg {
            entity_id,
            cardinality: Cardinality::ZeroMany,
            role: None,
            forced_pk_side: None,
            cif_target: false,
        };
        let mut association = Association {
            name,
            logic_name: String::new(),
            attributes: Vec::new(),
            legs: vec![leg(first), leg(second)],
            comment: String::new(),
            cif_positions: Vec::new(),
            identification: None,
            position: Position::default(),
        };
        association.position = self.free_place(&association, first, second, snap);
        self.added = None;
        self.selected = None;
        self.selected_association = self.execute(AddAssociation::new(association));
        self.stamp += 1;
    }

    /// Halfway between the two entities, or beside the entity of a reflexive
    /// association, and lower while it would cover another association.
    fn entity_center(&self, id: EntityId) -> (f32, f32) {
        let entity = &self.editor.model().entities[id];
        let height = CARD_HEIGHT + 24.0 * entity.attributes.len() as f32;
        (
            entity.position.x as f32 + self.entity_width(id) / 2.0,
            entity.position.y as f32 + height / 2.0,
        )
    }

    fn free_place(
        &self,
        association: &Association,
        first: EntityId,
        second: EntityId,
        snap: bool,
    ) -> Position {
        let model = self.editor.model();
        let width = self.association_width(association);
        let (a, mut b) = (self.entity_center(first), self.entity_center(second));
        if first == second {
            b.0 += 2.0 * (self.entity_width(first) / 2.0 + width);
        }
        let mut x = (a.0 + b.0) / 2.0 - width / 2.0;
        let mut y = (a.1 + b.1) / 2.0 - CARD_HEIGHT / 2.0;
        if snap {
            x = (x / GRID).round() * GRID;
            y = (y / GRID).round() * GRID;
        }
        let mut place = position(x, y);
        let covers = |place: Position, other: &Association| {
            let (x, y) = (place.x as f32, place.y as f32);
            let (ox, oy) = (other.position.x as f32, other.position.y as f32);
            let other_height = CARD_HEIGHT + 24.0 * other.attributes.len() as f32;
            x < ox + self.association_width(other)
                && ox < x + width
                && y < oy + other_height
                && oy < y + CARD_HEIGHT
        };
        while model
            .associations
            .values()
            .any(|other| covers(place, other))
        {
            place.y += 2 * GRID as i32;
        }
        place
    }

    pub fn set_cardinality(&mut self, leg: i32, choice: i32) {
        self.commit_draft();
        let choice = usize::try_from(choice).ok();
        let Some(&cardinality) = choice.and_then(|choice| CARDINALITIES.get(choice)) else {
            return;
        };
        let Some((id, rank, current)) = self.selected_leg(leg) else {
            return;
        };
        if current.cardinality != cardinality {
            self.execute(SetCardinality::new(id, rank, cardinality));
        }
    }

    pub fn set_identifying(&mut self, leg: i32, identifying: bool) {
        self.commit_draft();
        let Some((id, _, current)) = self.selected_leg(leg) else {
            return;
        };
        let weak = identifying.then_some(current.entity_id);
        self.execute(SetIdentification::new(id, weak));
    }

    /// Choose by rank in [`AssociationData::key_sides`].
    pub fn set_key_side(&mut self, choice: i32) {
        self.commit_draft();
        let Some(index) = self.selected_association() else {
            return;
        };
        let (Ok(choice), Some(id)) = (usize::try_from(choice), self.selected_association) else {
            return;
        };
        if self.associations()[index].key_side != choice {
            self.execute(SetKeySide::new(id, choice.checked_sub(1)));
        }
    }

    pub fn draft_role(&mut self, leg: i32, role: &str) {
        self.draft = self
            .selected_leg(leg)
            .map(|(id, rank, _)| (Target::Role(id, rank), role.to_owned()));
    }

    fn selected_leg(&self, leg: i32) -> Option<(AssociationId, usize, &Leg)> {
        let id = self.selected_association?;
        let rank = usize::try_from(leg).ok()?;
        let association = self.editor.model().associations.get(id)?;
        Some((id, rank, association.legs.get(rank)?))
    }

    pub fn move_association(&mut self, index: i32, x: f32, y: f32) {
        self.commit_draft();
        let Some(id) = self.association_at(index) else {
            return;
        };
        let target = position(x, y);
        if self.editor.model().associations[id].position != target {
            self.execute(MoveAssociation::new(id, target));
        }
    }
}

/// How far a leg is pushed sideways, so that those towards one same entity do
/// not cover each other.
fn bend(legs: &[Leg], rank: usize) -> f32 {
    let same = |leg: &&Leg| leg.entity_id == legs[rank].entity_id;
    let shared = legs.iter().filter(same).count();
    let before = legs[..rank].iter().filter(same).count();
    (shared - 1) as f32 - 2.0 * before as f32
}

/// Only a one-to-one association leaves a choice, and identification makes it.
fn key_sides(model: &Model, association: &Association) -> (Vec<String>, usize) {
    let single = |l: &Leg| matches!(l.cardinality, Cardinality::ZeroOne | Cardinality::OneOne);
    if association.identification.is_some()
        || association.legs.len() != 2
        || !association.legs.iter().all(single)
    {
        return (Vec::new(), 0);
    }
    let mut sides = vec!["Automatique".to_owned()];
    let reflexive = association.legs[0].entity_id == association.legs[1].entity_id;
    sides.extend(association.legs.iter().enumerate().map(|(rank, leg)| {
        let name = &model.entities[leg.entity_id].name;
        match &leg.role {
            Some(role) => format!("{name} ({role})"),
            None if reflexive => format!("{name} (patte {})", rank + 1),
            None => name.clone(),
        }
    }));
    let forced = association
        .legs
        .iter()
        .position(|l| l.forced_pk_side == Some(true));
    (sides, forced.map_or(0, |rank| rank + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_two_entities() -> Controller {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.create_entity(400.0, 200.0);
        controller
    }

    fn linked() -> Controller {
        let mut controller = with_two_entities();
        controller.pick(0, false);
        controller.pick(1, false);
        controller
    }

    fn labels(controller: &Controller) -> Vec<String> {
        let association = controller.associations().remove(0);
        association.legs.into_iter().map(|l| l.label).collect()
    }

    #[test]
    fn cardinalities_roles_and_identification_show_on_the_legs() {
        let mut controller = linked();
        controller.set_identifying(0, true);
        assert!(controller.message().contains("patte 1,1"));

        controller.set_cardinality(0, 1);
        controller.set_identifying(0, true);
        controller.draft_role(1, " chef ");
        controller.set_cardinality(1, 3);
        assert_eq!(labels(&controller), ["1,1(R)", "1,n chef"]);

        let stamp = controller.stamp();
        controller.set_cardinality(0, 2);
        assert_eq!(labels(&controller)[0], "1,1(R)");
        assert_ne!(controller.stamp(), stamp);

        controller.set_identifying(0, false);
        controller.undo();
        assert_eq!(labels(&controller)[0], "1,1(R)");
    }

    #[test]
    fn the_key_side_is_offered_for_one_to_one_only() {
        let mut controller = linked();
        assert!(controller.associations()[0].key_sides.is_empty());

        controller.set_cardinality(0, 0);
        controller.set_cardinality(1, 0);
        let association = controller.associations().remove(0);
        assert_eq!(
            association.key_sides,
            ["Automatique", "Entité 1", "Entité 2"]
        );

        controller.set_key_side(2);
        assert_eq!(controller.associations()[0].key_side, 2);
        controller.set_key_side(0);
        assert_eq!(controller.associations()[0].key_side, 0);
        controller.undo();
        assert_eq!(controller.associations()[0].key_side, 2);
    }

    #[test]
    fn an_association_takes_attributes_but_no_identifier() {
        let mut controller = linked();
        controller.add_attribute();
        controller.add_attribute();
        controller.draft_attribute_name(0, "quantite");
        controller.move_attribute(1, -1);

        let attributes = controller.associations().remove(0).attributes;
        assert_eq!(attributes[1].name, "quantite");
        assert!(!attributes[1].identifier && attributes[1].nullable);
        controller.set_identifier(0, true);
        assert!(controller.message().contains("identifiant"));

        controller.delete_attribute(0);
        assert_eq!(controller.associations()[0].attributes.len(), 1);
        assert!(controller.entities()[0].attributes.is_empty());
    }

    #[test]
    fn warnings_are_carried_by_their_object() {
        let mut controller = with_two_entities();
        assert_eq!(controller.entities()[0].warnings.len(), 2);
        controller.pick(0, false);
        controller.pick(0, false);
        assert_eq!(controller.entities()[0].warnings.len(), 1);
        assert!(controller.associations()[0].warnings[0].contains("rôle"));
    }

    #[test]
    fn two_clicks_link_two_entities_halfway_with_many_cardinalities() {
        let mut controller = with_two_entities();
        assert!(!controller.pick(0, false));
        assert_eq!(controller.linking(), Some(0));
        assert!(controller.pick(1, false));

        let association = controller.associations().remove(0);
        assert_eq!(association.name, "Association 1");
        assert_eq!(association.position, Position { x: 220, y: 100 });
        let legs: Vec<_> = association
            .legs
            .iter()
            .map(|l| (l.entity, l.bend))
            .collect();
        assert_eq!(legs, [(0, 0.0), (1, 0.0)]);
        assert!(association.legs.iter().all(|l| l.label == "0,n"));
        assert_eq!(controller.selected_association(), Some(0));
        assert_eq!(controller.selected_index(), None);
        assert_eq!(controller.linking(), None);
    }

    #[test]
    fn the_same_entity_twice_makes_a_reflexive_association_beside_it() {
        let mut controller = with_two_entities();
        controller.pick(0, false);
        controller.pick(0, false);

        let association = controller.associations().remove(0);
        assert!(association.position.x > 200);
        let legs: Vec<_> = association
            .legs
            .iter()
            .map(|l| (l.entity, l.bend))
            .collect();
        assert_eq!(legs, [(0, 1.0), (0, -1.0)]);
    }

    #[test]
    fn a_second_association_is_not_placed_on_the_first() {
        let mut controller = with_two_entities();
        for _ in 0..2 {
            controller.pick(0, true);
            controller.pick(1, true);
        }

        let places: Vec<_> = controller
            .associations()
            .iter()
            .map(|a| a.position)
            .collect();
        // Both on grid lines.
        assert_eq!(
            places,
            [Position { x: 240, y: 120 }, Position { x: 240, y: 200 }]
        );
    }

    #[test]
    fn a_cancelled_or_undone_first_click_links_nothing() {
        let mut controller = with_two_entities();
        controller.pick(0, false);
        controller.cancel_linking();
        assert!(!controller.pick(1, false));

        controller.undo();
        assert_eq!(controller.linking(), None);
        assert!(!controller.pick(0, false));
        assert!(controller.associations().is_empty());
    }

    #[test]
    fn an_association_is_moved_renamed_deleted_and_restored() {
        let mut controller = with_two_entities();
        controller.pick(0, false);
        controller.pick(1, false);
        controller.draft_name(" Passe ");
        controller.move_association(0, 40.0, 80.0);
        assert_eq!(controller.associations()[0].name, "Passe");

        controller.delete_selected();
        assert!(controller.associations().is_empty());
        controller.undo();
        controller.undo();
        assert_eq!(
            controller.associations()[0].position,
            Position { x: 220, y: 100 }
        );
    }

    #[test]
    fn deleting_an_entity_deletes_its_associations_and_undo_restores_them() {
        let mut controller = with_two_entities();
        controller.pick(0, false);
        controller.pick(1, false);
        controller.select(0);

        controller.delete_selected();
        assert!(controller.associations().is_empty());

        controller.undo();
        assert_eq!(controller.associations().len(), 1);
    }

    #[test]
    fn a_third_leg_is_added_and_removed() {
        let mut controller = linked();
        controller.create_entity(200.0, 400.0);
        let place = controller.associations()[0].position;

        controller.add_leg(0);
        assert_eq!(controller.adding_leg(), Some(0));
        assert!(controller.pick(2, false));
        assert_eq!(controller.adding_leg(), None);
        assert_eq!(labels(&controller), ["0,n", "0,n", "0,n"]);
        assert_eq!(controller.associations()[0].position, place);

        controller.remove_leg(0);
        assert_eq!(labels(&controller).len(), 2);
        controller.remove_leg(0);
        assert!(controller.message().contains("au moins deux"));
        controller.undo();
        assert_eq!(labels(&controller).len(), 3);
    }

    #[test]
    fn legs_towards_one_entity_are_spread_apart() {
        let mut controller = linked();
        for _ in 0..2 {
            controller.add_leg(0);
            controller.pick(0, false);
        }

        let bends: Vec<_> = controller.associations()[0]
            .legs
            .iter()
            .map(|l| (l.entity, l.bend))
            .collect();
        assert_eq!(bends, [(0, 2.0), (1, 0.0), (0, 0.0), (0, -2.0)]);
    }

    #[test]
    fn an_identifying_association_takes_no_leg_and_selecting_elsewhere_gives_up() {
        let mut controller = linked();
        controller.set_cardinality(0, 1);
        controller.set_identifying(0, true);
        controller.add_leg(0);
        assert_eq!(controller.adding_leg(), None);
        assert!(controller.message().contains("identification relative"));

        controller.set_identifying(0, false);
        controller.add_leg(0);
        controller.select(-1);
        assert_eq!(controller.adding_leg(), None);
        assert!(!controller.pick(0, false));
    }

    /// An association of three legs between three entities.
    fn ternary() -> Controller {
        let mut controller = linked();
        controller.create_entity(0.0, 400.0);
        controller.add_leg(0);
        controller.pick(2, false);
        controller
    }

    #[test]
    fn the_cif_tool_targets_the_clicked_entity() {
        let mut controller = ternary();
        controller.start_cif(0);
        assert_eq!(controller.adding_cif(), Some(0));
        controller.create_entity(600.0, 600.0);
        controller.start_cif(0);
        assert!(!controller.pick_cif(3));
        assert!(controller.message().contains("pas liée"));
        assert!(controller.pick_cif(1));

        let cifs = controller.cifs();
        assert_eq!((cifs[0].target, cifs[0].moved), (1, false));
        assert_eq!(cifs[0].sources, [0, 2]);
        assert!(controller.associations()[0].legs[1].cif);
    }

    #[test]
    fn a_binary_association_takes_no_cif() {
        let mut controller = linked();
        controller.start_cif(0);
        assert_eq!(controller.adding_cif(), None);
        assert!(controller.message().contains("cardinalité 1"));
    }

    #[test]
    fn a_leg_designates_the_target_when_its_entity_has_several() {
        let mut controller = ternary();
        controller.add_leg(0);
        controller.pick(0, false);
        controller.start_cif(0);
        assert!(controller.pick_cif(0));
        assert!(controller.message().contains("plusieurs pattes"));
        assert!(controller.cifs().is_empty());

        controller.set_cif(3, true);
        assert_eq!(controller.cifs()[0].leg, 3);
    }

    #[test]
    fn a_cif_is_moved_and_deleted_without_its_association() {
        let mut controller = ternary();
        controller.set_cif(0, true);
        controller.move_cif(0, 600.0, 40.0);
        assert_eq!(controller.cifs()[0].position, Position { x: 600, y: 40 });

        controller.select_cif(0);
        assert_eq!(controller.selected_cif(), Some(0));
        controller.delete_selected();
        assert!(controller.cifs().is_empty());
        assert_eq!(controller.associations().len(), 1);

        controller.undo();
        assert!(controller.cifs()[0].moved);
    }

    #[test]
    fn changing_the_legs_says_that_the_cif_is_gone() {
        let mut controller = ternary();
        controller.set_cif(0, true);
        controller.remove_leg(2);
        assert!(controller.cifs().is_empty());
        assert_eq!(controller.message(), CIF_REMOVED);
    }
}
