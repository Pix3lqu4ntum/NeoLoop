//! Drives file handling in the real window, without a display or a native
//! dialog. Files are only written in a temporary directory.

use std::{
    cell::RefCell,
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use neoloop_core::Model;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalSize, Model as _, SharedString};

use super::files::{Dialogs, Files, Picked, connect as connect_files};
use super::{Associations, Controller, Documents, MainWindow, View, connect};

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

/// Answers each file dialog with the next prepared path.
#[derive(Default)]
struct Scripted(RefCell<VecDeque<Option<PathBuf>>>);

impl Scripted {
    fn answer(&self, picked: Picked) {
        picked(self.0.borrow_mut().pop_front().expect("an expected dialog"));
    }
}

impl Dialogs for Scripted {
    fn pick_open(&self, _: &slint::Window, picked: Picked) {
        self.answer(picked);
    }

    fn pick_save(&self, _: &slint::Window, _: Option<&Path>, picked: Picked) {
        self.answer(picked);
    }

    fn pick_export(&self, _: &slint::Window, _: Option<&Path>, picked: Picked) {
        self.answer(picked);
    }
}

/// Removed with its content at the end of the test.
struct Directory(PathBuf);

impl Directory {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("neoloop-{}-{test}", std::process::id()));
        fs::create_dir(&path).expect("a new temporary directory");
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct App {
    window: MainWindow,
    state: Rc<RefCell<(Controller, View)>>,
    files: Rc<Files>,
    dialogs: Rc<Scripted>,
}

impl App {
    fn new() -> Self {
        slint::platform::set_platform(Box::new(Headless)).unwrap();
        let window = MainWindow::new().unwrap();
        let state = connect(&window);
        let dialogs = Rc::new(Scripted::default());
        let files = connect_files(&window, state.clone(), dialogs.clone());
        window.show().unwrap();
        Self {
            window,
            state,
            files,
            dialogs,
        }
    }

    fn will_pick(&self, path: Option<PathBuf>) {
        self.dialogs.0.borrow_mut().push_back(path);
    }

    fn create(&self) {
        self.window.invoke_create_entity(40.0, 40.0);
    }

    fn entities(&self) -> usize {
        self.state.borrow().0.entities().len()
    }

    fn close(&self) {
        self.window
            .window()
            .dispatch_event(WindowEvent::CloseRequested);
    }

    fn shortcut(&self, text: &str) {
        let control: SharedString = Key::Control.into();
        for event in [
            WindowEvent::KeyPressed {
                text: control.clone(),
            },
            WindowEvent::KeyPressed { text: text.into() },
            WindowEvent::KeyReleased { text: text.into() },
            WindowEvent::KeyReleased { text: control },
        ] {
            self.window.window().dispatch_event(event);
        }
    }

    fn choices(&self) -> Vec<SharedString> {
        self.window.get_prompt_choices().iter().collect()
    }

    fn visible(&self) -> bool {
        self.window.window().is_visible()
    }
}

#[test]
fn a_model_is_saved_then_reopened() {
    let directory = Directory::new("reopen");
    let app = App::new();
    app.create();
    assert!(app.window.get_modified());

    app.will_pick(Some(directory.file("shop")));
    app.shortcut("s");

    let path = directory.file("shop.neoloop.json");
    assert!(path.exists());
    assert!(!app.window.get_modified());
    assert_eq!(app.window.get_document_title(), "shop.neoloop.json");

    app.shortcut("n");
    assert_eq!(app.entities(), 0);
    assert_eq!(app.window.get_document_title(), "Sans titre");

    app.will_pick(Some(path));
    app.shortcut("o");
    assert_eq!(app.entities(), 1);
    assert!(!app.window.get_modified());
    assert!(!app.window.get_can_undo());
}

#[test]
fn undoing_back_to_the_saved_state_removes_the_mark() {
    let directory = Directory::new("mark");
    let app = App::new();
    app.create();
    app.will_pick(Some(directory.file("a.neoloop.json")));
    app.window.invoke_save_document();

    app.create();
    assert!(app.window.get_modified());
    app.window.invoke_undo();
    assert!(!app.window.get_modified());

    // Another change is not the saved state, though it is as long.
    app.window.invoke_undo();
    app.create();
    assert!(app.window.get_modified());
}

#[test]
fn a_file_changed_by_another_program_is_not_overwritten_without_asking() {
    let directory = Directory::new("changed");
    let path = directory.file("a.neoloop.json");
    let app = App::new();
    app.create();
    app.will_pick(Some(path.clone()));
    app.window.invoke_save_document();
    let other = fs::read_to_string(&path).unwrap() + " ";
    fs::write(&path, &other).unwrap();

    app.create();
    app.window.invoke_save_document();

    assert_eq!(fs::read_to_string(&path).unwrap(), other);
    assert_eq!(app.choices().len(), 3);
    assert!(app.window.get_modified());
}

#[test]
fn overwriting_save_as_or_cancel_is_chosen_for_a_changed_file() {
    let directory = Directory::new("choices");
    let path = directory.file("a.neoloop.json");
    let app = App::new();
    app.create();
    app.will_pick(Some(path.clone()));
    app.window.invoke_save_document();

    fs::write(&path, "other").unwrap();
    app.window.invoke_save_document();
    app.window.invoke_answer_prompt(2);
    assert_eq!(fs::read_to_string(&path).unwrap(), "other");

    // Picking the same file in "save as" asks again.
    app.window.invoke_save_document();
    app.will_pick(Some(path.clone()));
    app.window.invoke_answer_prompt(1);
    assert_eq!(app.choices().len(), 3);
    app.will_pick(Some(directory.file("b.neoloop.json")));
    app.window.invoke_answer_prompt(1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "other");
    assert_eq!(app.window.get_document_title(), "b.neoloop.json");

    let path = directory.file("b.neoloop.json");
    fs::write(&path, "other").unwrap();
    app.window.invoke_save_document();
    app.window.invoke_answer_prompt(0);
    assert!(Model::load(&path).is_ok());
    app.window.invoke_save_document();
    assert!(app.choices().is_empty());
}

#[test]
fn a_deleted_file_is_not_recreated_without_asking_even_on_quit() {
    let directory = Directory::new("deleted");
    let path = directory.file("a.neoloop.json");
    let app = App::new();
    app.create();
    app.will_pick(Some(path.clone()));
    app.window.invoke_save_document();
    app.will_pick(Some(path.clone()));
    app.window.invoke_open_document();
    app.create();
    fs::remove_file(&path).unwrap();

    app.window.invoke_quit();
    app.window.invoke_answer_prompt(0);
    assert!(!path.exists());
    assert!(app.visible());
    assert_eq!(app.choices().len(), 3);

    app.window.invoke_answer_prompt(0);
    assert!(path.exists());
    assert!(!app.visible());
}

#[test]
fn discarding_changes_is_always_asked_first() {
    let app = App::new();
    app.create();

    for action in [
        MainWindow::invoke_new_document,
        MainWindow::invoke_open_document,
        MainWindow::invoke_quit,
    ] {
        action(&app.window);
        assert_eq!(app.choices().len(), 3);
        // Escape cancels.
        app.window.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Escape.into(),
        });
        assert!(app.choices().is_empty());
        assert_eq!(app.entities(), 1);
        assert!(app.visible());
    }

    app.window.invoke_new_document();
    app.window.invoke_answer_prompt(1);
    assert_eq!(app.entities(), 0);
}

#[test]
fn closing_the_window_asks_and_keeps_it_open() {
    let app = App::new();
    app.create();

    app.close();
    assert!(app.visible());
    assert!(app.window.get_blocked());
    // Closing again does not answer the question.
    app.close();
    assert!(app.visible());

    app.window.invoke_answer_prompt(1);
    assert!(!app.visible());
}

#[test]
fn closing_an_unmodified_window_does_not_ask() {
    let app = App::new();
    app.close();
    assert!(!app.visible());
}

#[test]
fn quitting_from_the_system_is_refused_while_changes_are_unsaved() {
    let app = App::new();
    assert!(app.files.may_quit());
    app.create();
    assert!(!app.files.may_quit());
}

#[test]
fn a_name_being_typed_counts_as_a_change() {
    let directory = Directory::new("draft");
    let app = App::new();
    app.create();
    app.will_pick(Some(directory.file("a.neoloop.json")));
    app.window.invoke_save_document();

    app.window.invoke_draft_name("Client".into());
    app.close();

    assert!(app.visible());
    assert_eq!(app.choices().len(), 3);
}

#[test]
fn choosing_to_save_saves_then_quits_and_cancelling_the_dialog_does_neither() {
    let directory = Directory::new("save-quit");
    let app = App::new();
    app.create();

    app.close();
    app.will_pick(None);
    app.window.invoke_answer_prompt(0);
    assert!(app.visible());
    assert!(app.window.get_modified());

    app.close();
    app.will_pick(Some(directory.file("a.neoloop.json")));
    app.window.invoke_answer_prompt(0);
    assert!(!app.visible());
    assert!(directory.file("a.neoloop.json").exists());
}

#[test]
fn a_failed_save_says_why_and_does_not_quit() {
    let directory = Directory::new("failed-save");
    let app = App::new();
    app.create();

    app.close();
    app.will_pick(Some(directory.file("missing/a.neoloop.json")));
    app.window.invoke_answer_prompt(0);

    assert!(app.visible());
    assert!(app.window.get_modified());
    assert!(app.window.get_prompt_text().contains("n'existe pas"));
    app.window.invoke_answer_prompt(0);
    assert!(!app.window.get_blocked());
}

#[test]
fn a_file_that_cannot_be_read_leaves_the_model() {
    let directory = Directory::new("unreadable");
    let path = directory.file("broken.neoloop.json");
    fs::write(&path, r#"{"version": 3}"#).unwrap();
    let app = App::new();
    app.create();

    app.window.invoke_open_document();
    app.will_pick(Some(path));
    app.window.invoke_answer_prompt(1);

    assert_eq!(app.entities(), 1);
    assert!(app.window.get_modified());
    assert!(app.window.get_prompt_text().contains("version 3"));
    assert_eq!(app.window.get_document_title(), "Sans titre");
}

#[test]
fn completing_the_extension_does_not_overwrite_without_asking() {
    let directory = Directory::new("replace");
    let existing = directory.file("a.neoloop.json");
    fs::write(&existing, "mine").unwrap();
    let app = App::new();
    app.create();

    app.will_pick(Some(directory.file("a")));
    app.window.invoke_save_document_as();
    assert_eq!(app.choices().len(), 2);
    app.window.invoke_answer_prompt(1);
    assert_eq!(fs::read_to_string(&existing).unwrap(), "mine");

    app.will_pick(Some(directory.file("a")));
    app.window.invoke_save_document_as();
    app.window.invoke_answer_prompt(0);
    assert!(fs::read_to_string(&existing).unwrap().contains("version"));
}

#[test]
fn the_shortcuts_work_while_a_name_is_being_typed() {
    let directory = Directory::new("typing");
    let app = App::new();
    app.window
        .window()
        .set_size(LogicalSize::new(1200.0, 760.0));
    app.create();
    // The name of a new attribute takes the focus, selected.
    app.window.invoke_add_attribute();
    slint::platform::update_timers_and_animations();
    app.will_pick(Some(directory.file("a.neoloop.json")));
    for letter in ["i", "d"] {
        app.window.window().dispatch_event(WindowEvent::KeyPressed {
            text: letter.into(),
        });
    }

    app.shortcut("s");

    let saved = fs::read_to_string(directory.file("a.neoloop.json")).unwrap();
    assert!(saved.contains(r#""conceptual_name": "id""#), "{saved}");
    assert!(!app.window.get_modified());
}

#[test]
fn new_and_open_start_from_the_selection_tool_with_nothing_selected() {
    let directory = Directory::new("reset");
    let path = directory.file("model.neoloop.json");
    neoloop_core::Model::new().save(&path).unwrap();
    let app = App::new();

    for open in [false, true] {
        app.create();
        app.window.invoke_select(0);
        app.window
            .window()
            .dispatch_event(WindowEvent::KeyPressed { text: "e".into() });
        assert_eq!(app.window.get_tool(), 1);
        app.window.global::<Documents>().invoke_show(1);

        if open {
            app.will_pick(Some(path.clone()));
            app.window.invoke_open_document();
        } else {
            app.window.invoke_new_document();
        }
        // Do not save.
        app.window.invoke_answer_prompt(1);

        assert_eq!(app.entities(), 0);
        assert_eq!(app.window.get_tool(), 0);
        assert_eq!(app.window.get_selected(), -1);
        assert_eq!(app.window.global::<Documents>().get_view(), 0);
    }
}

#[test]
fn the_hidden_canvas_is_not_edited_and_the_file_shortcuts_still_work() {
    let directory = Directory::new("hidden");
    let path = directory.file("model.neoloop.json");
    let app = App::new();
    app.create();
    app.window.global::<Documents>().invoke_show(1);

    app.shortcut("z");
    assert_eq!(app.entities(), 1);

    app.will_pick(Some(path.clone()));
    app.shortcut("s");
    assert!(path.exists());
}

#[test]
fn the_script_is_exported_to_the_chosen_file() {
    let directory = Directory::new("export");
    let path = directory.file("model.sql");
    let app = App::new();
    app.create();
    app.window.invoke_add_attribute();
    app.window.global::<Documents>().invoke_show(2);

    app.will_pick(Some(path.clone()));
    app.window.global::<Documents>().invoke_export_script();

    assert!(fs::read_to_string(&path).unwrap().contains("CREATE TABLE"));
}

#[test]
fn association_edits_are_unsaved_changes() {
    let directory = Directory::new("association");
    let app = App::new();
    app.create();
    app.will_pick(Some(directory.file("model.neoloop.json")));
    app.shortcut("s");
    let associations = app.window.global::<Associations>();

    // A reflexive association.
    associations.invoke_pick(0, false);
    associations.invoke_pick(0, false);
    assert!(app.window.get_modified());

    app.shortcut("s");
    assert!(!app.window.get_modified());
    associations.invoke_set_cardinality(0, 1);
    assert!(app.window.get_modified());
}

#[test]
fn new_forgets_the_selected_and_the_half_placed_association() {
    let app = App::new();
    let associations = app.window.global::<Associations>();
    app.create();
    associations.invoke_pick(0, false);
    associations.invoke_pick(0, false);
    assert_eq!(associations.get_selected(), 0);

    app.window.invoke_new_document();
    app.window.invoke_answer_prompt(1);
    assert_eq!(associations.get_selected(), -1);

    app.create();
    associations.invoke_pick(0, false);
    assert_eq!(associations.get_pending(), 0);
    app.window.invoke_new_document();
    app.window.invoke_answer_prompt(1);
    assert_eq!(associations.get_pending(), -1);
}

#[test]
fn the_shortcuts_still_work_after_new_from_a_name_field() {
    let directory = Directory::new("focus");
    let app = App::new();
    app.create();
    // The name of a new attribute takes the keyboard.
    app.window.invoke_add_attribute();
    // The fields of the panel only exist once drawn.
    app.window
        .window()
        .set_size(LogicalSize::new(1200.0, 760.0));
    app.window.window().take_snapshot().expect("drawn");
    // Saved, so that New asks nothing.
    app.will_pick(Some(directory.file("model.neoloop.json")));
    app.shortcut("s");
    app.shortcut("n");

    app.will_pick(None);
    app.shortcut("o");

    assert!(app.dialogs.0.borrow().is_empty());
}
