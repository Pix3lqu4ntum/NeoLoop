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

pub(crate) fn is_many(cardinality: &Cardinality) -> bool {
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
    unique: bool,
) -> Result<Vec<String>, TransformError> {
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
        columns: columns.clone(),
        table: target.name.clone(),
        references: target.primary_key.clone(),
        unique,
    });
    Ok(columns)
}

/// A many-to-many association, or one of three legs or more, becomes a table
/// with one foreign key per leg.
pub(crate) fn association_table(
    model: &Model,
    association: &Association,
    entities: &EntityTables,
) -> Result<Table, TransformError> {
    if association.legs.len() < 2 {
        return Err(TransformError::UnsupportedAssociation(
            association.name.clone(),
        ));
    }

    let mut table = Table {
        name: logical_name(&association.logic_name, &association.name),
        columns: Vec::new(),
        primary_key: Vec::new(),
        alternate_keys: Vec::new(),
        foreign_keys: Vec::new(),
    };
    // The columns of each leg that determines all the others.
    let mut candidates = Vec::new();
    for leg in &association.legs {
        let target = entities.of(leg, association)?;
        let columns = add_foreign_key(&mut table, target, leg.role.as_deref(), false, false)?;
        if !is_many(&leg.cardinality) {
            candidates.push(columns);
        }
    }
    if candidates.is_empty() {
        candidates.push(table.columns.iter().map(|c| c.name.clone()).collect());
    }
    table.primary_key = candidates.remove(0);
    table.alternate_keys = candidates;
    for column in attribute_columns(model, &association.attributes) {
        push_column(&mut table, column)?;
    }
    Ok(table)
}

fn binary(association: &Association) -> Result<[&Leg; 2], TransformError> {
    match association.legs.as_slice() {
        [left, right] => Ok([left, right]),
        _ => Err(TransformError::UnsupportedAssociation(
            association.name.clone(),
        )),
    }
}

/// Migrate the other side of `association` into the table of `holder`: its key
/// becomes a foreign key, and the association attributes follow it.
fn migrate(
    model: &Model,
    association: &Association,
    holder: &Leg,
    target: &Leg,
    entities: &mut EntityTables,
) -> Result<Vec<String>, TransformError> {
    // Cloned because a reflexive association modifies the table it reads.
    let referenced = entities.of(target, association)?.clone();
    entities.of(holder, association)?;
    let table = &mut entities.tables[entities.index[&holder.entity_id]];
    let optional = holder.cardinality == Cardinality::ZeroOne;

    let columns = add_foreign_key(
        table,
        &referenced,
        target.role.as_deref(),
        optional,
        !is_many(&target.cardinality),
    )?;
    for mut column in attribute_columns(model, &association.attributes) {
        column.nullable |= optional;
        push_column(table, column)?;
    }
    Ok(columns)
}

/// Add the owner key to the primary key of each weak entity, owners first so
/// that chains of identifications carry the whole key.
pub(crate) fn identify(
    model: &Model,
    mut pending: Vec<&Association>,
    entities: &mut EntityTables,
) -> Result<(), TransformError> {
    let weak = |a: &Association| a.identification.as_ref().map(|i| i.weak_entity);

    while !pending.is_empty() {
        let ready = pending.iter().position(|association| {
            association
                .legs
                .iter()
                .filter(|leg| Some(leg.entity_id) != weak(association))
                .all(|owner| pending.iter().all(|a| weak(a) != Some(owner.entity_id)))
        });
        // Nothing is ready when identifications form a cycle.
        let Some(ready) = ready else {
            return Err(TransformError::InvalidIdentification(
                pending[0].name.clone(),
            ));
        };
        let association = pending.remove(ready);
        let Ok([left, right]) = binary(association) else {
            return Err(TransformError::InvalidIdentification(
                association.name.clone(),
            ));
        };
        let (dependent, owner) = if Some(left.entity_id) == weak(association) {
            (left, right)
        } else {
            (right, left)
        };
        if Some(dependent.entity_id) != weak(association)
            || dependent.entity_id == owner.entity_id
            || dependent.cardinality != Cardinality::OneOne
        {
            return Err(TransformError::InvalidIdentification(
                association.name.clone(),
            ));
        }
        let columns = migrate(model, association, dependent, owner, entities)?;
        entities.tables[entities.index[&dependent.entity_id]]
            .primary_key
            .extend(columns);
    }
    Ok(())
}

/// An association where a side has a maximum of 1 becomes a foreign key in the
/// table of that side.
pub(crate) fn foreign_key(
    model: &Model,
    association: &Association,
    entities: &mut EntityTables,
) -> Result<(), TransformError> {
    let [left, right] = binary(association)?;
    let (holder, target) = match (is_many(&left.cardinality), is_many(&right.cardinality)) {
        (false, true) => (left, right),
        (true, false) => (right, left),
        _ => one_to_one_sides(association, left, right)?,
    };
    migrate(model, association, holder, target, entities)?;
    Ok(())
}

/// The side asked for by `forced_pk_side`, else the mandatory side, else the
/// first one.
fn one_to_one_sides<'a>(
    association: &Association,
    left: &'a Leg,
    right: &'a Leg,
) -> Result<(&'a Leg, &'a Leg), TransformError> {
    let forced = |leg: &Leg| leg.forced_pk_side == Some(true);
    let mandatory = |leg: &Leg| leg.cardinality == Cardinality::OneOne;

    match (forced(left), forced(right)) {
        (true, true) => Err(TransformError::ConflictingForcedSide(
            association.name.clone(),
        )),
        (true, false) => Ok((left, right)),
        (false, true) => Ok((right, left)),
        (false, false) if mandatory(right) && !mandatory(left) => Ok((right, left)),
        (false, false) => Ok((left, right)),
    }
}
