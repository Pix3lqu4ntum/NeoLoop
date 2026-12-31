//! Drives the real window with pointer events, without a display.

use std::{cell::RefCell, rc::Rc};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Clipboard, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, SharedString};

use super::{Associations, Controller, Documents, MainWindow, View, connect};

thread_local! {
    static CLIPBOARD: RefCell<String> = const { RefCell::new(String::new()) };
}

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn set_clipboard_text(&self, text: &str, _: Clipboard) {
        CLIPBOARD.set(text.to_owned());
    }
}

struct App {
    window: MainWindow,
    state: Rc<RefCell<(Controller, View)>>,
    /// Screen position of the model origin, at zoom 1.
    origin: (f32, f32),
}

impl App {
    fn new() -> Self {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let window = MainWindow::new().unwrap();
        let state = connect(&window);
        window.show().unwrap();
        window.window().set_size(LogicalSize::new(1200.0, 760.0));
        let mut app = Self {
            window,
            state,
            origin: (0.0, 0.0),
        };
        // Found by creating an entity at a known point of the screen.
        app.create_at(500.0, 400.0);
        let (x, y) = app.position(0);
        app.origin = (500.0 - x as f32, 400.0 - y as f32);
        app.window.invoke_undo();
        app
    }

    fn event(&self, event: WindowEvent) {
        self.window.window().dispatch_event(event);
    }

    fn press_key(&self, text: impl Into<SharedString>) {
        let text = text.into();
        self.event(WindowEvent::KeyPressed { text: text.clone() });
        self.event(WindowEvent::KeyReleased { text });
    }

    fn drag(&self, from: (f32, f32), by: (f32, f32)) {
        let button = PointerEventButton::Left;
        let at = |part: f32| LogicalPosition::new(from.0 + by.0 * part, from.1 + by.1 * part);
        self.event(WindowEvent::PointerMoved { position: at(0.0) });
        self.event(WindowEvent::PointerPressed {
            position: at(0.0),
            button,
        });
        for step in 1..=4 {
            self.event(WindowEvent::PointerMoved {
                position: at(step as f32 / 4.0),
            });
        }
        self.event(WindowEvent::PointerReleased {
            position: at(1.0),
            button,
        });
    }

    fn create_at(&self, x: f32, y: f32) {
        self.press_key("e");
        self.drag((x, y), (0.0, 0.0));
    }

    /// A point inside the card of an entity, near its corner.
    fn handle(&self, index: usize) -> (f32, f32) {
        let (x, y) = self.position(index);
        (
            self.origin.0 + x as f32 + 15.0,
            self.origin.1 + y as f32 + 15.0,
        )
    }

    fn position(&self, index: usize) -> (i32, i32) {
        let position = self.state.borrow().0.entities()[index].position;
        (position.x, position.y)
    }
}

#[test]
fn without_the_magnet_a_card_is_dropped_where_it_is_dragged() {
    let app = App::new();
    app.create_at(app.origin.0 + 103.0, app.origin.1 + 57.0);
    assert_eq!(app.position(0), (103, 57));

    app.drag(app.handle(0), (30.0, 10.0));
    assert_eq!(app.position(0), (133, 67));
}

#[test]
fn the_magnet_puts_new_and_dragged_cards_on_the_grid_lines() {
    let app = App::new();
    app.window.set_snap(true);
    app.create_at(app.origin.0 + 103.0, app.origin.1 + 57.0);
    assert_eq!(app.position(0), (120, 40));

    app.drag(app.handle(0), (47.0, 33.0));
    assert_eq!(app.position(0), (160, 80));
}

#[test]
fn a_click_that_trembles_moves_nothing() {
    let app = App::new();
    app.create_at(app.origin.0 + 103.0, app.origin.1 + 57.0);
    app.window.set_snap(true);

    app.drag(app.handle(0), (2.0, -2.0));

    assert_eq!(app.position(0), (103, 57));
}

#[test]
fn the_magnet_follows_the_grid_when_zoomed() {
    let app = App::new();
    app.window.set_snap(true);
    app.create_at(app.origin.0 + 400.0, app.origin.1 + 280.0);
    app.event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    app.press_key("+");
    app.event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });

    // Zooming scrolls the canvas: find the new origin the same way.
    app.window.set_snap(false);
    app.create_at(700.0, 600.0);
    let (x, y) = app.position(1);
    let origin = (700.0 - x as f32 * 1.2, 600.0 - y as f32 * 1.2);
    app.window.set_snap(true);
    app.drag(
        (origin.0 + 400.0 * 1.2 + 15.0, origin.1 + 280.0 * 1.2 + 15.0),
        (50.0, 40.0),
    );

    // 50 and 40 pixels are about 42 and 33 model units.
    assert_eq!(app.position(0), (440, 320));
}

#[test]
fn a_problem_is_listed_and_clicking_it_selects_the_object() {
    let app = App::new();
    app.create_at(app.origin.0 + 100.0, app.origin.1 + 100.0);
    app.window.invoke_select(-1);
    let documents = app.window.global::<Documents>();

    documents.invoke_show(2);
    assert!(documents.get_problem().contains("identifiant"));
    assert_eq!(documents.get_script(), "");

    // The only row of the list.
    app.drag((600.0, 172.0), (0.0, 0.0));
    assert_eq!(documents.get_view(), 0);
    assert_eq!(app.window.get_selected(), 0);
}

#[test]
fn keys_do_not_edit_the_hidden_canvas_and_the_script_can_be_copied() {
    let app = App::new();
    app.create_at(app.origin.0 + 100.0, app.origin.1 + 100.0);
    app.window.invoke_add_attribute();
    let documents = app.window.global::<Documents>();

    documents.invoke_show(2);
    app.press_key(Key::Delete);
    assert_eq!(app.state.borrow().0.entities().len(), 1);

    // The "Copier" button.
    app.drag((30.0, 129.0), (0.0, 0.0));
    CLIPBOARD.with_borrow(|text| assert!(text.starts_with("CREATE TABLE")));
    assert_eq!(documents.get_notice(), "Script copié.");
}

/// Two entities apart from each other, then an association between them.
fn linked() -> App {
    let app = App::new();
    app.create_at(app.origin.0 + 40.0, app.origin.1 + 40.0);
    app.create_at(app.origin.0 + 440.0, app.origin.1 + 240.0);
    app.press_key("a");
    app.drag(app.handle(0), (0.0, 0.0));
    app.drag(app.handle(1), (0.0, 0.0));
    app
}

fn association_position(app: &App) -> (i32, i32) {
    let position = app.state.borrow().0.associations()[0].position;
    (position.x, position.y)
}

#[test]
fn the_association_tool_links_two_clicked_entities() {
    let app = linked();

    assert_eq!(association_position(&app), (260, 140));
    // The entities did not move, and the tool is left.
    assert_eq!(app.position(0), (40, 40));
    app.drag(app.handle(0), (40.0, 0.0));
    assert_eq!(app.position(0), (80, 40));
}

#[test]
fn an_association_is_dragged_with_and_without_the_magnet() {
    let app = linked();
    let handle = (app.origin.0 + 290.0, app.origin.1 + 160.0);

    app.drag(handle, (31.0, 12.0));
    assert_eq!(association_position(&app), (291, 152));

    app.window.set_snap(true);
    app.drag((handle.0 + 31.0, handle.1 + 12.0), (2.0, 2.0));
    assert_eq!(association_position(&app), (291, 152));
    app.drag((handle.0 + 31.0, handle.1 + 12.0), (30.0, 40.0));
    assert_eq!(association_position(&app), (320, 200));
}

#[test]
fn escape_forgets_the_first_entity() {
    let app = App::new();
    app.create_at(app.origin.0 + 40.0, app.origin.1 + 40.0);
    app.press_key("a");
    app.drag(app.handle(0), (0.0, 0.0));
    app.press_key(Key::Escape);
    app.press_key("a");
    app.drag(app.handle(0), (0.0, 0.0));

    assert!(app.state.borrow().0.associations().is_empty());
    app.drag(app.handle(0), (0.0, 0.0));
    assert_eq!(app.state.borrow().0.associations().len(), 1);
}

#[test]
fn clicking_a_problem_about_an_association_selects_it() {
    let app = linked();
    for entity in 0..2 {
        app.window.invoke_select(entity);
        app.window.invoke_add_attribute();
    }
    // The junction table would take the name of an entity.
    app.window.global::<Associations>().invoke_select(0);
    app.window.invoke_draft_name("Entité 2".into());
    app.window.invoke_commit_name();
    app.window.invoke_select(-1);
    let documents = app.window.global::<Documents>();
    documents.invoke_show(1);
    assert!(!documents.get_problem().is_empty());

    // The only row of the list.
    app.drag((600.0, 172.0), (0.0, 0.0));

    assert_eq!(documents.get_view(), 0);
    assert_eq!(app.state.borrow().0.selected_association(), Some(0));
    assert_eq!(app.window.global::<Associations>().get_selected(), 0);
}

#[test]
fn a_hidden_association_is_not_deleted() {
    let app = linked();
    app.window.global::<Associations>().invoke_select(0);
    app.window.global::<Documents>().invoke_show(1);

    app.press_key(Key::Delete);

    assert_eq!(app.state.borrow().0.associations().len(), 1);
}

fn rename_attribute(app: &App, index: i32, name: &str) {
    app.window.invoke_add_attribute();
    app.window.invoke_draft_attribute_name(index, name.into());
    app.window.invoke_commit_name();
}

#[test]
fn cards_widen_with_the_texts_as_the_window_draws_them() {
    let app = linked();
    let widths = || {
        let state = app.state.borrow();
        let entity = state.0.entities()[0].width;
        let association = state.0.associations()[0].width;
        (entity, association)
    };
    assert_eq!(widths(), (200.0, 160.0));

    let long = "date_de_la_derniere_commande_validee";
    app.window.invoke_select(0);
    rename_attribute(&app, 0, long);
    app.window.global::<Associations>().invoke_select(0);
    rename_attribute(&app, 0, "quantite_commandee_par_le_client");

    let (entity, association) = widths();
    assert!(entity > 280.0 && entity % 40.0 == 0.0, "{entity}");
    assert!(
        association > 160.0 && association % 40.0 == 0.0,
        "{association}"
    );
}

#[test]
fn organising_the_diagram_is_one_step_that_can_be_undone() {
    let app = linked();
    let positions = || (app.position(0), app.position(1), association_position(&app));
    let before = positions();

    // The "Disposition" tab, then its "Organiser" button.
    app.drag((277.0, 15.0), (0.0, 0.0));
    app.drag((338.0, 57.0), (0.0, 0.0));
    let after = positions();
    assert_ne!(after, before);
    let (first, second, _) = after;
    assert!((first.0 - second.0).abs() >= 280 || (first.1 - second.1).abs() >= 120);

    // Organising what is organised records nothing.
    app.drag((338.0, 57.0), (0.0, 0.0));
    app.window.invoke_undo();
    assert_eq!(positions(), before);
}

#[test]
fn the_association_tool_adds_a_leg_to_the_clicked_association() {
    let app = linked();
    app.create_at(app.origin.0 + 40.0, app.origin.1 + 340.0);
    let handle = (app.origin.0 + 290.0, app.origin.1 + 160.0);

    app.press_key("a");
    app.drag(handle, (0.0, 0.0));
    app.drag(app.handle(2), (0.0, 0.0));

    assert_eq!(app.state.borrow().0.associations()[0].legs.len(), 3);
    // The association did not move, and the tool is left.
    assert_eq!(association_position(&app), (260, 140));
    app.drag(app.handle(0), (40.0, 0.0));
    assert_eq!(app.position(0), (80, 40));
}

#[test]
fn the_cif_tool_draws_a_circle_that_is_dragged_and_deleted() {
    let app = linked();
    app.create_at(app.origin.0 + 40.0, app.origin.1 + 340.0);
    app.window.global::<Associations>().invoke_add_leg(0);
    app.drag(app.handle(2), (0.0, 0.0));
    let association = (app.origin.0 + 290.0, app.origin.1 + 160.0);

    app.press_key("c");
    app.drag(association, (0.0, 0.0));
    app.drag(app.handle(1), (0.0, 0.0));
    let circle = |app: &App| app.state.borrow().0.cifs()[0].position;
    let at = circle(&app);
    let centre = |x: i32, y: i32| {
        (
            app.origin.0 + x as f32 + 20.0,
            app.origin.1 + y as f32 + 20.0,
        )
    };

    app.drag(centre(at.x, at.y), (50.0, 20.0));
    assert_eq!((circle(&app).x, circle(&app).y), (at.x + 50, at.y + 20));

    app.drag(centre(at.x + 50, at.y + 20), (0.0, 0.0));
    app.press_key(Key::Delete);
    assert!(app.state.borrow().0.cifs().is_empty());
    assert_eq!(app.state.borrow().0.associations().len(), 1);
}

#[test]
fn a_leg_asked_from_the_panel_takes_the_next_clicked_entity() {
    let app = linked();
    app.create_at(app.origin.0 + 40.0, app.origin.1 + 340.0);

    app.window.global::<Associations>().invoke_add_leg(0);
    app.drag(app.handle(2), (30.0, 0.0));

    assert_eq!(app.state.borrow().0.associations()[0].legs.len(), 3);
    // The click that linked it did not move it.
    assert_eq!(app.position(2), (40, 340));

    app.window.global::<Associations>().invoke_add_leg(0);
    app.press_key(Key::Escape);
    app.drag(app.handle(2), (0.0, 0.0));
    assert_eq!(app.state.borrow().0.associations()[0].legs.len(), 3);
}
