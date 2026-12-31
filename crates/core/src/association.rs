use crate::{AttributeId, EntityId, Position};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Association {
    pub name: String,
    pub logic_name: String,
    pub attributes: Vec<AttributeId>,
    pub legs: Vec<Leg>,
    pub comment: String,
    /// Presence indicates this association is identifying (identification
    /// relative). `weak_entity` designates which of the legs' entities is
    /// the dependent (weak) side. `None` means a regular association.
    pub identification: Option<Identification>,
    #[serde(default)]
    pub position: Position,
    /// Where the circle of each CIF was moved, in the order of their target
    /// legs. It never ends with `None`, and is shorter than the number of CIF
    /// when the last ones were not moved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cif_positions: Vec<Option<Position>>,
}

impl Association {
    /// The ranks of the legs targeted by a CIF. The sources of each are all
    /// the other legs.
    pub fn cif_targets(&self) -> impl Iterator<Item = usize> + '_ {
        let legs = self.legs.iter().enumerate();
        legs.filter_map(|(rank, leg)| leg.cif_target.then_some(rank))
    }

    /// Where the circle of the CIF targeting `leg` was moved, if it was.
    pub fn cif_position(&self, leg: usize) -> Option<Position> {
        let rank = self.cif_targets().position(|target| target == leg)?;
        self.cif_positions.get(rank).copied().flatten()
    }

    pub(crate) fn trim_cif_positions(&mut self) {
        let targets = self.cif_targets().count();
        self.cif_positions.truncate(targets);
        while self.cif_positions.last() == Some(&None) {
            self.cif_positions.pop();
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identification {
    pub weak_entity: EntityId,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leg {
    pub entity_id: EntityId,
    pub cardinality: Cardinality,
    pub role: Option<String>,
    /// `Some(true)` asks for the table of this leg's entity to hold the
    /// foreign key. Only meaningful when both legs of the association have a
    /// max cardinality of One. Ignored otherwise.
    pub forced_pk_side: Option<bool>,
    /// The other legs of the association determine this one: a functional
    /// integrity constraint (CIF), on three legs or more only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cif_target: bool,
}

/// The four standard Merise cardinalities carried by each end of an
/// association: (0,1), (1,1), (0,n) and (1,n).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cardinality {
    ZeroOne,
    OneOne,
    ZeroMany,
    OneMany,
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotmap::SlotMap;

    fn dummy_entity_ids() -> (EntityId, EntityId) {
        let mut entities: SlotMap<EntityId, ()> = SlotMap::with_key();
        let a = entities.insert(());
        let b = entities.insert(());
        (a, b)
    }

    #[test]
    fn regular_association_has_no_identification() {
        let (a, b) = dummy_entity_ids();

        let assoc = Association {
            name: "Owns".into(),
            logic_name: "owns".into(),
            attributes: vec![],
            legs: vec![
                Leg {
                    entity_id: a,
                    cardinality: Cardinality::OneMany,
                    role: None,
                    forced_pk_side: None,
                    cif_target: false,
                },
                Leg {
                    entity_id: b,
                    cardinality: Cardinality::ZeroOne,
                    role: None,
                    forced_pk_side: None,
                    cif_target: false,
                },
            ],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        };

        assert!(assoc.identification.is_none());
    }

    #[test]
    fn identifying_association_designates_exactly_one_weak_entity() {
        let (owner, dependent) = dummy_entity_ids();

        let assoc = Association {
            name: "HasLine".into(),
            logic_name: "has_line".into(),
            attributes: vec![],
            legs: vec![
                Leg {
                    entity_id: owner,
                    cardinality: Cardinality::OneOne,
                    role: None,
                    forced_pk_side: None,
                    cif_target: false,
                },
                Leg {
                    entity_id: dependent,
                    cardinality: Cardinality::ZeroMany,
                    role: None,
                    forced_pk_side: None,
                    cif_target: false,
                },
            ],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: Some(Identification {
                weak_entity: dependent,
            }),
        };

        // The type guarantees at most one weak entity can ever be designated —
        // this test just confirms it points to the intended leg, not the owner.
        let weak = assoc.identification.as_ref().unwrap().weak_entity;
        assert_eq!(weak, dependent);
        assert_ne!(weak, owner);
    }

    #[test]
    fn reflexive_association_uses_roles_to_disambiguate_legs() {
        let mut entities: SlotMap<EntityId, ()> = SlotMap::with_key();
        let employee = entities.insert(());

        let assoc = Association {
            name: "Manages".into(),
            logic_name: "manages".into(),
            attributes: vec![],
            legs: vec![
                Leg {
                    entity_id: employee,
                    cardinality: Cardinality::ZeroOne,
                    role: Some("manager".into()),
                    forced_pk_side: None,
                    cif_target: false,
                },
                Leg {
                    entity_id: employee,
                    cardinality: Cardinality::ZeroMany,
                    role: Some("subordinate".into()),
                    forced_pk_side: None,
                    cif_target: false,
                },
            ],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        };

        // Both legs reference the same entity (reflexive) — roles are what
        // will let `transform` generate distinct FK column names later.
        assert_eq!(assoc.legs[0].entity_id, assoc.legs[1].entity_id);
        assert_ne!(assoc.legs[0].role, assoc.legs[1].role);
    }
}
