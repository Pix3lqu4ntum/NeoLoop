//! What the tools return: the model and the logical model, by name.

use neoloop_core::{AttributeId, Cardinality, DataType, IntegerWidth, Model, Warning};
use serde_json::{Map, Value, json};
use transform::Mld;

fn data_type(data_type: &DataType) -> Map<String, Value> {
    let value = match data_type {
        DataType::Variable(text) => json!({"type": "variable", "length": text.length}),
        DataType::Fixed(text) => json!({"type": "fixed", "length": text.length}),
        DataType::LongText => json!({"type": "long_text"}),
        DataType::Integer(width) => {
            let bits = match width {
                IntegerWidth::Bits8 => 8,
                IntegerWidth::Bits16 => 16,
                IntegerWidth::Bits32 => 32,
                IntegerWidth::Bits64 => 64,
            };
            json!({"type": "integer", "bits": bits})
        }
        DataType::Decimal { precision, scale } => {
            json!({"type": "decimal", "precision": precision, "scale": scale})
        }
        DataType::Real => json!({"type": "real"}),
        DataType::Monetary => json!({"type": "monetary"}),
        DataType::Counter => json!({"type": "counter"}),
        DataType::Boolean => json!({"type": "boolean"}),
        DataType::Date => json!({"type": "date"}),
        DataType::Time => json!({"type": "time"}),
        DataType::DateTime => json!({"type": "datetime"}),
        DataType::Array(item) => json!({"type": "array", "of": self::data_type(item)}),
        DataType::JSON => json!({"type": "json"}),
        DataType::Geometry => json!({"type": "geometry"}),
        DataType::Geography => json!({"type": "geography"}),
        DataType::Free(sql) => json!({"type": "free", "sql": sql}),
    };
    let Value::Object(map) = value else {
        unreachable!("every type is described by an object");
    };
    map
}

fn attributes(model: &Model, ids: &[AttributeId]) -> Vec<Value> {
    ids.iter()
        .filter_map(|&id| model.attributes.get(id))
        .map(|attribute| {
            let mut view = data_type(&attribute.data_type);
            view.insert("name".into(), json!(attribute.conceptual_name));
            view.insert("identifier".into(), json!(attribute.is_identifier));
            view.insert("nullable".into(), json!(attribute.is_nullable));
            view.insert("unique".into(), json!(attribute.is_unique));
            Value::Object(view)
        })
        .collect()
}

fn warning(warning: Warning) -> &'static str {
    match warning {
        Warning::MissingIdentifier => "the entity has no identifier",
        Warning::NoAssociation => "the entity takes part in no association",
        Warning::MissingRole => "an entity linked several times should name the role of each leg",
        Warning::DuplicateRole => "the legs of one entity should have different roles",
        Warning::MaxOneLeg => {
            "a 0,1 or 1,1 leg among three or more: the association should be decomposed"
        }
        Warning::RedundantCif => {
            "a CIF is redundant: a 0,1 or 1,1 leg already determines its target"
        }
        Warning::MisplacedAttributes => {
            "with a 0,1 or 1,1 leg, the attributes belong to that entity"
        }
    }
}

fn cardinality(cardinality: Cardinality) -> &'static str {
    match cardinality {
        Cardinality::ZeroOne => "0,1",
        Cardinality::OneOne => "1,1",
        Cardinality::ZeroMany => "0,n",
        Cardinality::OneMany => "1,n",
    }
}

pub fn model(model: &Model) -> Value {
    let name = |id| model.entities.get(id).map(|entity| entity.name.as_str());
    let entities: Vec<Value> = model
        .entities
        .iter()
        .map(|(id, entity)| {
            json!({
                "name": entity.name,
                "x": entity.position.x,
                "y": entity.position.y,
                "attributes": attributes(model, &entity.attributes),
                "warnings": model.entity_warnings(id).into_iter().map(warning).collect::<Vec<_>>(),
            })
        })
        .collect();
    let associations: Vec<Value> = model
        .associations
        .iter()
        .map(|(id, association)| {
            let legs: Vec<Value> = association
                .legs
                .iter()
                .map(|leg| {
                    json!({
                        "entity": name(leg.entity_id),
                        "cardinality": cardinality(leg.cardinality),
                        "role": leg.role,
                        // The other legs determine this one (CIF).
                        "cif_target": leg.cif_target,
                    })
                })
                .collect();
            json!({
                "name": association.name,
                "x": association.position.x,
                "y": association.position.y,
                "legs": legs,
                "identifies": association.identification.as_ref().and_then(|i| name(i.weak_entity)),
                "attributes": attributes(model, &association.attributes),
                "warnings": model.association_warnings(id).into_iter().map(warning).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"entities": entities, "associations": associations})
}

pub fn mld(mld: &Mld) -> Value {
    let tables: Vec<Value> = mld
        .tables
        .iter()
        .map(|table| {
            let columns: Vec<Value> = table
                .columns
                .iter()
                .map(|column| {
                    let mut view = data_type(&column.data_type);
                    view.insert("name".into(), json!(column.name));
                    view.insert("nullable".into(), json!(column.nullable));
                    view.insert("unique".into(), json!(column.unique));
                    Value::Object(view)
                })
                .collect();
            let foreign_keys: Vec<Value> = table
                .foreign_keys
                .iter()
                .map(|key| {
                    json!({
                        "columns": key.columns,
                        "table": key.table,
                        "references": key.references,
                        "unique": key.unique,
                    })
                })
                .collect();
            json!({
                "name": table.name,
                "columns": columns,
                "primary_key": table.primary_key,
                "alternate_keys": table.alternate_keys,
                "foreign_keys": foreign_keys,
            })
        })
        .collect();
    json!({"tables": tables})
}
