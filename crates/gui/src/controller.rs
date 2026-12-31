//! Turns what the user does in the window into commands on the model. It holds
//! no window, so that it can be tested.

use neoloop_core::{
    AddAttribute, AddEntity, Attribute, AttributeId, Command, CommandError, DataType, Editor,
    EntityId, IntegerWidth, MoveEntity, Position, RemoveAttribute, RemoveEntity, RenameEntity,
    TextProperties, UpdateAttribute,
};

#[derive(PartialEq)]
pub struct AttributeData {
    pub name: String,
    pub type_name: String,
    pub identifier: bool,
    /// Just added: its name is to be typed.
    pub fresh: bool,
}

#[derive(PartialEq)]
pub struct EntityData {
    pub name: String,
    pub position: Position,
    pub attributes: Vec<AttributeData>,
}

/// What a typed name is for.
#[derive(Clone, Copy)]
enum Target {
    Entity(EntityId),
    Attribute(AttributeId),
}

#[derive(Default)]
pub struct Controller {
    editor: Editor,
    selected: Option<EntityId>,
    /// A name being typed. It keeps the entity it was typed for, since the
    /// selection may change before it is applied.
    draft: Option<(Target, String)>,
    added: Option<AttributeId>,
    /// Why the last action was refused, in the words of the user.
    message: Option<&'static str>,
    /// Changes when the fields of the panel must be read again from the model.
    stamp: i32,
    /// The number of the last default name. It never goes back, so that a
    /// renamed or removed entity does not give its number to the next one.
    last_number: u32,
    last_attribute_number: u32,
}

/// Screen coordinates are floats, the model keeps integers.
fn position(x: f32, y: f32) -> Position {
    Position {
        x: x.round().max(0.0) as i32,
        y: y.round().max(0.0) as i32,
    }
}

impl Controller {
    /// The window refers to entities by their rank in this order.
    fn ids(&self) -> Vec<EntityId> {
        self.editor.model().entities.keys().collect()
    }

    fn id_at(&self, index: i32) -> Option<EntityId> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.ids().get(index).copied())
    }

    pub fn entities(&self) -> Vec<EntityData> {
        let model = self.editor.model();
        model
            .entities
            .values()
            .map(|entity| EntityData {
                name: entity.name.clone(),
                position: entity.position,
                attributes: entity
                    .attributes
                    .iter()
                    .filter_map(|&id| Some((id, model.attributes.get(id)?)))
                    .map(|(id, attribute)| AttributeData {
                        fresh: self.added == Some(id),
                        ..attribute_data(attribute)
                    })
                    .collect(),
            })
            .collect()
    }

    pub fn selected_index(&self) -> Option<usize> {
        let selected = self.selected?;
        self.ids().iter().position(|&id| id == selected)
    }

    pub fn select(&mut self, index: i32) {
        self.commit_draft();
        self.added = None;
        self.selected = self.id_at(index);
        self.stamp += 1;
    }

    pub fn message(&self) -> &str {
        self.message.unwrap_or_default()
    }

    pub fn stamp(&self) -> i32 {
        self.stamp
    }

    /// Run a command, and keep the reason if it is refused.
    fn execute<C: Command + 'static>(&mut self, command: C) -> Option<C::Output> {
        match self.editor.execute(command) {
            Ok(output) => {
                self.message = None;
                Some(output)
            }
            Err(error) => {
                self.message = Some(explain(&error));
                self.stamp += 1;
                None
            }
        }
    }

    fn attribute_at(&self, index: i32) -> Option<AttributeId> {
        let entity = self.editor.model().entities.get(self.selected?)?;
        entity.attributes.get(usize::try_from(index).ok()?).copied()
    }

    /// The first attribute of an entity is its identifier.
    pub fn add_attribute(&mut self) {
        self.commit_draft();
        let model = self.editor.model();
        let Some(entity) = self.selected else { return };
        let Some(first) = model.entities.get(entity).map(|e| e.attributes.is_empty()) else {
            return;
        };
        let (number, name) = (self.last_attribute_number + 1..)
            .map(|number| (number, format!("attribut_{number}")))
            .find(|(_, name)| {
                let mut all = model.attributes.values();
                all.all(|a| a.conceptual_name.to_lowercase() != *name)
            })
            .expect("there are more numbers than attributes");
        self.last_attribute_number = number;
        let data_type = if first {
            DataType::Counter
        } else {
            DataType::Variable(TextProperties {
                length: Some(50),
                collation: None,
            })
        };
        let attribute = Attribute {
            conceptual_name: name,
            logic_name: String::new(),
            data_type,
            is_nullable: !first,
            is_unique: false,
            is_identifier: first,
            complement: String::new(),
            comment: String::new(),
        };
        self.added = self.execute(AddAttribute::new(entity, attribute));
    }

    pub fn delete_attribute(&mut self, index: i32) {
        // Found first: applying the draft does not change the order.
        let id = self.attribute_at(index);
        self.commit_draft();
        if let Some(id) = id {
            self.execute(RemoveAttribute::new(id));
        }
    }

    /// An identifier stops being nullable, and stays so if it is unchecked.
    pub fn set_identifier(&mut self, index: i32, identifier: bool) {
        self.commit_draft();
        let Some(id) = self.attribute_at(index) else {
            return;
        };
        let mut attribute = self.editor.model().attributes[id].clone();
        if attribute.is_identifier != identifier {
            attribute.is_identifier = identifier;
            attribute.is_nullable &= !identifier;
            self.execute(UpdateAttribute::new(id, attribute));
        }
    }

    pub fn create_entity(&mut self, x: f32, y: f32) {
        self.commit_draft();
        let model = self.editor.model();
        let (number, name) = (self.last_number + 1..)
            .map(|number| (number, format!("Entité {number}")))
            .find(|(_, name)| model.entities.values().all(|e| e.name != *name))
            .expect("there are more numbers than entities");
        self.last_number = number;
        self.added = None;
        self.selected = self.execute(AddEntity::at(name, position(x, y)));
        self.stamp += 1;
    }

    pub fn move_entity(&mut self, index: i32, x: f32, y: f32) {
        self.commit_draft();
        let Some(id) = self.id_at(index) else { return };
        let target = position(x, y);
        // A click without a move must not fill the history.
        if self.editor.model().entities[id].position != target {
            self.execute(MoveEntity::new(id, target));
        }
    }

    pub fn draft_name(&mut self, name: &str) {
        self.draft = self
            .selected
            .map(|id| (Target::Entity(id), name.to_owned()));
    }

    pub fn draft_attribute_name(&mut self, index: i32, name: &str) {
        self.draft = self
            .attribute_at(index)
            .map(|id| (Target::Attribute(id), name.to_owned()));
    }

    /// Apply the name being typed, if any.
    pub fn commit_draft(&mut self) {
        let Some((target, name)) = self.draft.take() else {
            return;
        };
        let name = name.trim();
        let model = self.editor.model();
        match target {
            Target::Entity(id) => {
                if model.entities.get(id).is_some_and(|e| e.name != name) {
                    self.execute(RenameEntity::new(id, name));
                }
            }
            Target::Attribute(id) => {
                let Some(mut attribute) = model.attributes.get(id).cloned() else {
                    return;
                };
                if attribute.conceptual_name != name {
                    attribute.conceptual_name = name.to_owned();
                    self.execute(UpdateAttribute::new(id, attribute));
                }
            }
        }
    }

    pub fn delete_selected(&mut self) {
        self.commit_draft();
        if let Some(id) = self.selected.take() {
            // The selection may be an entity that an undo removed.
            let _ = self.editor.execute(RemoveEntity::new(id));
        }
    }

    pub fn can_undo(&self) -> bool {
        self.editor.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.editor.can_redo()
    }

    pub fn undo(&mut self) {
        self.commit_draft();
        self.added = None;
        self.message = None;
        self.editor.undo();
        self.stamp += 1;
    }

    pub fn redo(&mut self) {
        self.commit_draft();
        self.added = None;
        self.message = None;
        self.editor.redo();
        self.stamp += 1;
    }
}

fn attribute_data(attribute: &Attribute) -> AttributeData {
    AttributeData {
        name: attribute.conceptual_name.clone(),
        type_name: type_name(&attribute.data_type),
        identifier: attribute.is_identifier,
        fresh: false,
    }
}

fn explain(error: &CommandError) -> &'static str {
    match error {
        CommandError::EmptyName => "Le nom ne peut pas être vide.",
        CommandError::DuplicateName => "Ce nom est déjà utilisé dans le modèle.",
        CommandError::NullableIdentifier => "Un identifiant ne peut pas être NULL.",
        _ => "Cette action n'est pas possible.",
    }
}

/// The names Looping users know.
fn type_name(data_type: &DataType) -> String {
    let sized = |name: &str, length: Option<u32>| match length {
        Some(length) => format!("{name}({length})"),
        None => name.to_owned(),
    };
    match data_type {
        DataType::Variable(text) => sized("Variable", text.length),
        DataType::Fixed(text) => sized("Fixe", text.length),
        DataType::LongText => "Volumineux".into(),
        DataType::Integer(IntegerWidth::Bits8) => "Entier 8".into(),
        DataType::Integer(IntegerWidth::Bits16) => "Entier 16".into(),
        DataType::Integer(IntegerWidth::Bits32) => "Entier 32".into(),
        DataType::Integer(IntegerWidth::Bits64) => "Entier 64".into(),
        DataType::Decimal { precision, scale } => format!("Décimal({precision},{scale})"),
        DataType::Real => "Réel".into(),
        DataType::Monetary => "Monétaire".into(),
        DataType::Counter => "Compteur".into(),
        DataType::Boolean => "Booléen".into(),
        DataType::Date => "Date".into(),
        DataType::Time => "Heure".into(),
        DataType::DateTime => "Date/Heure".into(),
        DataType::Array(item) => format!("Tableau de {}", type_name(item)),
        DataType::JSON => "JSON".into(),
        DataType::Geometry => "Géométrique".into(),
        DataType::Geography => "Géographique".into(),
        DataType::Free(sql) => sql.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creating_an_entity_selects_it_and_names_it_uniquely() {
        let mut controller = Controller::default();
        controller.create_entity(10.4, 20.6);
        controller.create_entity(-5.0, 0.0);

        let entities = controller.entities();
        assert_eq!(entities[0].name, "Entité 1");
        assert_eq!(entities[0].position, Position { x: 10, y: 21 });
        assert_eq!(entities[1].name, "Entité 2");
        assert_eq!(entities[1].position, Position { x: 0, y: 0 });
        assert_eq!(controller.selected_index(), Some(1));
    }

    #[test]
    fn a_drag_is_one_command_and_a_click_is_none() {
        let mut controller = Controller::default();
        controller.create_entity(10.0, 10.0);
        controller.move_entity(0, 10.0, 10.0);
        controller.move_entity(0, 90.0, 50.0);

        controller.undo();
        assert_eq!(controller.entities()[0].position, Position { x: 10, y: 10 });
        controller.undo();
        assert!(controller.entities().is_empty());
        assert!(!controller.can_undo());
        assert!(controller.can_redo());
    }

    #[test]
    fn rename_and_delete_act_on_the_selection_and_can_be_undone() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.draft_name("  Client ");
        controller.commit_draft();
        assert_eq!(controller.entities()[0].name, "Client");

        controller.delete_selected();
        assert!(controller.entities().is_empty());
        assert_eq!(controller.selected_index(), None);

        controller.undo();
        assert_eq!(controller.entities()[0].name, "Client");
    }

    #[test]
    fn actions_without_a_target_do_nothing() {
        let mut controller = Controller::default();
        controller.select(3);
        controller.move_entity(-1, 1.0, 1.0);
        controller.draft_name("X");
        controller.commit_draft();
        controller.delete_selected();

        assert!(!controller.can_undo());
    }

    #[test]
    fn default_names_keep_counting_after_a_rename_or_a_removal() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.draft_name("Client");
        controller.create_entity(0.0, 0.0);
        controller.delete_selected();
        controller.create_entity(0.0, 0.0);

        let names: Vec<_> = controller.entities().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Client", "Entité 3"]);
    }

    #[test]
    fn a_typed_name_goes_to_its_entity_when_another_is_selected() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.create_entity(100.0, 0.0);
        controller.select(0);
        controller.draft_name("Client");

        controller.select(1);

        assert_eq!(controller.entities()[0].name, "Client");
        assert_eq!(controller.entities()[1].name, "Entité 2");
    }

    fn names(controller: &Controller) -> Vec<String> {
        let entity = &controller.entities()[0];
        entity.attributes.iter().map(|a| a.name.clone()).collect()
    }

    #[test]
    fn the_first_attribute_is_the_identifier() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.add_attribute();
        controller.add_attribute();

        let attributes = &controller.entities()[0].attributes;
        assert_eq!(attributes[0].type_name, "Compteur");
        assert!(attributes[0].identifier && !attributes[0].fresh);
        assert_eq!(attributes[1].type_name, "Variable(50)");
        assert!(!attributes[1].identifier && attributes[1].fresh);
    }

    #[test]
    fn default_attribute_names_keep_counting() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.add_attribute();
        controller.draft_attribute_name(0, "id_client");
        controller.add_attribute();

        assert_eq!(names(&controller), ["id_client", "attribut_2"]);
    }

    #[test]
    fn a_used_name_is_refused_with_a_reason() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.add_attribute();
        controller.add_attribute();
        let stamp = controller.stamp();

        controller.draft_attribute_name(1, "ATTRIBUT_1");
        controller.commit_draft();

        assert_eq!(names(&controller), ["attribut_1", "attribut_2"]);
        assert!(controller.message().contains("déjà utilisé"));
        assert_ne!(controller.stamp(), stamp);
    }

    #[test]
    fn attributes_are_renamed_marked_and_deleted() {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.add_attribute();
        controller.add_attribute();
        controller.draft_attribute_name(1, "email");

        controller.set_identifier(1, true);
        assert!(controller.entities()[0].attributes[1].identifier);
        controller.delete_attribute(0);
        assert_eq!(names(&controller), ["email"]);

        controller.undo();
        assert_eq!(names(&controller), ["attribut_1", "email"]);
    }
}
