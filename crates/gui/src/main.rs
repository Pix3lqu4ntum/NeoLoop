mod controller;

use std::{cell::RefCell, rc::Rc};

use controller::{Controller, EntityData};
use slint::{Model, ModelRc, VecModel};

slint::include_modules!();

fn entity_view(entity: &EntityData) -> EntityView {
    let attributes: Vec<AttributeView> = entity
        .attributes
        .iter()
        .map(|attribute| AttributeView {
            name: attribute.name.as_str().into(),
            type_name: attribute.type_name.as_str().into(),
            identifier: attribute.identifier,
        })
        .collect();
    EntityView {
        name: entity.name.as_str().into(),
        x: entity.position.x as f32,
        y: entity.position.y as f32,
        attributes: ModelRc::new(VecModel::from(attributes)),
    }
}

/// What the window currently shows. Rows are updated in place, because
/// replacing the list would destroy the card being pressed.
#[derive(Default)]
struct View {
    rows: Rc<VecModel<EntityView>>,
    shown: Vec<EntityData>,
}

impl View {
    fn refresh(&mut self, window: &MainWindow, controller: &Controller) {
        let entities = controller.entities();
        while self.rows.row_count() > entities.len() {
            self.rows.remove(self.rows.row_count() - 1);
        }
        for (index, entity) in entities.iter().enumerate() {
            if index >= self.rows.row_count() {
                self.rows.push(entity_view(entity));
            } else if self.shown.get(index) != Some(entity) {
                self.rows.set_row_data(index, entity_view(entity));
            }
        }
        self.shown = entities;

        window.set_selected(controller.selected_index().map_or(-1, |index| index as i32));
        window.set_can_undo(controller.can_undo());
        window.set_can_redo(controller.can_redo());
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let state = Rc::new(RefCell::new((Controller::default(), View::default())));
    window.set_entities(ModelRc::from(state.borrow().1.rows.clone()));

    // Run an action on the controller, then show the result.
    macro_rules! on {
        ($setter:ident, |$controller:ident $(, $arg:ident)*| $action:expr) => {{
            let weak = window.as_weak();
            let shared = state.clone();
            window.$setter(move |$($arg),*| {
                let Some(window) = weak.upgrade() else { return };
                let (ref mut $controller, ref mut view) = *shared.borrow_mut();
                $action;
                view.refresh(&window, $controller);
            });
        }};
    }

    on!(on_create_entity, |c, x, y| c.create_entity(x, y));
    on!(on_move_entity, |c, index, x, y| c.move_entity(index, x, y));
    on!(on_select, |c, index| c.select(index));
    on!(on_commit_name, |c| c.commit_draft());
    on!(on_delete_selected, |c| c.delete_selected());
    on!(on_undo, |c| c.undo());
    on!(on_redo, |c| c.redo());

    // Typing does not change the model until the name is committed.
    let shared = state.clone();
    window.on_draft_name(move |name| shared.borrow_mut().0.draft_name(&name));

    window.run()
}
