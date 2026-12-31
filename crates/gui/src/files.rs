//! New, Open, Save, Save as and Quit. Unsaved changes are never discarded
//! without asking.

use std::{
    cell::RefCell,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

use neoloop_core::{FileState, Model, PersistenceError, file_state, replace_file};
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, SharedString, VecModel};

use crate::{Documents, MainWindow, View, controller::Controller};

pub const EXTENSION: &str = ".neoloop.json";

const UNTITLED: &str = "Sans titre";

/// Called with the chosen file, or none if the dialog was cancelled.
pub type Picked = Box<dyn FnOnce(Option<PathBuf>)>;

/// The file dialogs, which tests replace.
pub trait Dialogs {
    fn pick_open(&self, window: &slint::Window, picked: Picked);
    /// `current` is the file of the model, if it has one.
    fn pick_save(&self, window: &slint::Window, current: Option<&Path>, picked: Picked);
    /// Where to write the SQL script.
    fn pick_export(&self, window: &slint::Window, current: Option<&Path>, picked: Picked);
}

pub struct NativeDialogs;

impl NativeDialogs {
    fn dialog(window: &slint::Window) -> rfd::AsyncFileDialog {
        // Only the last extension can be filtered on every system.
        rfd::AsyncFileDialog::new()
            .add_filter("Modèle NeoLoop", &["json"])
            .set_parent(&window.window_handle())
    }

    fn wait(file: impl Future<Output = Option<rfd::FileHandle>> + 'static, picked: Picked) {
        slint::spawn_local(async move {
            picked(file.await.map(|file| file.path().to_owned()));
        })
        .expect("the event loop is running");
    }
}

impl Dialogs for NativeDialogs {
    fn pick_open(&self, window: &slint::Window, picked: Picked) {
        Self::wait(Self::dialog(window).pick_file(), picked);
    }

    fn pick_save(&self, window: &slint::Window, current: Option<&Path>, picked: Picked) {
        let mut dialog = Self::dialog(window);
        let mut name = format!("{UNTITLED}{EXTENSION}");
        if let Some(current) = current {
            if let Some(directory) = current.parent() {
                dialog = dialog.set_directory(directory);
            }
            if let Some(file) = current.file_name() {
                name = file.to_string_lossy().into_owned();
            }
        }
        Self::wait(dialog.set_file_name(name).save_file(), picked);
    }

    fn pick_export(&self, window: &slint::Window, current: Option<&Path>, picked: Picked) {
        let mut dialog = rfd::AsyncFileDialog::new()
            .add_filter("Script SQL", &["sql"])
            .set_parent(&window.window_handle())
            .set_file_name("modele.sql");
        if let Some(directory) = current.and_then(Path::parent) {
            dialog = dialog.set_directory(directory);
        }
        Self::wait(dialog.save_file(), picked);
    }
}

/// What may discard the current model.
#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Quit,
}

/// The question being asked.
enum Question {
    /// Save before doing this?
    Unsaved(Action),
    /// Overwrite a file that the save dialog did not ask about?
    Replace(PathBuf, Option<Action>),
    /// Overwrite what another program did to the file of the model?
    Overwrite(PathBuf, FileState, Option<Action>),
    Failure,
}

#[derive(Default)]
struct Document {
    path: Option<PathBuf>,
    /// What the file held when it was last read or written here.
    content: String,
    question: Option<Question>,
    /// A file dialog is open.
    picking: bool,
}

pub struct Files {
    window: slint::Weak<MainWindow>,
    state: Rc<RefCell<(Controller, View)>>,
    dialogs: Rc<dyn Dialogs>,
    document: RefCell<Document>,
}

impl Files {
    /// Act on the controller, then show the result.
    fn update<T>(&self, action: impl FnOnce(&mut Controller) -> T) -> Option<T> {
        let window = self.window.upgrade()?;
        let (ref mut controller, ref mut view) = *self.state.borrow_mut();
        let result = action(controller);
        view.refresh(&window, controller);
        Some(result)
    }

    /// Show another model, with nothing left of the previous one.
    fn replace(&self, model: Model) {
        if let Some(window) = self.window.upgrade() {
            window.invoke_reset_ui();
            let documents = window.global::<Documents>();
            documents.set_view(0);
            documents.set_notice(Default::default());
        }
        self.update(|c| c.open(model));
    }

    /// Show the file name and the open question, if any.
    fn show(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let document = self.document.borrow();
        window.set_document_title(document_name(document.path.as_deref()).into());
        let (text, choices): (String, &[&str]) = match &document.question {
            None => (String::new(), &[]),
            Some(Question::Unsaved(_)) => (
                format!(
                    "Enregistrer les modifications de « {} » ?",
                    document_name(document.path.as_deref())
                ),
                &["Enregistrer", "Ne pas enregistrer", "Annuler"],
            ),
            Some(Question::Replace(path, _)) => (
                format!(
                    "Le fichier « {} » existe déjà. Le remplacer ?",
                    document_name(Some(path))
                ),
                &["Remplacer", "Annuler"],
            ),
            Some(Question::Overwrite(path, state, _)) => {
                let (what, question) = match state {
                    FileState::Deleted => ("supprimé ou déplacé", "Le recréer ?"),
                    _ => ("modifié", "L'écraser ?"),
                };
                (
                    format!(
                        "Le fichier « {} » a été {what} par un autre programme depuis son \
                         ouverture ou son dernier enregistrement. {question}",
                        document_name(Some(path))
                    ),
                    &["Écraser", "Enregistrer sous", "Annuler"],
                )
            }
            // The text is already there.
            Some(Question::Failure) => (window.get_prompt_text().into(), &["OK"]),
        };
        window.set_prompt_text(text.into());
        let choices: Vec<SharedString> = choices.iter().map(|&c| c.into()).collect();
        window.set_prompt_choices(ModelRc::new(VecModel::from(choices)));
        window.set_blocked(document.question.is_some() || document.picking);
    }

    fn ask(&self, question: Question) {
        self.document.borrow_mut().question = Some(question);
        self.show();
    }

    fn fail(&self, text: String) {
        if let Some(window) = self.window.upgrade() {
            window.set_prompt_text(text.into());
        }
        self.ask(Question::Failure);
    }

    fn is_blocked(&self) -> bool {
        let document = self.document.borrow();
        document.question.is_some() || document.picking
    }

    /// Start an action, after asking about unsaved changes.
    fn request(self: &Rc<Self>, action: Action) {
        if self.is_blocked() {
            return;
        }
        let modified = self.update(|c| {
            c.commit_draft();
            c.is_modified()
        });
        match modified {
            Some(true) => self.ask(Question::Unsaved(action)),
            Some(false) => self.perform(action),
            None => {}
        }
    }

    fn perform(self: &Rc<Self>, action: Action) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        match action {
            Action::New => {
                self.replace(Model::new());
                self.document.borrow_mut().path = None;
                self.show();
            }
            Action::Open => {
                self.document.borrow_mut().picking = true;
                self.show();
                let files = self.clone();
                self.dialogs.pick_open(
                    window.window(),
                    Box::new(move |path| {
                        files.document.borrow_mut().picking = false;
                        match path {
                            Some(path) => files.load(path),
                            None => files.show(),
                        }
                    }),
                );
            }
            Action::Quit => {
                // Nothing left to lose: a failure only means no loop runs.
                let _ = window.hide();
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// The current model stays if the file cannot be read.
    fn load(&self, path: PathBuf) {
        let loaded = fs::read_to_string(&path)
            .map_err(PersistenceError::from)
            .and_then(|content| Ok((Model::from_json(&content)?, content)));
        match loaded {
            Ok((model, content)) => {
                self.replace(model);
                let mut document = self.document.borrow_mut();
                document.path = Some(path);
                document.content = content;
                drop(document);
                self.show();
            }
            Err(error) => self.fail(format!(
                "Impossible d'ouvrir « {} » : {}.",
                document_name(Some(&path)),
                explain(&error)
            )),
        }
    }

    /// Save to the file of the model, then go on with `then`.
    fn save(self: &Rc<Self>, then: Option<Action>) {
        let path = self.document.borrow().path.clone();
        match path {
            Some(path) => {
                let state = file_state(&path, self.document.borrow().content.as_bytes());
                match state {
                    Ok(FileState::Unchanged) => self.write(path, then),
                    Ok(state) => self.ask(Question::Overwrite(path, state, then)),
                    Err(error) => self.fail_to_save(&path, &error.into()),
                }
            }
            None => self.save_as(then),
        }
    }

    /// Whether `path` is the file of the model, changed by something else. The
    /// file dialog cannot know that replacing it loses those changes.
    fn changed_outside(&self, path: &Path) -> bool {
        let document = self.document.borrow();
        let current = document.path.as_deref().is_some_and(|current| {
            current == path
                || matches!(
                    (fs::canonicalize(current), fs::canonicalize(path)),
                    (Ok(left), Ok(right)) if left == right
                )
        });
        current
            && matches!(
                file_state(path, document.content.as_bytes()),
                Ok(FileState::Changed)
            )
    }

    fn save_as(self: &Rc<Self>, then: Option<Action>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        self.document.borrow_mut().picking = true;
        self.show();
        let current = self.document.borrow().path.clone();
        let files = self.clone();
        self.dialogs.pick_save(
            window.window(),
            current.as_deref(),
            Box::new(move |picked| {
                files.document.borrow_mut().picking = false;
                // Cancelling also cancels what was to follow.
                let Some(picked) = picked else {
                    return files.show();
                };
                let path = with_extension(&picked);
                if files.changed_outside(&path) {
                    files.ask(Question::Overwrite(path, FileState::Changed, then));
                } else if path != picked && path.exists() {
                    files.ask(Question::Replace(path, then));
                } else {
                    files.write(path, then);
                }
            }),
        );
    }

    fn write(self: &Rc<Self>, path: PathBuf, then: Option<Action>) {
        let saved = self.update(|c| {
            c.commit_draft();
            let saved = c.model().to_json().and_then(|content| {
                replace_file(&path, content.as_bytes())?;
                Ok(content)
            });
            if saved.is_ok() {
                c.mark_saved();
            }
            saved
        });
        match saved {
            Some(Ok(content)) => {
                let mut document = self.document.borrow_mut();
                document.path = Some(path);
                document.content = content;
                drop(document);
                self.show();
                if let Some(action) = then {
                    self.perform(action);
                }
            }
            Some(Err(error)) => self.fail_to_save(&path, &error),
            None => {}
        }
    }

    fn fail_to_save(&self, path: &Path, error: &PersistenceError) {
        self.fail(format!(
            "Impossible d'enregistrer « {} » : {}.",
            document_name(Some(path)),
            explain(error)
        ));
    }

    fn save_requested(self: &Rc<Self>) {
        if !self.is_blocked() {
            self.update(Controller::commit_draft);
            self.save(None);
        }
    }

    fn save_as_requested(self: &Rc<Self>) {
        if !self.is_blocked() {
            self.update(Controller::commit_draft);
            self.save_as(None);
        }
    }

    /// Ask where to write the SQL script shown, then write it.
    fn export(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if self.is_blocked() {
            return;
        }
        let script = window.global::<Documents>().get_script();
        self.document.borrow_mut().picking = true;
        self.show();
        let current = self.document.borrow().path.clone();
        let files = self.clone();
        self.dialogs.pick_export(
            window.window(),
            current.as_deref(),
            Box::new(move |picked| {
                files.document.borrow_mut().picking = false;
                files.show();
                let (Some(path), Some(window)) = (picked, files.window.upgrade()) else {
                    return;
                };
                let notice = write_script(&path, &script);
                window.global::<Documents>().set_notice(notice.into());
            }),
        );
    }

    fn answer(self: &Rc<Self>, choice: i32) {
        let Some(question) = self.document.borrow_mut().question.take() else {
            return;
        };
        self.show();
        match (question, choice) {
            (Question::Unsaved(action), 0) => self.save(Some(action)),
            (Question::Unsaved(action), 1) => self.perform(action),
            (Question::Replace(path, then), 0) => self.write(path, then),
            (Question::Overwrite(path, _, then), 0) => self.write(path, then),
            (Question::Overwrite(_, _, then), 1) => self.save_as(then),
            _ => {}
        }
    }

    /// Whether the application may end now. If not, asks what is needed, once
    /// the caller has returned.
    #[cfg(any(target_os = "macos", test))]
    pub fn may_quit(self: &Rc<Self>) -> bool {
        if self.is_blocked() {
            return false;
        }
        // The state is busy only if the window is in the middle of an action.
        let Ok(mut state) = self.state.try_borrow_mut() else {
            return false;
        };
        state.0.commit_draft();
        let modified = state.0.is_modified();
        drop(state);
        if modified {
            let files = self.clone();
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                files.request(Action::Quit)
            });
        }
        !modified
    }
}

/// Makes the window handle files.
pub fn connect(
    window: &MainWindow,
    state: Rc<RefCell<(Controller, View)>>,
    dialogs: Rc<dyn Dialogs>,
) -> Rc<Files> {
    let files = Rc::new(Files {
        window: window.as_weak(),
        state,
        dialogs,
        document: RefCell::default(),
    });

    let shared = files.clone();
    window.on_new_document(move || shared.request(Action::New));
    let shared = files.clone();
    window.on_open_document(move || shared.request(Action::Open));
    let shared = files.clone();
    window.on_quit(move || shared.request(Action::Quit));
    let shared = files.clone();
    window.on_save_document(move || shared.save_requested());
    let shared = files.clone();
    window.on_save_document_as(move || shared.save_as_requested());
    let shared = files.clone();
    window.on_answer_prompt(move |choice| shared.answer(choice));
    let shared = files.clone();
    window
        .global::<Documents>()
        .on_export_script(move || shared.export());

    let shared = files.clone();
    window.window().on_close_requested(move || {
        if !shared.is_blocked()
            && shared.update(|c| {
                c.commit_draft();
                c.is_modified()
            }) == Some(false)
        {
            return CloseRequestResponse::HideWindow;
        }
        shared.request(Action::Quit);
        CloseRequestResponse::KeepWindowShown
    });

    files.show();
    files
}

/// Returns what to tell the user.
fn write_script(path: &Path, script: &str) -> String {
    match std::fs::write(path, script) {
        Ok(()) => format!("Script exporté dans {}", path.display()),
        Err(error) => format!("Export impossible : {error}"),
    }
}

fn document_name(path: Option<&Path>) -> String {
    path.and_then(Path::file_name).map_or_else(
        || UNTITLED.into(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Ends the name with [`EXTENSION`], completing a partial one.
fn with_extension(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(OsStr::to_str);
    let Some(name) = name else {
        return path.to_owned();
    };
    if name.ends_with(EXTENSION) {
        return path.to_owned();
    }
    let stem = name
        .strip_suffix(".neoloop")
        .or_else(|| name.strip_suffix(".json"))
        .unwrap_or(name);
    path.with_file_name(format!("{stem}{EXTENSION}"))
}

/// Why a file could not be read or written, in the words of the user.
fn explain(error: &PersistenceError) -> String {
    match error {
        PersistenceError::Io(error) => match error.kind() {
            io::ErrorKind::NotFound => "le fichier ou le dossier n'existe pas".into(),
            io::ErrorKind::PermissionDenied => "l'accès est refusé".into(),
            io::ErrorKind::InvalidData => "ce n'est pas un fichier texte".into(),
            _ => error.to_string(),
        },
        PersistenceError::Malformed(error) => format!(
            "ce n'est pas un modèle NeoLoop valide (ligne {}, colonne {})",
            error.line(),
            error.column()
        ),
        PersistenceError::UnsupportedVersion(version) => {
            format!("la version {version} du format n'est pas prise en charge")
        }
        PersistenceError::DanglingReference(_) => {
            "le modèle fait référence à un objet qui n'existe pas".into()
        }
        PersistenceError::SharedAttribute => "un attribut appartient à plusieurs objets".into(),
        PersistenceError::BinaryCif => {
            "une CIF porte sur une association de moins de trois pattes".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_is_written_to_the_chosen_file() {
        let path = std::env::temp_dir().join(format!("neoloop-{}.sql", std::process::id()));

        let notice = write_script(&path, "CREATE TABLE t ();\n");

        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "CREATE TABLE t ();\n"
        );
        assert!(notice.starts_with("Script exporté"));
        std::fs::remove_file(path).unwrap();
        assert!(write_script(Path::new(""), "").starts_with("Export impossible"));
    }

    #[test]
    fn a_saved_file_always_ends_with_the_extension() {
        for (picked, expected) in [
            ("/tmp/a.neoloop.json", "/tmp/a.neoloop.json"),
            ("/tmp/a", "/tmp/a.neoloop.json"),
            ("/tmp/a.json", "/tmp/a.neoloop.json"),
            ("/tmp/a.neoloop", "/tmp/a.neoloop.json"),
            ("/tmp/v1.2", "/tmp/v1.2.neoloop.json"),
        ] {
            assert_eq!(with_extension(Path::new(picked)), Path::new(expected));
        }
    }
}
