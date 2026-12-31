//! Versioned JSON file format, described in `docs/adr/0001-json-file-format.md`.

use std::{collections::HashSet, fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::Model;

/// Version written to, and accepted from, model files.
pub const FORMAT_VERSION: u64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    #[error("cannot access the model file: {0}")]
    Io(#[from] io::Error),
    #[error("malformed model file: {0}")]
    Malformed(#[from] serde_json::Error),
    #[error("unsupported file format version {0}")]
    UnsupportedVersion(u64),
    #[error("{0} refers to an object that does not exist")]
    DanglingReference(&'static str),
    #[error("an attribute is listed more than once")]
    SharedAttribute,
}

/// Read on its own first, so that a newer file is reported as such rather
/// than as malformed.
#[derive(Deserialize)]
struct Header {
    version: u64,
}

#[derive(Serialize)]
struct Document<'a> {
    version: u64,
    model: &'a Model,
}

#[derive(Deserialize)]
struct OwnedDocument {
    model: Model,
}

impl Model {
    /// Serialize the model to the versioned JSON format. The output only
    /// depends on the model, including its history of insertions and removals.
    pub fn to_json(&self) -> Result<String, PersistenceError> {
        self.check_references()?;
        let mut json = serde_json::to_string_pretty(&Document {
            version: FORMAT_VERSION,
            model: self,
        })?;
        json.push('\n');
        Ok(json)
    }

    pub fn from_json(json: &str) -> Result<Self, PersistenceError> {
        let Header { version } = serde_json::from_str(json)?;
        if version != FORMAT_VERSION {
            return Err(PersistenceError::UnsupportedVersion(version));
        }
        let OwnedDocument { model } = serde_json::from_str(json)?;
        model.check_references()?;
        Ok(model)
    }

    /// Write the model to `path`, replacing any existing file.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PersistenceError> {
        Ok(fs::write(path, self.to_json()?)?)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, PersistenceError> {
        Self::from_json(&fs::read_to_string(path)?)
    }

    fn check_references(&self) -> Result<(), PersistenceError> {
        let dangling = |what| Err(PersistenceError::DanglingReference(what));

        for entity in self.entities.values() {
            if !entity
                .attributes
                .iter()
                .all(|id| self.attributes.contains_key(*id))
            {
                return dangling("an entity attribute");
            }
        }
        for association in self.associations.values() {
            if !association
                .attributes
                .iter()
                .all(|id| self.attributes.contains_key(*id))
            {
                return dangling("an association attribute");
            }
            if !association
                .legs
                .iter()
                .all(|leg| self.entities.contains_key(leg.entity_id))
            {
                return dangling("an association leg");
            }
            if let Some(identification) = &association.identification
                && !association
                    .legs
                    .iter()
                    .any(|leg| leg.entity_id == identification.weak_entity)
            {
                return dangling("a weak entity");
            }
        }

        // Removing an owner removes its attributes, so each has only one.
        let mut listed = HashSet::new();
        let entities = self.entities.values().flat_map(|e| &e.attributes);
        let associations = self.associations.values().flat_map(|a| &a.attributes);
        if !entities.chain(associations).all(|id| listed.insert(*id)) {
            return Err(PersistenceError::SharedAttribute);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Association, Attribute, Cardinality, DataType, Identification, IntegerWidth, Leg,
        TextProperties,
    };

    fn model_with_leg_to_removed_entity() -> Model {
        let mut model = Model::new();
        let entity = model.add_entity("Gone");
        model.remove_entity(entity);
        model.add_association(Association {
            name: "Broken".into(),
            logic_name: "broken".into(),
            attributes: vec![],
            legs: vec![Leg {
                entity_id: entity,
                cardinality: Cardinality::ZeroOne,
                role: None,
                forced_pk_side: None,
            }],
            comment: String::new(),
            position: Default::default(),
            identification: None,
        });
        model
    }

    #[test]
    fn saved_json_carries_the_version_and_is_deterministic() {
        let mut model = Model::new();
        model.add_entity("Customer");

        let json = model.to_json().expect("valid model");
        assert!(json.starts_with("{\n  \"version\": 1,"));
        assert!(json.ends_with("}\n"));

        let loaded = Model::from_json(&json).expect("loadable");
        assert_eq!(loaded.to_json().expect("valid model"), json);
    }

    #[test]
    fn unknown_version_is_rejected_whatever_the_content() {
        let result = Model::from_json(r#"{"version": 2, "other": []}"#);
        assert!(matches!(
            result,
            Err(PersistenceError::UnsupportedVersion(2))
        ));
    }

    #[test]
    fn malformed_files_are_rejected() {
        for json in ["", "not json", "{}", r#"{"version": 1}"#] {
            assert!(matches!(
                Model::from_json(json),
                Err(PersistenceError::Malformed(_))
            ));
        }
    }

    #[test]
    fn dangling_references_are_rejected_on_save_and_load() {
        let model = model_with_leg_to_removed_entity();
        assert!(matches!(
            model.to_json(),
            Err(PersistenceError::DanglingReference(_))
        ));

        let json = serde_json::to_string(&Document {
            version: FORMAT_VERSION,
            model: &model,
        })
        .expect("serializable");
        assert!(matches!(
            Model::from_json(&json),
            Err(PersistenceError::DanglingReference(_))
        ));
    }

    #[test]
    fn an_attribute_with_two_owners_is_rejected() {
        let mut model = Model::new();
        let entity = model.add_entity("Owner");
        let other = model.add_entity("Other");
        let id = model
            .add_attribute(entity, attribute(DataType::Counter))
            .expect("entity exists");
        model.entities[other].attributes.push(id);

        assert!(matches!(
            model.to_json(),
            Err(PersistenceError::SharedAttribute)
        ));
    }

    #[test]
    fn missing_file_is_an_io_error() {
        let result = Model::load("does-not-exist.json");
        assert!(matches!(result, Err(PersistenceError::Io(_))));
    }

    fn attribute(data_type: DataType) -> Attribute {
        Attribute {
            conceptual_name: "Référence".into(),
            logic_name: "reference".into(),
            data_type,
            is_nullable: true,
            is_unique: true,
            is_identifier: true,
            complement: "complement".into(),
            comment: "line one\nline \"two\"".into(),
        }
    }

    /// A model using every data type and optional field, with removed
    /// objects leaving holes in the three collections.
    fn rich_model() -> Model {
        let mut model = Model::new();
        let removed = model.add_entity("Removed");
        let order = model.add_entity("Order");
        let line = model.add_entity("Line");
        model.remove_entity(removed);

        let text = || TextProperties {
            length: Some(255),
            collation: Some("fr_FR".into()),
        };
        let data_types = [
            DataType::Variable(text()),
            DataType::Fixed(text()),
            DataType::LongText,
            DataType::Integer(IntegerWidth::Bits8),
            DataType::Integer(IntegerWidth::Bits16),
            DataType::Integer(IntegerWidth::Bits32),
            DataType::Integer(IntegerWidth::Bits64),
            DataType::Decimal {
                precision: 15,
                scale: 2,
            },
            DataType::Real,
            DataType::Monetary,
            DataType::Counter,
            DataType::Boolean,
            DataType::Date,
            DataType::Time,
            DataType::DateTime,
            DataType::Array(Box::new(DataType::Array(Box::new(DataType::Date)))),
            DataType::JSON,
            DataType::Geometry,
            DataType::Geography,
            DataType::Free("tsvector".into()),
        ];
        for data_type in data_types {
            model.add_attribute(order, attribute(data_type));
        }
        let dropped = model.entities[order].attributes[0];
        model.remove_attribute(dropped);

        let quantity = model.attributes.insert(attribute(DataType::Counter));
        let leg = |entity_id, cardinality| Leg {
            entity_id,
            cardinality,
            role: Some("role".into()),
            forced_pk_side: Some(true),
        };
        let association = || Association {
            name: "Contains".into(),
            logic_name: "contains".into(),
            attributes: vec![quantity],
            legs: vec![
                leg(order, Cardinality::ZeroOne),
                leg(line, Cardinality::OneOne),
                leg(order, Cardinality::ZeroMany),
                leg(line, Cardinality::OneMany),
            ],
            comment: "comment".into(),
            position: Default::default(),
            identification: Some(Identification { weak_entity: line }),
        };
        let mut without_attributes = association();
        without_attributes.attributes.clear();
        let removed = model.add_association(without_attributes);
        model.add_association(association());
        model.remove_association(removed);
        model
    }

    #[test]
    fn save_then_load_gives_an_equal_model() {
        let path = std::env::temp_dir().join(format!("neoloop-{}.json", std::process::id()));
        for model in [Model::new(), rich_model()] {
            model.save(&path).expect("saved");
            let loaded = Model::load(&path).expect("loaded");
            assert_eq!(loaded, model);
        }
        fs::remove_file(&path).expect("temporary file removed");
    }

    #[test]
    fn a_loaded_model_allocates_the_same_ids_as_the_original() {
        let mut original = rich_model();
        let mut loaded =
            Model::from_json(&original.to_json().expect("valid model")).expect("loadable");

        assert_eq!(loaded.add_entity("New"), original.add_entity("New"));
        assert_eq!(loaded, original);
    }

    #[test]
    fn models_differing_by_one_field_are_not_equal() {
        let mut changed = rich_model();
        let id = changed.entities.keys().next().expect("has entities");
        changed.rename_entity(id, "Other");

        assert_ne!(changed, rich_model());
    }

    #[test]
    fn positions_are_saved_and_files_without_them_still_load() {
        let mut model = Model::new();
        let id = model.add_entity("Client");
        model.entities[id].position = crate::Position { x: 40, y: 80 };
        let json = model.to_json().expect("valid model");
        assert_eq!(Model::from_json(&json).expect("loadable"), model);

        let mut old: serde_json::Value = serde_json::from_str(&json).expect("json");
        for slot in old["model"]["entities"].as_array_mut().expect("slots") {
            if let Some(entity) = slot["value"].as_object_mut() {
                entity.remove("position");
            }
        }
        let loaded = Model::from_json(&old.to_string()).expect("loadable");
        assert_eq!(loaded.entities[id].position, Default::default());
    }
}
