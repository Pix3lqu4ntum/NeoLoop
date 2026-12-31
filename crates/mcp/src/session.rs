//! The model being edited and the files it comes from. Every change goes
//! through [`Editor`], so that the Merise rules apply.

use std::{fs, path::PathBuf};

use layout::{AutoLayout, GRID};
use neoloop_core::{
    AddAssociation, AddAssociationAttribute, AddAttribute, AddEntity, Association, AssociationId,
    AttributeId, Command, CommandError, Editor, EntityId, Identification, Leg, Model, Position,
    RemoveAssociation, RemoveAttribute, RemoveEntity, RenameAssociation, RenameEntity,
    UpdateAttribute,
};
use serde_json::{Value, json};
use sqlgen::PostgreSql;
use transform::{Mld, to_mld};

use crate::{
    files::{Files, MODEL_EXTENSION, SQL_EXTENSION, resolve},
    input::{
        AddAttributeTo, CreateAssociation, CreateEntity, Delete, ExportSql, Kind, New, Open,
        Rename, Save,
    },
    view,
};

/// Spacing of the places given to new objects, wider than a card.
const COLUMN: i32 = 360;
const ROW: i32 = 320;
const COLUMNS: i32 = 4;

#[derive(Default)]
pub struct Session {
    editor: Editor,
    /// Where `save_model` writes without a path.
    path: Option<PathBuf>,
    saved_revision: u64,
    files: Files,
}

/// Names are compared as `core` does: without case or surrounding spaces.
fn same_name(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// The only object of that name. A file may hold several, unlike a model built
/// with commands.
fn only<I>(what: &str, name: &str, mut found: impl Iterator<Item = I>) -> Result<I, String> {
    let first = found
        .next()
        .ok_or_else(|| format!("there is no {what} named `{name}`"))?;
    match found.next() {
        None => Ok(first),
        Some(_) => Err(format!("several {what}s are named `{name}`")),
    }
}

fn entity(model: &Model, name: &str) -> Result<EntityId, String> {
    let found = model.entities.iter();
    only(
        "entity",
        name,
        found
            .filter(|(_, e)| same_name(&e.name, name))
            .map(|(id, _)| id),
    )
}

fn association(model: &Model, name: &str) -> Result<AssociationId, String> {
    let found = model.associations.iter();
    only(
        "association",
        name,
        found
            .filter(|(_, a)| same_name(&a.name, name))
            .map(|(id, _)| id),
    )
}

fn attribute(model: &Model, name: &str) -> Result<AttributeId, String> {
    let found = model.attributes.iter();
    only(
        "attribute",
        name,
        found
            .filter(|(_, a)| same_name(&a.conceptual_name, name))
            .map(|(id, _)| id),
    )
}

fn occupied(model: &Model, position: Position) -> bool {
    let near =
        |other: Position| other.x.abs_diff(position.x) < 200 && other.y.abs_diff(position.y) < 80;
    model.entities.values().any(|e| near(e.position))
        || model.associations.values().any(|a| near(a.position))
}

/// The first free place of a grid read row by row.
fn free_place(model: &Model) -> Position {
    (0..)
        .map(|rank| Position {
            x: GRID as i32 + (rank % COLUMNS) * COLUMN,
            y: GRID as i32 + (rank / COLUMNS) * ROW,
        })
        .find(|&position| !occupied(model, position))
        .expect("the grid is larger than any model")
}

/// Between the linked entities, or below if that place is taken.
fn between(model: &Model, legs: &[Leg]) -> Position {
    let positions: Vec<Position> = legs
        .iter()
        .filter_map(|leg| model.entities.get(leg.entity_id))
        .map(|entity| entity.position)
        .collect();
    let count = positions.len().max(1) as i64;
    let mean = |axis: fn(&Position) -> i32| {
        let mean = positions.iter().map(|p| i64::from(axis(p))).sum::<i64>() / count;
        // Cards stand on the grid.
        let step = i64::from(GRID as i32);
        (mean.div_euclid(step) * step) as i32
    };
    let mut position = Position {
        x: mean(|p| p.x),
        y: mean(|p| p.y),
    };
    while occupied(model, position) {
        position.y = position.y.saturating_add(ROW / 2);
    }
    position
}

impl Session {
    fn run<C: Command + 'static>(&mut self, doing: &str, command: C) -> Result<C::Output, String> {
        self.editor
            .execute(command)
            .map_err(|error: CommandError| format!("cannot {doing}: {error}"))
    }

    /// Run several commands as one: nothing stays if one is refused.
    fn atomically<T>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let before = self.editor.revision();
        let result = change(self);
        if result.is_err() {
            while self.editor.revision() != before && self.editor.undo() {}
        }
        result
    }

    fn unsaved(&self) -> bool {
        self.editor.revision() != self.saved_revision
    }

    fn replace(&mut self, model: Model, path: Option<PathBuf>) {
        self.editor = Editor::new(model);
        self.saved_revision = 0;
        self.path = path;
    }

    fn check_discard(&self, discard: bool) -> Result<(), String> {
        if self.unsaved() && !discard {
            return Err(
                "the current model has unsaved changes: save it, or set `discard_unsaved`".into(),
            );
        }
        Ok(())
    }

    pub fn new_model(&mut self, args: New) -> Result<String, String> {
        self.check_discard(args.discard_unsaved)?;
        self.replace(Model::new(), None);
        Ok("started an empty model".into())
    }

    pub fn open_model(&mut self, args: Open) -> Result<String, String> {
        self.check_discard(args.discard_unsaved)?;
        let target = resolve(&args.path, MODEL_EXTENSION)?;
        let cannot = |error: String| format!("cannot open `{}`: {error}", args.path);
        let content = fs::read_to_string(&target).map_err(|e| cannot(e.to_string()))?;
        let model = Model::from_json(&content).map_err(|e| cannot(e.to_string()))?;
        let summary = format!(
            "opened `{}`: {} entities, {} associations",
            args.path,
            model.entities.len(),
            model.associations.len()
        );
        self.files.remember(target.clone(), content.into_bytes());
        self.replace(model, Some(target));
        Ok(summary)
    }

    pub fn save_model(&mut self, args: Save) -> Result<String, String> {
        let target = match &args.path {
            Some(path) => resolve(path, MODEL_EXTENSION)?,
            None => self
                .path
                .clone()
                .ok_or("the model has no file yet: give a `path`")?,
        };
        let json = self
            .editor
            .model()
            .to_json()
            .map_err(|error| format!("cannot save: {error}"))?;
        self.files.write(&target, json.as_bytes())?;
        let message = format!("saved to `{}`", target.display());
        self.path = Some(target);
        self.saved_revision = self.editor.revision();
        Ok(message)
    }

    pub fn get_model(&self) -> Result<String, String> {
        let mut value = view::model(self.editor.model());
        value["file"] = json!(self.path.as_ref().map(|p| p.display().to_string()));
        value["unsaved_changes"] = Value::Bool(self.unsaved());
        Ok(value.to_string())
    }

    pub fn create_entity(&mut self, args: CreateEntity) -> Result<String, String> {
        let place = free_place(self.editor.model());
        let position = Position {
            x: args.x.unwrap_or(place.x),
            y: args.y.unwrap_or(place.y),
        };
        let name = args.name;
        self.atomically(|session| {
            let id = session.run(
                &format!("create entity `{name}`"),
                AddEntity::at(name.clone(), position),
            )?;
            for input in args.attributes {
                let attribute = input.into_attribute()?;
                let doing = format!("add attribute `{}`", attribute.conceptual_name);
                session.run(&doing, AddAttribute::new(id, attribute))?;
            }
            Ok(format!("created entity `{name}`"))
        })
    }

    pub fn add_attribute(&mut self, args: AddAttributeTo) -> Result<String, String> {
        let model = self.editor.model();
        let owner = &args.owner;
        let kind = match args.owner_kind {
            Some(Kind::Attribute) => return Err("an attribute cannot own another".into()),
            Some(kind) => kind,
            None => match (entity(model, owner), association(model, owner)) {
                (Ok(_), Ok(_)) => {
                    return Err(format!(
                        "an entity and an association are named `{owner}`: give `owner_kind`"
                    ));
                }
                (Ok(_), Err(_)) => Kind::Entity,
                (Err(_), Ok(_)) => Kind::Association,
                (Err(_), Err(_)) => {
                    return Err(format!("there is no entity or association named `{owner}`"));
                }
            },
        };
        let attribute = args.attribute.into_attribute()?;
        let name = attribute.conceptual_name.clone();
        let doing = format!("add attribute `{name}` to `{owner}`");
        match kind {
            Kind::Association => {
                let id = association(model, owner)?;
                self.run(&doing, AddAssociationAttribute::new(id, attribute))?;
            }
            _ => {
                let id = entity(model, owner)?;
                self.run(&doing, AddAttribute::new(id, attribute))?;
            }
        }
        Ok(format!("added attribute `{name}` to `{owner}`"))
    }

    pub fn add_association(&mut self, args: CreateAssociation) -> Result<String, String> {
        let model = self.editor.model();
        let legs = args
            .legs
            .into_iter()
            .map(|leg| {
                Ok(Leg {
                    entity_id: entity(model, &leg.entity)?,
                    cardinality: leg.cardinality.into(),
                    role: leg
                        .role
                        .map(|role| role.trim().to_owned())
                        .filter(|role| !role.is_empty()),
                    forced_pk_side: None,
                    cif_target: false,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let identification = args
            .identifies
            .map(|name| entity(model, &name))
            .transpose()?
            .map(|weak_entity| Identification { weak_entity });
        let name = args.name;
        let association = Association {
            position: between(model, &legs),
            name: name.clone(),
            logic_name: String::new(),
            attributes: Vec::new(),
            legs,
            comment: String::new(),
            cif_positions: Vec::new(),
            identification,
        };
        self.atomically(|session| {
            let id = session.run(
                &format!("create association `{name}`"),
                AddAssociation::new(association),
            )?;
            for input in args.attributes {
                let attribute = input.into_attribute()?;
                let doing = format!("add attribute `{}`", attribute.conceptual_name);
                session.run(&doing, AddAssociationAttribute::new(id, attribute))?;
            }
            Ok(format!("created association `{name}`"))
        })
    }

    pub fn rename(&mut self, args: Rename) -> Result<String, String> {
        let model = self.editor.model();
        let Rename {
            kind,
            name,
            new_name,
        } = args;
        let doing = format!("rename `{name}` to `{new_name}`");
        match kind {
            Kind::Entity => {
                let id = entity(model, &name)?;
                self.run(&doing, RenameEntity::new(id, new_name.clone()))?;
            }
            Kind::Association => {
                let id = association(model, &name)?;
                self.run(&doing, RenameAssociation::new(id, new_name.clone()))?;
            }
            Kind::Attribute => {
                let id = attribute(model, &name)?;
                let mut renamed = model.attributes[id].clone();
                renamed.conceptual_name.clone_from(&new_name);
                self.run(&doing, UpdateAttribute::new(id, renamed))?;
            }
        }
        Ok(format!("renamed `{name}` to `{new_name}`"))
    }

    pub fn delete(&mut self, args: Delete) -> Result<String, String> {
        let model = self.editor.model();
        let Delete { kind, name } = args;
        let doing = format!("delete `{name}`");
        match kind {
            Kind::Entity => {
                let id = entity(model, &name)?;
                let linked: Vec<String> = model
                    .associations
                    .values()
                    .filter(|a| a.legs.iter().any(|leg| leg.entity_id == id))
                    .map(|a| format!("`{}`", a.name))
                    .collect();
                self.run(&doing, RemoveEntity::new(id))?;
                if !linked.is_empty() {
                    return Ok(format!(
                        "deleted entity `{name}` and the associations linked to it: {}",
                        linked.join(", ")
                    ));
                }
            }
            Kind::Association => {
                let id = association(model, &name)?;
                self.run(&doing, RemoveAssociation::new(id))?;
            }
            Kind::Attribute => {
                let id = attribute(model, &name)?;
                self.run(&doing, RemoveAttribute::new(id))?;
            }
        }
        Ok(format!("deleted `{name}`"))
    }

    pub fn auto_layout(&mut self) -> Result<String, String> {
        let command = AutoLayout::new(self.editor.model());
        // An unchanged diagram must not count as an unsaved change.
        if command.is_noop(self.editor.model()) {
            return Ok("the diagram is already laid out".into());
        }
        self.run("lay the diagram out", command)?;
        Ok("laid the diagram out".into())
    }

    fn mld(&self) -> Result<Mld, String> {
        to_mld(self.editor.model()).map_err(|error| format!("cannot build the MLD: {error}"))
    }

    pub fn generate_mld(&self) -> Result<String, String> {
        Ok(view::mld(&self.mld()?).to_string())
    }

    pub fn export_sql(&mut self, args: ExportSql) -> Result<String, String> {
        let script = sqlgen::generate(&self.mld()?, &PostgreSql);
        if let Some(path) = args.path {
            let target = resolve(&path, SQL_EXTENSION)?;
            self.files.write(&target, script.as_bytes())?;
        }
        Ok(script)
    }
}
