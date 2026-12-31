//! MCD to MLD transformation rules.

mod associations;
mod culprit;
mod mld;

use std::collections::{HashMap, HashSet};

use neoloop_core::{AttributeId, Entity, Model};

use associations::{EntityTables, association_table, foreign_key, identify, is_many};

pub use culprit::{Object, culprit};
pub use mld::{Column, ForeignKey, Mld, Table};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum TransformError {
    #[error("entity `{0}` has no identifier")]
    MissingIdentifier(String),
    #[error("two tables are named `{0}`")]
    DuplicateTable(String),
    #[error("table `{table}` has two columns named `{column}`")]
    DuplicateColumn { table: String, column: String },
    #[error("association `{0}` is not supported yet")]
    UnsupportedAssociation(String),
    #[error("association `{0}` cannot identify its weak entity")]
    InvalidIdentification(String),
    #[error("both sides of association `{0}` are forced to hold the key")]
    ConflictingForcedSide(String),
}

/// Build the logical model. Tables from entities come first, then tables from
/// associations, each in the order of the conceptual model.
pub fn to_mld(model: &Model) -> Result<Mld, TransformError> {
    let mut entities = EntityTables {
        tables: Vec::new(),
        index: HashMap::new(),
    };
    for (id, entity) in &model.entities {
        entities.index.insert(id, entities.tables.len());
        entities.tables.push(entity_table(model, entity)?);
    }

    // Identifications change primary keys, so they come before any rule that
    // copies one.
    let (identifying, others): (Vec<_>, Vec<_>) = model
        .associations
        .values()
        .partition(|a| a.identification.is_some());
    identify(model, identifying, &mut entities)?;

    // Only a binary association with a maximum of 1 is folded into an entity
    // table. A missing leg is reported when the table is built.
    let (to_one, own_table): (Vec<_>, Vec<_>) = others
        .into_iter()
        .partition(|a| a.legs.len() == 2 && !a.legs.iter().all(|leg| is_many(&leg.cardinality)));
    for association in to_one {
        foreign_key(model, association, &mut entities)?;
    }
    let association_tables = own_table
        .into_iter()
        .map(|association| association_table(model, association, &entities))
        .collect::<Result<Vec<_>, _>>()?;

    let mut tables = entities.tables;
    tables.extend(association_tables);
    let mut names = HashSet::new();
    if let Some(table) = tables.iter().find(|t| !names.insert(t.name.as_str())) {
        return Err(TransformError::DuplicateTable(table.name.clone()));
    }
    Ok(Mld { tables })
}

/// The logic name when there is one, the conceptual name otherwise.
fn logical_name(logic_name: &str, conceptual_name: &str) -> String {
    if logic_name.is_empty() {
        conceptual_name.to_owned()
    } else {
        logic_name.to_owned()
    }
}

fn attribute_columns<'a>(
    model: &'a Model,
    ids: &'a [AttributeId],
) -> impl Iterator<Item = Column> + 'a {
    ids.iter()
        .filter_map(|&id| model.attributes.get(id))
        .map(|attribute| Column {
            name: logical_name(&attribute.logic_name, &attribute.conceptual_name),
            data_type: attribute.data_type.clone(),
            nullable: attribute.is_nullable && !attribute.is_identifier,
            unique: attribute.is_unique,
        })
}

fn push_column(table: &mut Table, column: Column) -> Result<(), TransformError> {
    if table.columns.iter().any(|c| c.name == column.name) {
        return Err(TransformError::DuplicateColumn {
            table: table.name.clone(),
            column: column.name,
        });
    }
    table.columns.push(column);
    Ok(())
}

/// An entity becomes a table and its identifier becomes the primary key.
fn entity_table(model: &Model, entity: &Entity) -> Result<Table, TransformError> {
    let mut table = Table {
        name: logical_name(&entity.logic_name, &entity.name),
        columns: Vec::new(),
        primary_key: Vec::new(),
        alternate_keys: Vec::new(),
        foreign_keys: Vec::new(),
    };
    let attributes = entity
        .attributes
        .iter()
        .filter_map(|&id| model.attributes.get(id));
    for (attribute, column) in attributes.zip(attribute_columns(model, &entity.attributes)) {
        if attribute.is_identifier {
            table.primary_key.push(column.name.clone());
        }
        push_column(&mut table, column)?;
    }

    if table.primary_key.is_empty() {
        return Err(TransformError::MissingIdentifier(entity.name.clone()));
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use neoloop_core::{
        Association, Attribute, Cardinality, DataType, EntityId, Identification, Leg,
    };

    use super::*;

    fn attribute(name: &str, is_identifier: bool) -> Attribute {
        Attribute {
            conceptual_name: name.into(),
            logic_name: String::new(),
            data_type: DataType::Counter,
            is_nullable: true,
            is_unique: false,
            is_identifier,
            complement: String::new(),
            comment: String::new(),
        }
    }

    fn entity(model: &mut Model, name: &str, attributes: &[(&str, bool)]) {
        let id = model.add_entity(name);
        for &(name, is_identifier) in attributes {
            model.add_attribute(id, attribute(name, is_identifier));
        }
    }

    #[test]
    fn an_entity_becomes_a_table_keyed_by_its_identifier() {
        let mut model = Model::new();
        entity(&mut model, "Client", &[("number", true), ("name", false)]);

        let mld = to_mld(&model).expect("valid model");

        let table = &mld.tables[0];
        assert_eq!(table.name, "Client");
        assert_eq!(table.primary_key, ["number"]);
        assert_eq!(table.columns.len(), 2);
        assert!(!table.columns[0].nullable);
        assert!(table.columns[1].nullable);
    }

    #[test]
    fn a_composite_identifier_gives_a_composite_key_and_logic_names_win() {
        let mut model = Model::new();
        entity(&mut model, "Flight", &[("code", true), ("date", true)]);
        let id = model.entities.keys().next().expect("one entity");
        model.entities[id].logic_name = "flight".into();

        let mld = to_mld(&model).expect("valid model");

        assert_eq!(mld.tables[0].name, "flight");
        assert_eq!(mld.tables[0].primary_key, ["code", "date"]);
    }

    #[test]
    fn an_entity_without_identifier_is_rejected() {
        let mut model = Model::new();
        entity(&mut model, "Note", &[("text", false)]);

        assert_eq!(
            to_mld(&model),
            Err(TransformError::MissingIdentifier("Note".into()))
        );
    }

    #[test]
    fn duplicate_names_are_rejected() {
        let mut model = Model::new();
        entity(&mut model, "A", &[("id", true), ("id", false)]);
        assert!(matches!(
            to_mld(&model),
            Err(TransformError::DuplicateColumn { .. })
        ));

        let mut model = Model::new();
        entity(&mut model, "A", &[("id", true)]);
        entity(&mut model, "A", &[("id", true)]);
        assert_eq!(
            to_mld(&model),
            Err(TransformError::DuplicateTable("A".into()))
        );
    }

    #[test]
    fn associations_are_rejected_rather_than_ignored() {
        let mut model = Model::new();
        model.add_association(Association {
            name: "Owns".into(),
            logic_name: String::new(),
            attributes: vec![],
            legs: vec![],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        });

        assert_eq!(
            to_mld(&model),
            Err(TransformError::UnsupportedAssociation("Owns".into()))
        );
    }

    fn leg(entity_id: EntityId, cardinality: Cardinality, role: Option<&str>) -> Leg {
        Leg {
            entity_id,
            cardinality,
            role: role.map(String::from),
            forced_pk_side: None,
            cif_target: false,
        }
    }

    fn link(model: &mut Model, name: &str, legs: Vec<Leg>) {
        model.add_association(Association {
            name: name.into(),
            logic_name: String::new(),
            attributes: vec![],
            legs,
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: None,
        });
    }

    #[test]
    fn many_to_many_becomes_a_junction_table() {
        let mut model = Model::new();
        entity(&mut model, "Order", &[("id", true)]);
        entity(&mut model, "Product", &[("id", true)]);
        let ids: Vec<_> = model.entities.keys().collect();
        link(
            &mut model,
            "Contains",
            vec![
                leg(ids[0], Cardinality::OneMany, None),
                leg(ids[1], Cardinality::ZeroMany, None),
            ],
        );
        let quantity = model.attributes.insert(attribute("quantity", false));
        let association = model.associations.keys().next().expect("one");
        model.associations[association].attributes.push(quantity);

        let mld = to_mld(&model).expect("valid model");

        let table = &mld.tables[2];
        assert_eq!(table.name, "Contains");
        assert_eq!(table.primary_key, ["id", "id_Product"]);
        assert_eq!(table.columns[2].name, "quantity");
        assert_eq!(table.foreign_keys[0].table, "Order");
        assert_eq!(table.foreign_keys[1].columns, ["id_Product"]);
        assert_eq!(table.foreign_keys[1].references, ["id"]);
    }

    #[test]
    fn roles_name_the_columns_of_a_reflexive_association() {
        let mut model = Model::new();
        entity(&mut model, "Part", &[("ref", true)]);
        let part = model.entities.keys().next().expect("one");
        link(
            &mut model,
            "Composes",
            vec![
                leg(part, Cardinality::ZeroMany, Some("whole")),
                leg(part, Cardinality::ZeroMany, Some("piece")),
            ],
        );

        let mld = to_mld(&model).expect("valid model");

        assert_eq!(mld.tables[1].primary_key, ["ref_whole", "ref_piece"]);
    }

    /// A model with one entity per name, each identified by `id`.
    fn entities(names: &[&str]) -> (Model, Vec<EntityId>) {
        let mut model = Model::new();
        for name in names {
            entity(&mut model, name, &[("id", true)]);
        }
        let ids = model.entities.keys().collect();
        (model, ids)
    }

    #[test]
    fn one_to_many_puts_the_key_on_the_single_side() {
        for (cardinality, nullable) in [(Cardinality::OneOne, false), (Cardinality::ZeroOne, true)]
        {
            let (mut model, ids) = entities(&["Client", "Order"]);
            link(
                &mut model,
                "Places",
                vec![
                    leg(ids[0], Cardinality::ZeroMany, None),
                    leg(ids[1], cardinality, None),
                ],
            );
            let date = model.attributes.insert(attribute("date", false));
            let association = model.associations.keys().next().expect("one");
            model.associations[association].attributes.push(date);
            model.attributes[date].is_nullable = false;

            let mld = to_mld(&model).expect("valid model");

            assert_eq!(mld.tables.len(), 2);
            let order = &mld.tables[1];
            assert_eq!(order.foreign_keys[0].table, "Client");
            assert!(!order.foreign_keys[0].unique);
            assert_eq!(order.columns[1].name, "id_Client");
            assert_eq!(order.columns[1].nullable, nullable);
            assert_eq!(order.columns[2].nullable, nullable);
        }
    }

    #[test]
    fn one_to_one_picks_the_forced_then_the_mandatory_then_the_first_side() {
        use Cardinality::{OneOne, ZeroOne};
        for (left, right, forced, holder) in [
            (ZeroOne, ZeroOne, None, 0),
            (ZeroOne, OneOne, None, 1),
            (OneOne, ZeroOne, None, 0),
            (ZeroOne, OneOne, Some(0), 0),
            (ZeroOne, ZeroOne, Some(1), 1),
        ] {
            let (mut model, ids) = entities(&["A", "B"]);
            let mut legs = vec![leg(ids[0], left, None), leg(ids[1], right, None)];
            if let Some(side) = forced {
                legs[side].forced_pk_side = Some(true);
            }
            link(&mut model, "Has", legs);

            let mld = to_mld(&model).expect("valid model");

            assert_eq!(mld.tables[holder].foreign_keys.len(), 1);
            assert!(mld.tables[holder].foreign_keys[0].unique);
            assert!(mld.tables[1 - holder].foreign_keys.is_empty());
        }
    }

    #[test]
    fn forcing_both_sides_is_rejected() {
        let (mut model, ids) = entities(&["A", "B"]);
        let mut legs = vec![
            leg(ids[0], Cardinality::OneOne, None),
            leg(ids[1], Cardinality::OneOne, None),
        ];
        legs.iter_mut().for_each(|l| l.forced_pk_side = Some(true));
        link(&mut model, "Has", legs);

        assert_eq!(
            to_mld(&model),
            Err(TransformError::ConflictingForcedSide("Has".into()))
        );
    }

    #[test]
    fn a_reflexive_one_to_many_references_its_own_table() {
        let (mut model, ids) = entities(&["Employee"]);
        link(
            &mut model,
            "Manages",
            vec![
                leg(ids[0], Cardinality::ZeroOne, None),
                leg(ids[0], Cardinality::ZeroMany, Some("manager")),
            ],
        );

        let mld = to_mld(&model).expect("valid model");

        assert_eq!(mld.tables[0].foreign_keys[0].columns, ["id_manager"]);
        assert_eq!(mld.tables[0].foreign_keys[0].table, "Employee");
    }

    /// Make `weak` identified by `owner`.
    fn identify_by(model: &mut Model, weak: EntityId, owner: EntityId) {
        model.add_association(Association {
            name: "Identifies".into(),
            logic_name: String::new(),
            attributes: vec![],
            legs: vec![
                leg(weak, Cardinality::OneOne, None),
                leg(owner, Cardinality::ZeroMany, None),
            ],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
            identification: Some(Identification { weak_entity: weak }),
        });
    }

    #[test]
    fn a_chain_of_identifications_carries_the_whole_key() {
        let (mut model, ids) = entities(&["Building", "Floor", "Room"]);
        // Declared against the dependency order.
        identify_by(&mut model, ids[2], ids[1]);
        identify_by(&mut model, ids[1], ids[0]);

        let mld = to_mld(&model).expect("valid model");

        let floor = &mld.tables[1];
        assert_eq!(floor.primary_key, ["id", "id_Building"]);
        let room = &mld.tables[2];
        assert_eq!(room.primary_key.len(), 3);
        assert_eq!(room.foreign_keys[0].references, floor.primary_key);
    }

    #[test]
    fn a_cycle_of_identifications_is_rejected() {
        let (mut model, ids) = entities(&["A", "B"]);
        identify_by(&mut model, ids[0], ids[1]);
        identify_by(&mut model, ids[1], ids[0]);

        assert!(matches!(
            to_mld(&model),
            Err(TransformError::InvalidIdentification(_))
        ));
    }

    /// The example of spec 0002: a teacher, a class and a subject.
    fn teaching(cardinalities: [Cardinality; 3]) -> Model {
        let mut model = Model::new();
        entity(&mut model, "Enseignant", &[("id_enseignant", true)]);
        entity(&mut model, "Classe", &[("code_classe", true)]);
        entity(&mut model, "Matiere", &[("code_matiere", true)]);
        let ids: Vec<_> = model.entities.keys().collect();
        let legs = ids.into_iter().zip(cardinalities);
        link(
            &mut model,
            "Enseigner",
            legs.map(|(id, cardinality)| leg(id, cardinality, None))
                .collect(),
        );
        let hours = model.attributes.insert(attribute("nb_heures", false));
        let association = model.associations.keys().next().expect("one");
        model.associations[association].attributes.push(hours);
        model
    }

    #[test]
    fn a_ternary_association_is_keyed_by_all_its_legs() {
        use Cardinality::{OneMany, ZeroMany};

        let mld = to_mld(&teaching([ZeroMany, OneMany, ZeroMany])).expect("valid model");

        let table = &mld.tables[3];
        let names: Vec<_> = table.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["id_enseignant", "code_classe", "code_matiere", "nb_heures"]
        );
        assert_eq!(table.primary_key, names[..3]);
        assert!(table.alternate_keys.is_empty());
        assert_eq!(table.foreign_keys.len(), 3);
        assert!(table.columns[..3].iter().all(|c| !c.nullable));
        assert!(mld.tables[..3].iter().all(|t| t.foreign_keys.is_empty()));
    }

    #[test]
    fn each_max_one_leg_of_a_ternary_association_is_a_key() {
        use Cardinality::{OneOne, ZeroMany, ZeroOne};

        let mld = to_mld(&teaching([ZeroMany, ZeroOne, OneOne])).expect("valid model");

        let table = &mld.tables[3];
        assert_eq!(table.primary_key, ["code_classe"]);
        assert_eq!(table.alternate_keys, [["code_matiere"]]);
        // Kept out of the entity tables, and not nullable.
        assert!(table.columns[..3].iter().all(|c| !c.nullable));
        assert!(mld.tables[..3].iter().all(|t| t.foreign_keys.is_empty()));
    }

    #[test]
    fn an_identification_through_three_legs_is_rejected() {
        let (mut model, ids) = entities(&["A", "B", "C"]);
        identify_by(&mut model, ids[0], ids[1]);
        let association = model.associations.keys().next().expect("one");
        let third = leg(ids[2], Cardinality::ZeroMany, None);
        model.associations[association].legs.push(third);

        assert_eq!(
            to_mld(&model),
            Err(TransformError::InvalidIdentification("Identifies".into()))
        );
    }
}
