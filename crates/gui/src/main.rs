mod controller;

use std::{cell::RefCell, rc::Rc};

use controller::{AttributeData, Controller, EntityData};
use slint::{Model, ModelRc, VecModel};

slint::include_modules!();

fn attribute_view(attribute: &AttributeData) -> AttributeView {
    AttributeView {
        name: attribute.name.as_str().into(),
        type_name: attribute.type_name.as_str().into(),
        identifier: attribute.identifier,
        fresh: attribute.fresh,
    }
}

fn entity_view(entity: &EntityData) -> EntityView {
    let attributes: Vec<AttributeView> = entity.attributes.iter().map(attribute_view).collect();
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
    /// The attributes of the selection, listed in the panel.
    attributes: Rc<VecModel<AttributeView>>,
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
        // Rows are updated in place too, so that the field being typed in
        // keeps the focus.
        let selected = controller.selected_index();
        let attributes = selected.map_or(&[][..], |index| &entities[index].attributes);
        while self.attributes.row_count() > attributes.len() {
            self.attributes.remove(self.attributes.row_count() - 1);
        }
        for (index, attribute) in attributes.iter().enumerate() {
            let view = attribute_view(attribute);
            if index >= self.attributes.row_count() {
                self.attributes.push(view);
            } else if self.attributes.row_data(index).as_ref() != Some(&view) {
                self.attributes.set_row_data(index, view);
            }
        }
        self.shown = entities;
        window.set_stamp(controller.stamp());
        window.set_message(controller.message().into());

        window.set_selected(controller.selected_index().map_or(-1, |index| index as i32));
        window.set_can_undo(controller.can_undo());
        window.set_can_redo(controller.can_redo());
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let state = Rc::new(RefCell::new((Controller::default(), View::default())));
    window.set_entities(ModelRc::from(state.borrow().1.rows.clone()));
    window.set_attributes(ModelRc::from(state.borrow().1.attributes.clone()));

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
    on!(on_add_attribute, |c| c.add_attribute());
    on!(on_delete_attribute, |c, index| c.delete_attribute(index));
    on!(on_set_identifier, |c, index, value| c
        .set_identifier(index, value));
    on!(on_undo, |c| c.undo());
    on!(on_redo, |c| c.redo());

    // Typing does not change the model until the name is committed.
    let shared = state.clone();
    window.on_draft_name(move |name| shared.borrow_mut().0.draft_name(&name));

    let shared = state.clone();
    window.on_draft_attribute_name(move |index, name| {
        shared.borrow_mut().0.draft_attribute_name(index, &name)
    });

    window.run()
}
