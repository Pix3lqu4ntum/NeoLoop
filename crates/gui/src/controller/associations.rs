//! What the window does with associations.

use neoloop_core::{
    AddAssociation, Association, AssociationId, Cardinality, EntityId, Leg, Model, MoveAssociation,
    Position, SetCardinality, SetIdentification, SetKeySide,
};

use super::{AttributeData, Controller, Target, attribute_data, position, warning};
use crate::geometry::{self, CARD_HEIGHT, GRID};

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
                let reflexive = association
                    .legs
                    .iter()
                    .all(|l| l.entity_id == association.legs[0].entity_id);
                let (key_sides, key_side) = key_sides(model, association, reflexive);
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
                                bend: match (reflexive, rank) {
                                    (false, _) => 0.0,
                                    (true, 0) => 1.0,
                                    (true, _) => -1.0,
                                },
                            })
                        })
                        .collect(),
                }
            })
            .collect()
    }

    pub fn selected_association(&self) -> Option<usize> {
        let selected = self.selected_association?;
        self.association_ids().iter().position(|&id| id == selected)
    }

    pub fn select_association(&mut self, index: i32) {
        self.commit_draft();
        self.added = None;
        self.selected = None;
        self.selected_association = self.association_at(index);
        self.stamp += 1;
    }

    /// Rank of the first entity clicked with the association tool.
    pub fn linking(&self) -> Option<usize> {
        let linking = self.linking?;
        self.ids().iter().position(|&id| id == linking)
    }

    /// Click an entity with the association tool. The second click links it to
    /// the first one, and returns `true`.
    pub fn pick(&mut self, index: i32, snap: bool) -> bool {
        self.commit_draft();
        let Some(second) = self.id_at(index) else {
            return false;
        };
        let first = self.linking.take();
        let Some(first) = first.filter(|&id| self.editor.model().entities.contains_key(id)) else {
            self.linking = Some(second);
            return false;
        };
        self.create_association(first, second, snap);
        true
    }

    pub fn cancel_linking(&mut self) {
        self.linking = None;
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
        };
        let mut association = Association {
            name,
            logic_name: String::new(),
            attributes: Vec::new(),
            legs: vec![leg(first), leg(second)],
            comment: String::new(),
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
    fn free_place(
        &self,
        association: &Association,
        first: EntityId,
        second: EntityId,
        snap: bool,
    ) -> Position {
        let model = self.editor.model();
        let width = self.association_width(association);
        let center = |id: EntityId| {
            let entity = &model.entities[id];
            let height = CARD_HEIGHT + 24.0 * entity.attributes.len() as f32;
            (
                entity.position.x as f32 + self.entity_width(id) / 2.0,
                entity.position.y as f32 + height / 2.0,
            )
        };
        let (a, mut b) = (center(first), center(second));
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

/// Only a one-to-one association leaves a choice, and identification makes it.
fn key_sides(model: &Model, association: &Association, reflexive: bool) -> (Vec<String>, usize) {
    let single = |l: &Leg| matches!(l.cardinality, Cardinality::ZeroOne | Cardinality::OneOne);
    if association.identification.is_some() || !association.legs.iter().all(single) {
        return (Vec::new(), 0);
    }
    let mut sides = vec!["Automatique".to_owned()];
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
}
