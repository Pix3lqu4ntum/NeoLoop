mod controller;

use std::{cell::RefCell, rc::Rc};

use controller::{Controller, EntityData};
use slint::{ModelRc, VecModel};

slint::include_modules!();

fn entity_view(entity: EntityData) -> EntityView {
    let attributes: Vec<AttributeView> = entity
        .attributes
        .into_iter()
        .map(|attribute| AttributeView {
            name: attribute.name.into(),
            type_name: attribute.type_name.into(),
            identifier: attribute.identifier,
        })
        .collect();
    EntityView {
        name: entity.name.into(),
        x: entity.position.x as f32,
        y: entity.position.y as f32,
        attributes: ModelRc::new(VecModel::from(attributes)),
    }
}

/// Show the state of the controller in the window.
fn refresh(window: &MainWindow, controller: &Controller) {
    let entities: Vec<EntityView> = controller.entities().into_iter().map(entity_view).collect();
    window.set_entities(ModelRc::new(VecModel::from(entities)));
    window.set_selected(controller.selected_index().map_or(-1, |index| index as i32));
    window.set_can_undo(controller.can_undo());
    window.set_can_redo(controller.can_redo());
}

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let controller = Rc::new(RefCell::new(Controller::default()));

    // Run an action on the controller, then show the result.
    macro_rules! on {
        ($setter:ident, |$controller:ident $(, $arg:ident)*| $action:expr) => {{
            let weak = window.as_weak();
            let shared = controller.clone();
            window.$setter(move |$($arg),*| {
                let Some(window) = weak.upgrade() else { return };
                let mut $controller = shared.borrow_mut();
                $action;
                refresh(&window, &$controller);
            });
        }};
    }

    on!(on_create_entity, |c, x, y| c.create_entity(x, y));
    on!(on_move_entity, |c, index, x, y| c.move_entity(index, x, y));
    on!(on_rename_selected, |c, name| c.rename_selected(&name));
    on!(on_delete_selected, |c| c.delete_selected());
    on!(on_undo, |c| c.undo());
    on!(on_redo, |c| c.redo());

    // Selecting does not rebuild the cards: one of them is being pressed.
    let shared = controller.clone();
    window.on_select(move |index| shared.borrow_mut().select(index));

    refresh(&window, &controller.borrow());
    window.run()
}
