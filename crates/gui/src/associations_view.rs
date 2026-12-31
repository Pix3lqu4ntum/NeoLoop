//! Shows the associations in the window, and connects what the user does with
//! them to the controller.

use std::{cell::RefCell, rc::Rc};

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::{
    AssociationView, Associations, LegShape, LegView, MainWindow, attribute_view,
    controller::{AssociationData, Controller},
    geometry::{self, ASSOCIATION_WIDTH, Card, ENTITY_WIDTH},
};

type State = Rc<RefCell<(Controller, crate::View)>>;

fn association_view(association: &AssociationData) -> AssociationView {
    let attributes: Vec<_> = association.attributes.iter().map(attribute_view).collect();
    let legs: Vec<_> = association
        .legs
        .iter()
        .map(|leg| LegView {
            entity: leg.entity as i32,
            label: leg.label.as_str().into(),
            bend: leg.bend,
        })
        .collect();
    AssociationView {
        name: association.name.as_str().into(),
        x: association.position.x as f32,
        y: association.position.y as f32,
        attributes: ModelRc::new(VecModel::from(attributes)),
        legs: ModelRc::new(VecModel::from(legs)),
    }
}

/// Rows are updated in place, as those of entities.
#[derive(Default)]
pub struct View {
    rows: Rc<VecModel<AssociationView>>,
    shown: Vec<AssociationData>,
}

impl View {
    pub fn refresh(&mut self, window: &MainWindow, controller: &Controller) {
        let associations = controller.associations();
        while self.rows.row_count() > associations.len() {
            self.rows.remove(self.rows.row_count() - 1);
        }
        for (index, association) in associations.iter().enumerate() {
            if index >= self.rows.row_count() {
                self.rows.push(association_view(association));
            } else if self.shown.get(index) != Some(association) {
                self.rows.set_row_data(index, association_view(association));
            }
        }
        self.shown = associations;

        let global = window.global::<Associations>();
        let rank = |index: Option<usize>| index.map_or(-1, |index| index as i32);
        global.set_selected(rank(controller.selected_association()));
        global.set_pending(rank(controller.linking()));
    }
}

pub fn connect(window: &MainWindow, state: &State) {
    let global = window.global::<Associations>();
    global.set_list(ModelRc::from(state.borrow().1.associations.rows.clone()));

    // Run an action on the controller, then show the result.
    let act = |window: &MainWindow| {
        let weak = window.as_weak();
        let shared = state.clone();
        move |action: &dyn Fn(&mut Controller)| {
            let Some(window) = weak.upgrade() else { return };
            let (ref mut controller, ref mut view) = *shared.borrow_mut();
            action(controller);
            view.refresh(&window, controller);
        }
    };

    let run = act(window);
    global.on_select(move |index| run(&|c| c.select_association(index)));
    let run = act(window);
    global.on_move(move |index, x, y| run(&|c| c.move_association(index, x, y)));
    let run = act(window);
    global.on_cancel(move || run(&|c| c.cancel_linking()));

    let weak = window.as_weak();
    let shared = state.clone();
    global.on_pick(move |index, snap| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        let (ref mut controller, ref mut view) = *shared.borrow_mut();
        let linked = controller.pick(index, snap);
        view.refresh(&window, controller);
        linked
    });

    global.on_shape(|x, y, height, entity_x, entity_y, entity_height, bend| {
        let association = Card {
            x,
            y,
            width: ASSOCIATION_WIDTH,
            height,
        };
        let entity = Card {
            x: entity_x,
            y: entity_y,
            width: ENTITY_WIDTH,
            height: entity_height,
        };
        let leg = geometry::leg(association, entity, bend);
        LegShape {
            commands: leg.commands.into(),
            label_x: leg.label.0,
            label_y: leg.label.1,
        }
    });
}
