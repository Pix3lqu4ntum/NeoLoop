//! Rules turning associations into keys and tables.

use std::collections::HashMap;

use neoloop_core::{Association, Cardinality, EntityId, Leg, Model};

use crate::{
    Column, ForeignKey, Table, TransformError, attribute_columns, logical_name, push_column,
};

/// The tables built from entities, found by entity.
pub(crate) struct EntityTables {
    pub tables: Vec<Table>,
    pub index: HashMap<EntityId, usize>,
}

impl EntityTables {
    fn of(&self, leg: &Leg, association: &Association) -> Result<&Table, TransformError> {
        self.index
            .get(&leg.entity_id)
            .map(|&i| &self.tables[i])
            .ok_or_else(|| TransformError::UnsupportedAssociation(association.name.clone()))
    }
}

fn is_many(cardinality: &Cardinality) -> bool {
    matches!(cardinality, Cardinality::ZeroMany | Cardinality::OneMany)
}

/// Copy the primary key of `target` into `table`. A column is named after the
/// referenced one, followed by the role if any, then by the referenced table
/// if the name is already taken.
fn add_foreign_key(
    table: &mut Table,
    target: &Table,
    role: Option<&str>,
    nullable: bool,
) -> Result<(), TransformError> {
    let mut columns = Vec::new();
    for referenced in &target.primary_key {
        let source = target
            .columns
            .iter()
            .find(|column| column.name == *referenced)
            .expect("primary key columns exist");
        let mut name = match role {
            Some(role) => format!("{referenced}_{role}"),
            None => referenced.clone(),
        };
        if table.columns.iter().any(|column| column.name == name) {
            name = format!("{name}_{}", target.name);
        }
        push_column(
            table,
            Column {
                name: name.clone(),
                data_type: source.data_type.clone(),
                nullable,
                unique: false,
            },
        )?;
        columns.push(name);
    }
    table.foreign_keys.push(ForeignKey {
        columns,
        table: target.name.clone(),
        references: target.primary_key.clone(),
    });
    Ok(())
}

/// A many-to-many association becomes a table keyed by both foreign keys.
pub(crate) fn junction_table(
    model: &Model,
    association: &Association,
    entities: &EntityTables,
) -> Result<Table, TransformError> {
    let [left, right] = association.legs.as_slice() else {
        return Err(TransformError::UnsupportedAssociation(
            association.name.clone(),
        ));
    };
    if !is_many(&left.cardinality) || !is_many(&right.cardinality) {
        return Err(TransformError::UnsupportedAssociation(
            association.name.clone(),
        ));
    }

    let mut table = Table {
        name: logical_name(&association.logic_name, &association.name),
        columns: Vec::new(),
        primary_key: Vec::new(),
        foreign_keys: Vec::new(),
    };
    for leg in [left, right] {
        let target = entities.of(leg, association)?;
        add_foreign_key(&mut table, target, leg.role.as_deref(), false)?;
    }
    table.primary_key = table.columns.iter().map(|c| c.name.clone()).collect();
    for column in attribute_columns(model, &association.attributes) {
        push_column(&mut table, column)?;
    }
    Ok(table)
}
