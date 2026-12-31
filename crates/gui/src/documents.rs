//! The MLD and SQL views: derived from the model, never edited.

use std::{cell::RefCell, rc::Rc};

use neoloop_core::{DataType, IntegerWidth, Model};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use sqlgen::PostgreSql;
use transform::{Mld, Object, Table, TransformError};

use crate::controller::{Controller, type_name};
use crate::{ColumnView, Documents, MainWindow, TableView, View};

const STACKS: usize = 3;

const CODE_FONT: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "DejaVu Sans Mono"
};

/// The model cannot be transformed.
#[derive(Debug)]
struct Problem {
    message: String,
    object: Option<Object>,
}

fn transform(model: &Model) -> Result<Mld, Problem> {
    transform::to_mld(model).map_err(|error| Problem {
        message: explain(&error),
        object: transform::culprit(model, &error),
    })
}

fn explain(error: &TransformError) -> String {
    match error {
        TransformError::MissingIdentifier(entity) => {
            format!("L'entité « {entity} » n'a pas d'identifiant.")
        }
        TransformError::DuplicateTable(table) => {
            format!("Deux tables portent le nom « {table} ».")
        }
        TransformError::DuplicateColumn { table, column } => {
            format!("La table « {table} » aurait deux colonnes nommées « {column} ».")
        }
        TransformError::UnsupportedAssociation(name) => {
            format!("L'association « {name} » doit relier au moins deux entités.")
        }
        TransformError::InvalidIdentification(name) => {
            format!("L'association « {name} » ne peut pas identifier son entité faible.")
        }
        TransformError::ConflictingForcedSide(name) => {
            format!("Les deux côtés de l'association « {name} » demandent à porter la clé.")
        }
    }
}

fn table_view(table: &Table) -> TableView {
    let columns: Vec<ColumnView> = table
        .columns
        .iter()
        .map(|column| {
            let foreign = table
                .foreign_keys
                .iter()
                .any(|key| key.columns.contains(&column.name));
            // A copied counter holds the values, it does not generate them.
            let data_type = match column.data_type {
                DataType::Counter if foreign => &DataType::Integer(IntegerWidth::Bits32),
                ref other => other,
            };
            ColumnView {
                name: column.name.as_str().into(),
                type_name: type_name(data_type).into(),
                primary: table.primary_key.contains(&column.name),
                foreign,
            }
        })
        .collect();
    TableView {
        name: table.name.as_str().into(),
        columns: ModelRc::new(VecModel::from(columns)),
        alternate_keys: ModelRc::new(VecModel::from(
            table
                .alternate_keys
                .iter()
                .map(|key| format!("Unique : {}", key.join(", ")).into())
                .collect::<Vec<SharedString>>(),
        )),
    }
}

/// Deal the tables in turn, so that they read from left to right.
fn stacks(mld: &Mld) -> ModelRc<ModelRc<TableView>> {
    let stacks: Vec<ModelRc<TableView>> = (0..STACKS.min(mld.tables.len()))
        .map(|first| {
            let tables: Vec<TableView> = mld
                .tables
                .iter()
                .skip(first)
                .step_by(STACKS)
                .map(table_view)
                .collect();
            ModelRc::new(VecModel::from(tables))
        })
        .collect();
    ModelRc::new(VecModel::from(stacks))
}

/// Bring the view on screen up to date. Nothing is computed for the MCD.
pub(crate) fn refresh(window: &MainWindow, controller: &Controller) {
    let documents = window.global::<Documents>();
    if documents.get_view() == 0 {
        return;
    }
    let (mld, problem) = match transform(controller.model()) {
        Ok(mld) => (mld, String::new()),
        Err(problem) => (Mld { tables: Vec::new() }, problem.message),
    };
    let script = sqlgen::generate(&mld, &PostgreSql);
    documents.set_stacks(stacks(&mld));
    documents.set_script(script.into());
    documents.set_problem(problem.into());
}

pub(crate) fn connect(window: &MainWindow, state: &Rc<RefCell<(Controller, View)>>) {
    let documents = window.global::<Documents>();
    documents.set_code_font(CODE_FONT.into());

    let (weak, shared) = (window.as_weak(), state.clone());
    documents.on_show(move |view_index| {
        let Some(window) = weak.upgrade() else { return };
        let (ref mut controller, ref mut view) = *shared.borrow_mut();
        controller.commit_draft();
        let documents = window.global::<Documents>();
        documents.set_view(view_index);
        documents.set_notice(Default::default());
        view.refresh(&window, controller);
    });

    let (weak, shared) = (window.as_weak(), state.clone());
    documents.on_reveal_problem(move || {
        let Some(window) = weak.upgrade() else { return };
        let (ref mut controller, ref mut view) = *shared.borrow_mut();
        let model = controller.model();
        let Err(problem) = transform(model) else {
            return;
        };
        let rank = |found: Option<usize>| found.map_or(-1, |index| index as i32);
        let (entity, association) = match problem.object {
            Some(Object::Entity(id)) => (
                rank(model.entities.keys().position(|other| other == id)),
                -1,
            ),
            Some(Object::Association(id)) => (
                -1,
                rank(model.associations.keys().position(|other| other == id)),
            ),
            None => (-1, -1),
        };
        window.global::<Documents>().set_view(0);
        if association >= 0 {
            controller.select_association(association);
        } else {
            controller.select(entity);
        }
        view.refresh(&window, controller);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_identifier_is_explained_in_french_with_its_entity() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);

        let problem = transform(controller.model()).expect_err("refused");

        assert_eq!(
            problem.message,
            "L'entité « Entité 1 » n'a pas d'identifiant."
        );
        assert!(matches!(problem.object, Some(Object::Entity(_))));
    }

    #[test]
    fn a_table_shows_its_keys() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.add_attribute();
        controller.add_attribute();
        let mld = transform(controller.model()).expect("valid model");

        let columns = table_view(&mld.tables[0]).columns;

        let columns: Vec<_> = slint::Model::iter(&columns).collect();
        assert!(columns[0].primary && !columns[0].foreign);
        assert_eq!(columns[0].type_name, "Compteur");
        assert!(!columns[1].primary);
    }

    #[test]
    fn a_table_shows_its_alternate_keys() {
        let mut controller = Controller::default();
        for _ in 0..3 {
            controller.create_entity(0.0, 0.0);
            controller.add_attribute();
        }
        controller.pick(0, false);
        controller.pick(1, false);
        controller.add_leg(0);
        controller.pick(2, false);
        controller.set_cardinality(0, 1);
        controller.set_cardinality(1, 1);
        let mld = transform(controller.model()).expect("valid model");

        let keys = table_view(&mld.tables[3]).alternate_keys;

        let keys: Vec<_> = slint::Model::iter(&keys).collect();
        assert_eq!(keys, ["Unique : attribut_2"]);
    }
}
