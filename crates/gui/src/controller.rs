//! Turns what the user does in the window into commands on the model. It holds
//! no window, so that it can be tested.

use neoloop_core::{
    AddEntity, Attribute, DataType, Editor, EntityId, IntegerWidth, MoveEntity, Position,
    RemoveEntity, RenameEntity,
};

#[derive(PartialEq)]
pub struct AttributeData {
    pub name: String,
    pub type_name: String,
    pub identifier: bool,
}

#[derive(PartialEq)]
pub struct EntityData {
    pub name: String,
    pub position: Position,
    pub attributes: Vec<AttributeData>,
}

#[derive(Default)]
pub struct Controller {
    editor: Editor,
    selected: Option<EntityId>,
    /// A name being typed. It keeps the entity it was typed for, since the
    /// selection may change before it is applied.
    draft: Option<(EntityId, String)>,
    /// The number of the last default name. It never goes back, so that a
    /// renamed or removed entity does not give its number to the next one.
    last_number: u32,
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
                    .filter_map(|&id| model.attributes.get(id))
                    .map(attribute_data)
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
        self.selected = self.id_at(index);
    }

    pub fn create_entity(&mut self, x: f32, y: f32) {
        self.commit_draft();
        let model = self.editor.model();
        let (number, name) = (self.last_number + 1..)
            .map(|number| (number, format!("Entité {number}")))
            .find(|(_, name)| model.entities.values().all(|e| e.name != *name))
            .expect("there are more numbers than entities");
        self.last_number = number;
        self.selected = self
            .editor
            .execute(AddEntity::at(name, position(x, y)))
            .ok();
    }

    pub fn move_entity(&mut self, index: i32, x: f32, y: f32) {
        self.commit_draft();
        let Some(id) = self.id_at(index) else { return };
        let target = position(x, y);
        // A click without a move must not fill the history.
        if self.editor.model().entities[id].position != target {
            self.editor
                .execute(MoveEntity::new(id, target))
                .expect("the entity exists");
        }
    }

    pub fn draft_name(&mut self, name: &str) {
        self.draft = self.selected.map(|id| (id, name.to_owned()));
    }

    /// Rename the entity whose name was being typed, if any.
    pub fn commit_draft(&mut self) {
        let Some((id, name)) = self.draft.take() else {
            return;
        };
        let name = name.trim();
        let entity = self.editor.model().entities.get(id);
        if !name.is_empty() && entity.is_some_and(|e| e.name != name) {
            self.editor
                .execute(RenameEntity::new(id, name))
                .expect("the entity exists");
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
        self.editor.undo();
    }

    pub fn redo(&mut self) {
        self.commit_draft();
        self.editor.redo();
    }
}

fn attribute_data(attribute: &Attribute) -> AttributeData {
    AttributeData {
        name: attribute.conceptual_name.clone(),
        type_name: type_name(&attribute.data_type),
        identifier: attribute.is_identifier,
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
}
