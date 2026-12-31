//! Shows the associations in the window, and connects what the user does with
//! them to the controller.

use std::{cell::RefCell, rc::Rc};

use neoloop_core::Position;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::{
    AssociationView, Associations, Bounds, CifView, LegShape, LegView, MainWindow, attribute_view,
    controller::{AssociationData, CifData, Controller, LegData},
    geometry::{self, Card},
};

type State = Rc<RefCell<(Controller, crate::View)>>;

fn leg_view(leg: &LegData) -> LegView {
    LegView {
        entity: leg.entity as i32,
        entity_name: leg.entity_name.as_str().into(),
        label: leg.label.as_str().into(),
        cardinality: leg.cardinality as i32,
        role: leg.role.as_str().into(),
        identifying: leg.identifying,
        bend: leg.bend,
        cif: leg.cif,
    }
}

fn association_view(association: &AssociationData) -> AssociationView {
    let attributes: Vec<_> = association.attributes.iter().map(attribute_view).collect();
    let legs: Vec<_> = association.legs.iter().map(leg_view).collect();
    AssociationView {
        name: association.name.as_str().into(),
        x: association.position.x as f32,
        y: association.position.y as f32,
        width: association.width,
        from_x: association.position.x as f32,
        from_y: association.position.y as f32,
        attributes: ModelRc::new(VecModel::from(attributes)),
        legs: ModelRc::new(VecModel::from(legs)),
        warnings: crate::warnings_model(&association.warnings),
    }
}

fn cif_view(cif: &CifData) -> CifView {
    let sources: Vec<i32> = cif.sources.iter().map(|&rank| rank as i32).collect();
    CifView {
        association: cif.association as i32,
        x: cif.position.x as f32,
        y: cif.position.y as f32,
        moved: cif.moved,
        target: cif.target as i32,
        sources: ModelRc::new(VecModel::from(sources)),
    }
}

/// Rows are updated in place, as those of entities.
#[derive(Default)]
pub struct View {
    rows: Rc<VecModel<AssociationView>>,
    shown: Vec<AssociationData>,
    cifs: Rc<VecModel<CifView>>,
    shown_cifs: Vec<CifData>,
    /// Those of the selection, edited in the panel.
    legs: Rc<VecModel<LegView>>,
    key_sides: Rc<VecModel<SharedString>>,
}

impl View {
    /// Where the boxes shown are, and their widths.
    pub fn cards(&self) -> impl Iterator<Item = (Position, f32)> {
        self.shown.iter().map(|a| (a.position, a.width))
    }

    /// Start the next glide of each box from the given place.
    pub fn glide_from(&self, places: &[Position]) {
        for (index, from) in places.iter().enumerate() {
            if let Some(mut row) = self.rows.row_data(index) {
                (row.from_x, row.from_y) = (from.x as f32, from.y as f32);
                self.rows.set_row_data(index, row);
            }
        }
    }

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
        let cifs = controller.cifs();
        while self.cifs.row_count() > cifs.len() {
            self.cifs.remove(self.cifs.row_count() - 1);
        }
        for (index, cif) in cifs.iter().enumerate() {
            if index >= self.cifs.row_count() {
                self.cifs.push(cif_view(cif));
            } else if self.shown_cifs.get(index) != Some(cif) {
                self.cifs.set_row_data(index, cif_view(cif));
            }
        }
        self.shown_cifs = cifs;
        // In place too, so that the role being typed keeps the focus.
        let selected = controller.selected_association();
        let selected = selected.map(|index| &associations[index]);
        let legs = selected.map_or(&[][..], |association| &association.legs);
        while self.legs.row_count() > legs.len() {
            self.legs.remove(self.legs.row_count() - 1);
        }
        for (index, leg) in legs.iter().enumerate() {
            let view = leg_view(leg);
            if index >= self.legs.row_count() {
                self.legs.push(view);
            } else if self.legs.row_data(index).as_ref() != Some(&view) {
                self.legs.set_row_data(index, view);
            }
        }
        let key_sides: Vec<SharedString> = selected
            .map_or(&[][..], |association| &association.key_sides)
            .iter()
            .map(SharedString::from)
            .collect();
        if !self.key_sides.iter().eq(key_sides.iter().cloned()) {
            self.key_sides.set_vec(key_sides);
        }
        let key_side = selected.map_or(0, |association| association.key_side as i32);
        self.shown = associations;

        let global = window.global::<Associations>();
        let rank = |index: Option<usize>| index.map_or(-1, |index| index as i32);
        global.set_selected(rank(controller.selected_association()));
        global.set_pending(rank(controller.linking()));
        global.set_adding(rank(controller.adding_leg()));
        global.set_adding_cif(rank(controller.adding_cif()));
        global.set_selected_cif(rank(controller.selected_cif()));
        global.set_key_side(key_side);
    }
}

pub fn connect(window: &MainWindow, state: &State) {
    let global = window.global::<Associations>();
    global.set_list(ModelRc::from(state.borrow().1.associations.rows.clone()));

    global.set_cifs(ModelRc::from(state.borrow().1.associations.cifs.clone()));
    global.set_legs(ModelRc::from(state.borrow().1.associations.legs.clone()));
    global.set_key_sides(ModelRc::from(
        state.borrow().1.associations.key_sides.clone(),
    ));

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

    let run = act(window);
    global.on_add_leg(move |index| run(&|c| c.add_leg(index)));
    let run = act(window);
    global.on_remove_leg(move |leg| run(&|c| c.remove_leg(leg)));
    let run = act(window);
    global.on_set_cif(move |leg, value| run(&|c| c.set_cif(leg, value)));
    let run = act(window);
    global.on_start_cif(move |index| run(&|c| c.start_cif(index)));
    let run = act(window);
    global.on_select_cif(move |index| run(&|c| c.select_cif(index)));
    let run = act(window);
    global.on_move_cif(move |index, x, y| run(&|c| c.move_cif(index, x, y)));
    let run = act(window);
    global.on_set_cardinality(move |leg, choice| run(&|c| c.set_cardinality(leg, choice)));
    let run = act(window);
    global.on_set_identifying(move |leg, value| run(&|c| c.set_identifying(leg, value)));
    let run = act(window);
    global.on_set_key_side(move |choice| run(&|c| c.set_key_side(choice)));

    // Typing does not change the model until the role is committed.
    let shared = state.clone();
    global.on_draft_role(move |leg, role| shared.borrow_mut().0.draft_role(leg, &role));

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

    let weak = window.as_weak();
    let shared = state.clone();
    global.on_pick_cif(move |index| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        let (ref mut controller, ref mut view) = *shared.borrow_mut();
        let done = controller.pick_cif(index);
        view.refresh(&window, controller);
        done
    });

    let card = |bounds: Bounds| Card {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    };
    global.on_cif_line(move |cif, entity| geometry::line(card(cif), card(entity)).into());
    global.on_cif_dashes(move |cif, association| {
        geometry::dashed_line(card(cif), card(association)).into()
    });
    global.on_cif_arrow(move |cif, target| geometry::arrow(card(cif), card(target)).into());

    global.on_shape(move |association, entity, bend| {
        let leg = geometry::leg(card(association), card(entity), bend);
        LegShape {
            commands: leg.commands.into(),
            label_x: leg.label.0,
            label_y: leg.label.1,
        }
    });
}
