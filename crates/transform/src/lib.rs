//! MCD to MLD transformation rules.

mod mld;

use std::collections::HashSet;

use neoloop_core::{Entity, Model};

pub use mld::{Column, ForeignKey, Mld, Table};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum TransformError {
    #[error("entity `{0}` has no identifier")]
    MissingIdentifier(String),
    #[error("two tables are named `{0}`")]
    DuplicateTable(String),
    #[error("table `{table}` has two columns named `{column}`")]
    DuplicateColumn { table: String, column: String },
    #[error("associations are not supported yet: `{0}`")]
    UnsupportedAssociation(String),
}

/// Build the logical model. Tables and columns follow the order of the
/// conceptual model.
pub fn to_mld(model: &Model) -> Result<Mld, TransformError> {
    if let Some(association) = model.associations.values().next() {
        return Err(TransformError::UnsupportedAssociation(
            association.name.clone(),
        ));
    }

    let mut names = HashSet::new();
    let mut tables = Vec::new();
    for entity in model.entities.values() {
        let table = entity_table(model, entity)?;
        if !names.insert(table.name.clone()) {
            return Err(TransformError::DuplicateTable(table.name));
        }
        tables.push(table);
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

/// An entity becomes a table and its identifier becomes the primary key.
fn entity_table(model: &Model, entity: &Entity) -> Result<Table, TransformError> {
    let name = logical_name(&entity.logic_name, &entity.name);
    let mut columns: Vec<Column> = Vec::new();
    let mut primary_key = Vec::new();

    for attribute in entity
        .attributes
        .iter()
        .filter_map(|&id| model.attributes.get(id))
    {
        let column = logical_name(&attribute.logic_name, &attribute.conceptual_name);
        if columns.iter().any(|existing| existing.name == column) {
            return Err(TransformError::DuplicateColumn {
                table: name,
                column,
            });
        }
        if attribute.is_identifier {
            primary_key.push(column.clone());
        }
        columns.push(Column {
            name: column,
            data_type: attribute.data_type.clone(),
            nullable: attribute.is_nullable && !attribute.is_identifier,
            unique: attribute.is_unique,
        });
    }

    if primary_key.is_empty() {
        return Err(TransformError::MissingIdentifier(entity.name.clone()));
    }
    Ok(Table {
        name,
        columns,
        primary_key,
        foreign_keys: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use neoloop_core::{Association, Attribute, DataType};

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
}
