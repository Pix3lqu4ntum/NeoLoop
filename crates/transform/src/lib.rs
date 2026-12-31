//! MCD to MLD transformation rules.

mod associations;
mod mld;

use std::collections::{HashMap, HashSet};

use neoloop_core::{AttributeId, Entity, Model};

use associations::{EntityTables, junction_table};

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

    let junctions = model
        .associations
        .values()
        .map(|association| junction_table(model, association, &entities))
        .collect::<Result<Vec<_>, _>>()?;

    let mut tables = entities.tables;
    tables.extend(junctions);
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
    use neoloop_core::{Association, Attribute, Cardinality, DataType, EntityId, Leg};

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
        }
    }

    fn link(model: &mut Model, name: &str, legs: Vec<Leg>) {
        model.add_association(Association {
            name: name.into(),
            logic_name: String::new(),
            attributes: vec![],
            legs,
            comment: String::new(),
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
}
