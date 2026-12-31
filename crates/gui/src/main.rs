// A released Windows build opens no console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod associations_view;
mod controller;
mod documents;
mod files;
mod geometry;
#[cfg(target_os = "macos")]
mod quit_guard;

use std::{cell::RefCell, rc::Rc};

use controller::{
    AttributeData, Controller, EntityData, INTEGER_SIZES, Parameter, Parameters, TYPE_NAMES,
};
use geometry::TextRole;
use neoloop_core::IntegerWidth;
use slint::{Model, ModelRc, SharedString, VecModel};

slint::include_modules!();

fn attribute_view(attribute: &AttributeData) -> AttributeView {
    let mut view = AttributeView {
        name: attribute.name.as_str().into(),
        type_name: attribute.type_name.as_str().into(),
        type_index: attribute.type_index.map_or(-1, |index| index as i32),
        identifier: attribute.identifier,
        nullable: attribute.nullable,
        unique: attribute.unique,
        fresh: attribute.fresh,
        ..Default::default()
    };
    match &attribute.parameters {
        Parameters::None => {}
        Parameters::Length(length) => {
            view.parameters = 1;
            view.length = length.as_str().into();
        }
        Parameters::Size(index) => {
            view.parameters = 2;
            view.size_index = *index as i32;
        }
        Parameters::Decimal { precision, scale } => {
            view.parameters = 3;
            view.precision = precision.to_string().into();
            view.scale = scale.to_string().into();
        }
    }
    view
}

fn entity_view(entity: &EntityData) -> EntityView {
    let attributes: Vec<AttributeView> = entity.attributes.iter().map(attribute_view).collect();
    EntityView {
        name: entity.name.as_str().into(),
        x: entity.position.x as f32,
        y: entity.position.y as f32,
        width: entity.width,
        from_x: entity.position.x as f32,
        from_y: entity.position.y as f32,
        attributes: ModelRc::new(VecModel::from(attributes)),
        warnings: warnings_model(&entity.warnings),
    }
}

fn warnings_model(warnings: &[&str]) -> ModelRc<SharedString> {
    let warnings: Vec<SharedString> = warnings.iter().map(|&w| w.into()).collect();
    ModelRc::new(VecModel::from(warnings))
}

/// What the window currently shows. Rows are updated in place, because
/// replacing the list would destroy the card being pressed.
#[derive(Default)]
struct View {
    rows: Rc<VecModel<EntityView>>,
    shown: Vec<EntityData>,
    /// The attributes of the selection, listed in the panel.
    attributes: Rc<VecModel<AttributeView>>,
    associations: associations_view::View,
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
        let associations = controller.associations();
        let attributes = match (selected, controller.selected_association()) {
            (Some(index), _) => &entities[index].attributes[..],
            (None, Some(index)) => &associations[index].attributes[..],
            (None, None) => &[],
        };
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
        self.associations.refresh(window, controller);
        self.fit_extent(window);
        window.set_stamp(controller.stamp());
        window.set_message(controller.message().into());

        window.set_selected(controller.selected_index().map_or(-1, |index| index as i32));
        window.set_can_undo(controller.can_undo());
        window.set_can_redo(controller.can_redo());
        window.set_modified(controller.is_modified());
        documents::refresh(window, controller);
    }

    /// The drawing area grows with the diagram, so that all of it can be
    /// scrolled to.
    fn fit_extent(&self, window: &MainWindow) {
        let cards = self.shown.iter().map(|e| (e.position, e.width));
        let cards = cards.chain(self.associations.cards());
        let (right, bottom) = cards.fold((0.0_f32, 0.0_f32), |(right, bottom), (at, width)| {
            (right.max(at.x as f32 + width), bottom.max(at.y as f32))
        });
        // Room beyond the last card, its height included.
        window.set_extent_x((right + 400.0).max(2400.0));
        window.set_extent_y((bottom + 600.0).max(1600.0));
    }

    /// Organise the diagram, and let the cards glide from where they were.
    fn auto_layout(&mut self, window: &MainWindow, controller: &mut Controller) {
        let entities: Vec<_> = self.shown.iter().map(|e| e.position).collect();
        let associations: Vec<_> = self.associations.cards().map(|(at, _)| at).collect();
        let revision = controller.revision();
        controller.auto_layout();
        self.refresh(window, controller);
        if controller.revision() == revision {
            return;
        }
        for (index, from) in entities.into_iter().enumerate() {
            if let Some(mut row) = self.rows.row_data(index) {
                (row.from_x, row.from_y) = (from.x as f32, from.y as f32);
                self.rows.set_row_data(index, row);
            }
        }
        self.associations.glide_from(&associations);
        window.set_glides(window.get_glides() + 1.0);
        window.invoke_show_origin();
    }
}

fn string_model<const N: usize>(values: [String; N]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(values.map(SharedString::from).to_vec()))
}

/// Makes the window act on a new model.
fn connect(window: &MainWindow) -> Rc<RefCell<(Controller, View)>> {
    let state = Rc::new(RefCell::new((Controller::default(), View::default())));
    let weak = window.as_weak();
    state.borrow_mut().0.set_measure(Rc::new(move |text, role| {
        let role = match role {
            TextRole::Title => 0,
            TextRole::Attribute => 1,
            TextRole::Identifier => 2,
            TextRole::Type => 3,
        };
        weak.upgrade()
            .map_or(0.0, |window| window.invoke_text_width(text.into(), role))
    }));
    window.set_entities(ModelRc::from(state.borrow().1.rows.clone()));
    window.set_attributes(ModelRc::from(state.borrow().1.attributes.clone()));
    window.set_type_names(string_model(TYPE_NAMES.map(String::from)));
    window.set_integer_sizes(string_model(INTEGER_SIZES.map(|size| match size {
        IntegerWidth::Bits8 => "8 bits".into(),
        IntegerWidth::Bits16 => "16 bits".into(),
        IntegerWidth::Bits32 => "32 bits".into(),
        IntegerWidth::Bits64 => "64 bits".into(),
    })));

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
    on!(on_set_nullable, |c, index, value| c
        .set_nullable(index, value));
    on!(on_set_unique, |c, index, value| c.set_unique(index, value));
    on!(on_set_type, |c, index, choice| c.set_type(index, choice));
    on!(on_set_integer_size, |c, index, choice| c
        .set_integer_size(index, choice));
    on!(on_move_attribute, |c, index, offset| c
        .move_attribute(index, offset));
    on!(on_undo, |c| c.undo());
    on!(on_redo, |c| c.redo());

    let weak = window.as_weak();
    let shared = state.clone();
    window.on_auto_layout(move || {
        let Some(window) = weak.upgrade() else { return };
        let (ref mut controller, ref mut view) = *shared.borrow_mut();
        view.auto_layout(&window, controller);
    });

    associations_view::connect(window, &state);

    // Typing does not change the model until the name is committed.
    let shared = state.clone();
    window.on_draft_name(move |name| shared.borrow_mut().0.draft_name(&name));

    let shared = state.clone();
    window.on_draft_attribute_name(move |index, name| {
        shared.borrow_mut().0.draft_attribute_name(index, &name)
    });

    let shared = state.clone();
    window.on_draft_parameter(move |index, parameter, text| {
        let parameter = match parameter {
            0 => Parameter::Length,
            1 => Parameter::Precision,
            _ => Parameter::Scale,
        };
        shared
            .borrow_mut()
            .0
            .draft_parameter(index, parameter, &text)
    });

    documents::connect(window, &state);
    state
}

fn main() -> Result<(), slint::PlatformError> {
    // The MCP server opens no window: it speaks on the standard streams.
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--mcp") {
        if let Err(error) = mcp::serve_stdio() {
            eprintln!("MCP server: {error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let window = MainWindow::new()?;
    let state = connect(&window);
    let files = files::connect(&window, state, Rc::new(files::NativeDialogs));
    // Quitting from the menu or the Dock does not close the window first.
    #[cfg(target_os = "macos")]
    quit_guard::install(move || files.may_quit());
    #[cfg(not(target_os = "macos"))]
    drop(files);
    window.run()
}

#[cfg(test)]
mod files_tests;
#[cfg(test)]
mod window_tests;
