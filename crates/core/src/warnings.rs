//! The Merise rules that are only warned about: a model being drawn is often
//! incomplete, so they are reported on the object until it is fixed.

use crate::{AssociationId, Cardinality, EntityId, Model, command::same_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// An entity has an identifier.
    MissingIdentifier,
    /// An entity takes part in at least one association.
    NoAssociation,
    /// An entity holding several legs of an association names the role of each.
    MissingRole,
    /// These roles differ from each other.
    DuplicateRole,
    /// A `0,1` or `1,1` leg among three or more: the association is to be
    /// decomposed.
    MaxOneLeg,
    /// A leg already determines the others, the target of this CIF included.
    RedundantCif,
    /// With a `0,1` or `1,1` leg, attributes belong to that entity.
    MisplacedAttributes,
}

impl Model {
    pub fn entity_warnings(&self, id: EntityId) -> Vec<Warning> {
        let Some(entity) = self.entities.get(id) else {
            return Vec::new();
        };
        let mut warnings = Vec::new();
        let identified = entity
            .attributes
            .iter()
            .filter_map(|&id| self.attributes.get(id))
            .any(|attribute| attribute.is_identifier);
        if !identified {
            warnings.push(Warning::MissingIdentifier);
        }
        let linked = self
            .associations
            .values()
            .any(|a| a.legs.iter().any(|leg| leg.entity_id == id));
        if !linked {
            warnings.push(Warning::NoAssociation);
        }
        warnings
    }

    pub fn association_warnings(&self, id: AssociationId) -> Vec<Warning> {
        let Some(association) = self.associations.get(id) else {
            return Vec::new();
        };
        let legs = &association.legs;
        let mut warnings = Vec::new();
        // The legs sharing their entity with another one, and that other one.
        let shared = legs.iter().enumerate().flat_map(|(rank, leg)| {
            let others = legs.iter().skip(rank + 1);
            others
                .filter(|other| other.entity_id == leg.entity_id)
                .map(move |other| (leg, other))
        });
        if shared
            .clone()
            .any(|(a, b)| a.role.is_none() || b.role.is_none())
        {
            warnings.push(Warning::MissingRole);
        }
        if shared
            .clone()
            .any(|(a, b)| matches!((&a.role, &b.role), (Some(a), Some(b)) if same_name(a, b)))
        {
            warnings.push(Warning::DuplicateRole);
        }
        let single = legs
            .iter()
            .any(|l| matches!(l.cardinality, Cardinality::ZeroOne | Cardinality::OneOne));
        if single && legs.len() > 2 {
            warnings.push(Warning::MaxOneLeg);
        }
        let redundant = association.cif_targets().any(|target| {
            let mut others = legs.iter().enumerate().filter(|&(rank, _)| rank != target);
            others.any(|(_, leg)| {
                matches!(leg.cardinality, Cardinality::ZeroOne | Cardinality::OneOne)
            })
        });
        if redundant {
            warnings.push(Warning::RedundantCif);
        }
        if single && !association.attributes.is_empty() {
            warnings.push(Warning::MisplacedAttributes);
        }
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AddAssociation, AddAssociationAttribute, AddAttribute, AddEntity, AddLeg, Association,
        Attribute, DataType, Editor, Leg, SetCardinality, SetCif, SetRole,
    };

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

    #[test]
    fn warnings_last_until_the_model_is_fixed() {
        let mut editor = Editor::default();
        let entity = editor.execute(AddEntity::new("Salarié")).unwrap();
        assert_eq!(
            editor.model().entity_warnings(entity),
            [Warning::MissingIdentifier, Warning::NoAssociation]
        );

        editor
            .execute(AddAttribute::new(entity, attribute("matricule", true)))
            .unwrap();
        let leg = || Leg {
            entity_id: entity,
            cardinality: Cardinality::ZeroMany,
            role: None,
            forced_pk_side: None,
            cif_target: false,
        };
        let link = editor
            .execute(AddAssociation::new(Association {
                name: "Dirige".into(),
                logic_name: String::new(),
                attributes: Vec::new(),
                legs: vec![leg(), leg()],
                comment: String::new(),
                cif_positions: Vec::new(),
                identification: None,
                position: Default::default(),
            }))
            .unwrap();
        assert!(editor.model().entity_warnings(entity).is_empty());
        assert_eq!(
            editor.model().association_warnings(link),
            [Warning::MissingRole]
        );

        editor.execute(SetRole::new(link, 0, "chef")).unwrap();
        editor.execute(SetRole::new(link, 1, "équipier")).unwrap();
        assert!(editor.model().association_warnings(link).is_empty());

        editor
            .execute(AddAssociationAttribute::new(
                link,
                attribute("depuis", false),
            ))
            .unwrap();
        assert!(editor.model().association_warnings(link).is_empty());
        editor
            .execute(SetCardinality::new(link, 1, Cardinality::ZeroOne))
            .unwrap();
        assert_eq!(
            editor.model().association_warnings(link),
            [Warning::MisplacedAttributes]
        );
    }

    #[test]
    fn roles_are_asked_for_the_entity_linked_twice_only() {
        let mut editor = Editor::default();
        let person = editor.execute(AddEntity::new("Personne")).unwrap();
        let city = editor.execute(AddEntity::new("Ville")).unwrap();
        let leg = |entity_id| Leg {
            entity_id,
            cardinality: Cardinality::ZeroMany,
            role: None,
            forced_pk_side: None,
            cif_target: false,
        };
        let link = editor
            .execute(AddAssociation::new(Association {
                name: "Marier".into(),
                logic_name: String::new(),
                attributes: Vec::new(),
                legs: vec![leg(person), leg(city)],
                comment: String::new(),
                cif_positions: Vec::new(),
                identification: None,
                position: Default::default(),
            }))
            .unwrap();
        editor.execute(AddLeg::new(link, person)).unwrap();
        let warnings = |editor: &Editor| editor.model().association_warnings(link);
        assert_eq!(warnings(&editor), [Warning::MissingRole]);

        editor.execute(SetRole::new(link, 0, "époux")).unwrap();
        editor.execute(SetRole::new(link, 2, "Époux")).unwrap();
        assert_eq!(warnings(&editor), [Warning::DuplicateRole]);
        editor.execute(SetRole::new(link, 2, "épouse")).unwrap();
        assert!(warnings(&editor).is_empty());

        editor
            .execute(SetCardinality::new(link, 1, Cardinality::OneOne))
            .unwrap();
        assert_eq!(warnings(&editor), [Warning::MaxOneLeg]);

        // Targeting the determining leg says something new, another one not.
        editor.execute(SetCif::new(link, 1, true)).unwrap();
        assert_eq!(warnings(&editor), [Warning::MaxOneLeg]);
        editor.execute(SetCif::new(link, 0, true)).unwrap();
        assert_eq!(
            warnings(&editor),
            [Warning::MaxOneLeg, Warning::RedundantCif]
        );
    }
}
