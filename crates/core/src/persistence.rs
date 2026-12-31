//! Versioned JSON file format, described in `docs/adr/0001-json-file-format.md`.

use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::Model;

/// The latest version of model files. A file is written with the lowest version
/// that holds its model, so that older releases open what they understand.
pub const FORMAT_VERSION: u64 = 2;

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
    #[error("a CIF belongs to an association of three legs or more")]
    BinaryCif,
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
            version: self.format_version(),
            model: self,
        })?;
        json.push('\n');
        Ok(json)
    }

    pub fn from_json(json: &str) -> Result<Self, PersistenceError> {
        let Header { version } = serde_json::from_str(json)?;
        if !(1..=FORMAT_VERSION).contains(&version) {
            return Err(PersistenceError::UnsupportedVersion(version));
        }
        let OwnedDocument { mut model } = serde_json::from_str(json)?;
        model.check_references()?;
        for association in model.associations.values_mut() {
            association.trim_cif_positions();
        }
        Ok(model)
    }

    /// Write the model to `path`, replacing any existing file. The previous
    /// content is kept if the writing fails.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), PersistenceError> {
        Ok(replace_file(path.as_ref(), self.to_json()?.as_bytes())?)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, PersistenceError> {
        Self::from_json(&fs::read_to_string(path)?)
    }

    /// Version 2 adds CIF, which version 1 readers would drop without a word.
    fn format_version(&self) -> u64 {
        let mut legs = self.associations.values().flat_map(|a| &a.legs);
        if legs.any(|leg| leg.cif_target) { 2 } else { 1 }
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
            if association.legs.len() < 3 && association.cif_targets().next().is_some() {
                return Err(PersistenceError::BinaryCif);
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

/// What became of a file since it was last read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Unchanged,
    Changed,
    Deleted,
}

/// Compare the file with the content it then had, to tell whether writing it
/// would discard what something else did.
pub fn file_state(path: &Path, seen: &[u8]) -> io::Result<FileState> {
    match fs::read(path) {
        Ok(content) if content == seen => Ok(FileState::Unchanged),
        Ok(_) => Ok(FileState::Changed),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(FileState::Deleted),
        Err(error) => Err(error),
    }
}

/// Write a temporary file next to the target, then rename it over the target,
/// so that a failure keeps the previous content.
pub fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    // A link must keep pointing to the file being written.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let permissions = match fs::metadata(&target) {
        Ok(metadata) if metadata.permissions().readonly() => {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(metadata) => Some(metadata.permissions()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };

    static COUNT: AtomicU32 = AtomicU32::new(0);
    let temporary = target.with_file_name(format!(
        ".neoloop-{}-{}.tmp",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    // Never overwrite a file that is already there.
    let mut file = fs::File::create_new(&temporary)?;
    let written = file
        .write_all(content)
        .and_then(|()| permissions.map_or(Ok(()), |p| file.set_permissions(p)))
        .and_then(|()| file.sync_all());
    drop(file);
    let renamed = written.and_then(|()| fs::rename(&temporary, &target));
    if renamed.is_err() {
        // Reporting the first error matters more than a leftover file.
        let _ = fs::remove_file(&temporary);
    }
    renamed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Association, Attribute, Cardinality, DataType, Identification, IntegerWidth, Leg, Position,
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
                cif_target: false,
            }],
            comment: String::new(),
            position: Default::default(),
            cif_positions: Vec::new(),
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
        let result = Model::from_json(r#"{"version": 3, "other": []}"#);
        assert!(matches!(
            result,
            Err(PersistenceError::UnsupportedVersion(3))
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
            cif_target: false,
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
            cif_positions: Vec::new(),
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

    #[test]
    fn saving_replaces_the_file_and_leaves_no_temporary_one() {
        let directory = std::env::temp_dir().join(format!("neoloop-save-{}", std::process::id()));
        fs::create_dir(&directory).expect("a new temporary directory");
        let path = directory.join("a.neoloop.json");
        let mut model = Model::new();
        model.save(&path).expect("created");
        model.add_entity("Customer");
        model.save(&path).expect("replaced");

        let loaded = Model::load(&path).expect("loadable");
        let files = fs::read_dir(&directory).expect("readable").count();
        fs::remove_dir_all(&directory).expect("removable");
        assert_eq!(loaded.entities.len(), 1);
        assert_eq!(files, 1);
    }

    #[test]
    fn a_failed_save_keeps_the_previous_file() {
        let directory = std::env::temp_dir().join(format!("neoloop-kept-{}", std::process::id()));
        fs::create_dir(&directory).expect("a new temporary directory");
        let path = directory.join("a.neoloop.json");
        fs::write(&path, "previous").expect("written");

        let result = model_with_leg_to_removed_entity().save(&path);

        let content = fs::read_to_string(&path).expect("readable");
        fs::remove_dir_all(&directory).expect("removable");
        assert!(result.is_err());
        assert_eq!(content, "previous");
    }

    /// Three entities linked by one association, with a CIF on its first leg.
    fn model_with_cif() -> Model {
        let mut model = Model::new();
        let legs = ["A", "B", "C"]
            .map(|name| Leg {
                entity_id: model.add_entity(name),
                cardinality: Cardinality::ZeroMany,
                role: None,
                forced_pk_side: None,
                cif_target: name == "A",
            })
            .into();
        model.add_association(Association {
            name: "Teaches".into(),
            logic_name: String::new(),
            attributes: vec![],
            legs,
            comment: String::new(),
            position: Default::default(),
            cif_positions: vec![Some(Position { x: 3, y: 4 })],
            identification: None,
        });
        model
    }

    #[test]
    fn a_cif_makes_a_version_2_file() {
        let model = model_with_cif();

        let json = model.to_json().expect("valid model");

        assert!(json.starts_with("{\n  \"version\": 2,"));
        assert_eq!(Model::from_json(&json).expect("loads"), model);
    }

    #[test]
    fn a_model_without_cif_stays_a_version_1_file() {
        let mut model = model_with_cif();
        let association = model.associations.values_mut().next().expect("one");
        association.legs[0].cif_target = false;
        association.cif_positions.clear();

        let json = model.to_json().expect("valid model");

        assert!(json.starts_with("{\n  \"version\": 1,"));
        assert!(!json.contains("cif_"), "{json}");
        let saved_again = Model::from_json(&json).and_then(|m| m.to_json());
        assert_eq!(saved_again.expect("loads"), json);
    }

    #[test]
    fn a_cif_on_two_legs_is_rejected() {
        let mut model = model_with_cif();
        let json = model.to_json().expect("valid model");
        model
            .associations
            .values_mut()
            .next()
            .expect("one")
            .legs
            .pop();

        assert!(matches!(model.to_json(), Err(PersistenceError::BinaryCif)));
        let newer = json.replace("\"version\": 2", "\"version\": 3");
        assert!(matches!(
            Model::from_json(&newer),
            Err(PersistenceError::UnsupportedVersion(3))
        ));
    }
}
