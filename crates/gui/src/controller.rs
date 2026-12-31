//! Turns what the user does in the window into commands on the model. It holds
//! no window, so that it can be tested.

mod associations;

pub use associations::{AssociationData, CifData, LegData};

use std::rc::Rc;

use layout::{AutoLayout, Object, Size};
use neoloop_core::{
    AddAssociationAttribute, AddAttribute, AddEntity, AssociationId, Attribute, AttributeId,
    Command, CommandError, DataType, Editor, EntityId, IntegerWidth, Model, MoveAttribute,
    MoveEntity, Position, RemoveAssociation, RemoveAttribute, RemoveEntity, RenameAssociation,
    RenameEntity, SetCif, SetRole, TextProperties, UpdateAttribute, Warning,
};

use crate::geometry::{self, Measure};

/// The types that can be chosen, under the names Looping users know.
pub const TYPE_NAMES: [&str; 15] = [
    "Variable",
    "Fixe",
    "Volumineux",
    "Réel",
    "Monétaire",
    "Compteur",
    "Booléen",
    "Entier",
    "Décimal",
    "Date",
    "Heure",
    "Date/Heure",
    "JSON",
    "Géométrique",
    "Géographique",
];

pub const INTEGER_SIZES: [IntegerWidth; 4] = [
    IntegerWidth::Bits8,
    IntegerWidth::Bits16,
    IntegerWidth::Bits32,
    IntegerWidth::Bits64,
];

/// Rank of a type in [`TYPE_NAMES`]. `Tableau` and `Libre` cannot be chosen.
fn type_index(data_type: &DataType) -> Option<usize> {
    Some(match data_type {
        DataType::Variable(_) => 0,
        DataType::Fixed(_) => 1,
        DataType::LongText => 2,
        DataType::Real => 3,
        DataType::Monetary => 4,
        DataType::Counter => 5,
        DataType::Boolean => 6,
        DataType::Integer(_) => 7,
        DataType::Decimal { .. } => 8,
        DataType::Date => 9,
        DataType::Time => 10,
        DataType::DateTime => 11,
        DataType::JSON => 12,
        DataType::Geometry => 13,
        DataType::Geography => 14,
        DataType::Array(_) | DataType::Free(_) => return None,
    })
}

/// The type chosen at `index`, with default parameters. Changing between
/// `Variable` and `Fixe` keeps the length and the collation.
fn chosen_type(index: usize, current: &DataType) -> Option<DataType> {
    let text = || match current {
        DataType::Variable(text) | DataType::Fixed(text) => text.clone(),
        _ => TextProperties {
            length: Some(50),
            collation: None,
        },
    };
    Some(match index {
        0 => DataType::Variable(text()),
        1 => DataType::Fixed(text()),
        2 => DataType::LongText,
        3 => DataType::Real,
        4 => DataType::Monetary,
        5 => DataType::Counter,
        6 => DataType::Boolean,
        7 => DataType::Integer(IntegerWidth::Bits32),
        8 => DataType::Decimal {
            precision: 15,
            scale: 2,
        },
        9 => DataType::Date,
        10 => DataType::Time,
        11 => DataType::DateTime,
        12 => DataType::JSON,
        13 => DataType::Geometry,
        14 => DataType::Geography,
        _ => return None,
    })
}

/// A type parameter typed in a field.
#[derive(Clone, Copy)]
pub enum Parameter {
    Length,
    Precision,
    Scale,
}

/// The parameters a type has, as the panel shows them.
#[derive(Clone, Debug, PartialEq)]
pub enum Parameters {
    None,
    /// Empty when the length is unbounded.
    Length(String),
    /// Rank in [`INTEGER_SIZES`].
    Size(usize),
    Decimal {
        precision: u8,
        scale: u8,
    },
}

#[derive(PartialEq)]
pub struct AttributeData {
    pub name: String,
    pub type_name: String,
    /// Rank in [`TYPE_NAMES`], none for a type that cannot be edited.
    pub type_index: Option<usize>,
    pub parameters: Parameters,
    pub identifier: bool,
    pub nullable: bool,
    pub unique: bool,
    /// Just added: its name is to be typed.
    pub fresh: bool,
}

#[derive(PartialEq)]
pub struct EntityData {
    pub name: String,
    pub position: Position,
    pub width: f32,
    pub attributes: Vec<AttributeData>,
    pub warnings: Vec<&'static str>,
}

/// What a typed text is for.
#[derive(Clone, Copy)]
enum Target {
    Entity(EntityId),
    Attribute(AttributeId),
    Parameter(AttributeId, Parameter),
    Association(AssociationId),
    Role(AssociationId, usize),
}

/// What the next click on an entity completes.
#[derive(Clone, Copy)]
enum Linking {
    /// A new association, from the first entity clicked.
    From(EntityId),
    /// One more leg of an association.
    Leg(AssociationId),
    /// The target of a CIF of an association.
    Cif(AssociationId),
}

#[derive(Default)]
pub struct Controller {
    editor: Editor,
    selected: Option<EntityId>,
    /// At most one of this and `selected` is set.
    selected_association: Option<AssociationId>,
    /// The targeted leg of the CIF selected on the selected association.
    selected_cif: Option<usize>,
    linking: Option<Linking>,
    last_association_number: u32,
    /// A text being typed. It keeps the object it was typed for, since the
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
    /// The revision of the model that the file holds.
    saved: u64,
    /// Measures the texts of the cards. Without a window, cards keep their
    /// minimum width.
    measure: Option<Rc<Measure>>,
}

/// Screen coordinates are floats, the model keeps integers.
fn position(x: f32, y: f32) -> Position {
    Position {
        x: x.round().max(0.0) as i32,
        y: y.round().max(0.0) as i32,
    }
}

impl Controller {
    /// Start over on another model, saved as it is, with an empty history.
    pub fn open(&mut self, model: Model) {
        *self = Self {
            editor: Editor::new(model),
            stamp: self.stamp + 1,
            measure: self.measure.take(),
            ..Self::default()
        };
    }

    pub fn set_measure(&mut self, measure: Rc<Measure>) {
        self.measure = Some(measure);
    }

    fn measure(&self) -> &Measure {
        self.measure.as_deref().unwrap_or(&|_, _| 0.0)
    }

    fn entity_width(&self, id: EntityId) -> f32 {
        let model = self.editor.model();
        let entity = &model.entities[id];
        let attributes: Vec<_> = entity
            .attributes
            .iter()
            .filter_map(|&id| model.attributes.get(id))
            .map(|a| {
                (
                    a.conceptual_name.as_str(),
                    type_name(&a.data_type),
                    a.is_identifier,
                )
            })
            .collect();
        let attributes = attributes.iter().map(|(n, t, i)| (*n, t.as_str(), *i));
        geometry::entity_width(self.measure(), &entity.name, attributes)
    }

    pub fn model(&self) -> &Model {
        self.editor.model()
    }

    pub fn revision(&self) -> u64 {
        self.editor.revision()
    }

    pub fn is_modified(&self) -> bool {
        self.editor.revision() != self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.editor.revision();
    }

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
            .iter()
            .map(|(id, entity)| EntityData {
                warnings: model.entity_warnings(id).iter().map(warning).collect(),
                name: entity.name.clone(),
                position: entity.position,
                width: self.entity_width(id),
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
        self.cancel_adding_leg();
        self.selected = self.id_at(index);
        self.selected_association = None;
        self.selected_cif = None;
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

    /// The attributes of the selected entity or association.
    fn selected_attributes(&self) -> Option<&[AttributeId]> {
        let model = self.editor.model();
        match self.selected_association {
            Some(id) => Some(&model.associations.get(id)?.attributes),
            None => Some(&model.entities.get(self.selected?)?.attributes),
        }
    }

    fn attribute_at(&self, index: i32) -> Option<AttributeId> {
        let rank = usize::try_from(index).ok()?;
        self.selected_attributes()?.get(rank).copied()
    }

    /// The first attribute of an entity is its identifier. An association has
    /// none.
    pub fn add_attribute(&mut self) {
        self.commit_draft();
        let model = self.editor.model();
        let Some(listed) = self.selected_attributes() else {
            return;
        };
        let first = self.selected.is_some() && listed.is_empty();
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
        self.added = match (self.selected_association, self.selected) {
            (Some(id), _) => self.execute(AddAssociationAttribute::new(id, attribute)),
            (None, Some(id)) => self.execute(AddAttribute::new(id, attribute)),
            (None, None) => None,
        };
    }

    pub fn delete_attribute(&mut self, index: i32) {
        // Found first: applying the draft does not change the order.
        let id = self.attribute_at(index);
        self.commit_draft();
        if let Some(id) = id {
            self.execute(RemoveAttribute::new(id));
            // The rows below now show other attributes.
            self.stamp += 1;
        }
    }

    /// Move an attribute one rank up (-1) or down (1).
    pub fn move_attribute(&mut self, index: i32, offset: i32) {
        self.commit_draft();
        let Some(id) = self.attribute_at(index) else {
            return;
        };
        // The button that would leave the list is disabled.
        if self.attribute_at(index + offset).is_some() {
            self.execute(MoveAttribute::new(id, (index + offset) as usize));
            self.stamp += 1;
        }
    }

    /// Change the attribute at `index`. Nothing is recorded if it stays as is.
    fn change_attribute(&mut self, index: i32, change: impl FnOnce(&mut Attribute)) {
        self.commit_draft();
        if let Some(id) = self.attribute_at(index) {
            self.update_attribute(id, change);
        }
    }

    fn update_attribute(&mut self, id: AttributeId, change: impl FnOnce(&mut Attribute)) {
        let Some(current) = self.editor.model().attributes.get(id) else {
            return;
        };
        let mut attribute = current.clone();
        change(&mut attribute);
        if attribute != *current {
            self.execute(UpdateAttribute::new(id, attribute));
        }
    }

    /// An identifier stops being nullable, and stays so if it is unchecked.
    pub fn set_identifier(&mut self, index: i32, identifier: bool) {
        self.change_attribute(index, |attribute| {
            attribute.is_identifier = identifier;
            attribute.is_nullable &= !identifier;
        });
    }

    pub fn set_nullable(&mut self, index: i32, nullable: bool) {
        self.change_attribute(index, |attribute| attribute.is_nullable = nullable);
    }

    pub fn set_unique(&mut self, index: i32, unique: bool) {
        self.change_attribute(index, |attribute| attribute.is_unique = unique);
    }

    /// Choose a type by its rank in [`TYPE_NAMES`].
    pub fn set_type(&mut self, index: i32, choice: i32) {
        self.change_attribute(index, |attribute| {
            // Choosing the same type again keeps its parameters.
            if let Ok(choice) = usize::try_from(choice)
                && type_index(&attribute.data_type) != Some(choice)
                && let Some(data_type) = chosen_type(choice, &attribute.data_type)
            {
                attribute.data_type = data_type;
            }
        });
    }

    /// Choose an integer size by its rank in [`INTEGER_SIZES`].
    pub fn set_integer_size(&mut self, index: i32, choice: i32) {
        let size = usize::try_from(choice)
            .ok()
            .and_then(|choice| INTEGER_SIZES.get(choice));
        self.change_attribute(index, |attribute| {
            if let (DataType::Integer(width), Some(size)) = (&mut attribute.data_type, size) {
                *width = size.clone();
            }
        });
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
        self.selected_association = None;
        self.selected_cif = None;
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

    /// Organise the whole diagram, with cards of the size they are drawn at.
    pub fn auto_layout(&mut self) {
        self.commit_draft();
        let model = self.editor.model();
        let command = AutoLayout::with_sizes(model, |object| match object {
            Object::Entity(id) => Size {
                width: self.entity_width(id),
                height: layout::card_height(model.entities[id].attributes.len()),
            },
            Object::Association(id) => {
                let association = &model.associations[id];
                Size {
                    width: self.association_width(association),
                    height: layout::card_height(association.attributes.len()),
                }
            }
        });
        // Organising twice must not fill the history.
        if !command.is_noop(model) {
            self.execute(command);
        }
    }

    pub fn draft_name(&mut self, name: &str) {
        let entity = self.selected.map(Target::Entity);
        let association = self.selected_association.map(Target::Association);
        self.draft = entity.or(association).map(|t| (t, name.to_owned()));
    }

    pub fn draft_attribute_name(&mut self, index: i32, name: &str) {
        self.draft = self
            .attribute_at(index)
            .map(|id| (Target::Attribute(id), name.to_owned()));
    }

    pub fn draft_parameter(&mut self, index: i32, parameter: Parameter, text: &str) {
        self.draft = self
            .attribute_at(index)
            .map(|id| (Target::Parameter(id, parameter), text.to_owned()));
    }

    /// Apply the text being typed, if any.
    pub fn commit_draft(&mut self) {
        let Some((target, text)) = self.draft.take() else {
            return;
        };
        let name = text.trim();
        match target {
            Target::Entity(id) => {
                let model = self.editor.model();
                if model.entities.get(id).is_some_and(|e| e.name != name) {
                    self.execute(RenameEntity::new(id, name));
                }
            }
            Target::Attribute(id) => self.update_attribute(id, |attribute| {
                attribute.conceptual_name = name.to_owned();
            }),
            Target::Parameter(id, parameter) => {
                self.update_attribute(id, |attribute| {
                    set_parameter(&mut attribute.data_type, parameter, name);
                });
                // Show the value as the model holds it, "050" as "50".
                self.stamp += 1;
            }
            Target::Association(id) => {
                let model = self.editor.model();
                if model.associations.get(id).is_some_and(|a| a.name != name) {
                    self.execute(RenameAssociation::new(id, name));
                }
            }
            Target::Role(id, leg) => {
                let model = self.editor.model();
                let current = model.associations.get(id).and_then(|a| a.legs.get(leg));
                if current.is_some_and(|l| l.role.as_deref().unwrap_or_default() != name) {
                    self.execute(SetRole::new(id, leg, name));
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
        // A selected CIF is deleted alone.
        if let Some(leg) = self.selected_cif.take()
            && let Some(id) = self.selected_association
        {
            let _ = self.editor.execute(SetCif::new(id, leg, false));
        } else if let Some(id) = self.selected_association.take() {
            let _ = self.editor.execute(RemoveAssociation::new(id));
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
        self.linking = None;
        self.selected_cif = None;
        self.editor.undo();
        self.stamp += 1;
    }

    pub fn redo(&mut self) {
        self.commit_draft();
        self.added = None;
        self.message = None;
        self.linking = None;
        self.selected_cif = None;
        self.editor.redo();
        self.stamp += 1;
    }
}

/// Text that is not a number becomes 0, which the model refuses.
fn set_parameter(data_type: &mut DataType, parameter: Parameter, text: &str) {
    let small = || text.parse().unwrap_or(0);
    match (data_type, parameter) {
        (DataType::Variable(properties) | DataType::Fixed(properties), Parameter::Length) => {
            properties.length = Some(text.parse().unwrap_or(0));
        }
        (DataType::Decimal { precision, .. }, Parameter::Precision) => *precision = small(),
        (DataType::Decimal { scale, .. }, Parameter::Scale) => *scale = small(),
        // The type changed since the text was typed.
        _ => {}
    }
}

fn parameters(data_type: &DataType) -> Parameters {
    match data_type {
        DataType::Variable(text) | DataType::Fixed(text) => Parameters::Length(
            text.length
                .map(|length| length.to_string())
                .unwrap_or_default(),
        ),
        DataType::Integer(width) => Parameters::Size(
            INTEGER_SIZES
                .iter()
                .position(|size| size == width)
                .expect("every size is listed"),
        ),
        &DataType::Decimal { precision, scale } => Parameters::Decimal { precision, scale },
        _ => Parameters::None,
    }
}

fn attribute_data(attribute: &Attribute) -> AttributeData {
    AttributeData {
        name: attribute.conceptual_name.clone(),
        type_name: type_name(&attribute.data_type),
        type_index: type_index(&attribute.data_type),
        parameters: parameters(&attribute.data_type),
        identifier: attribute.is_identifier,
        nullable: attribute.is_nullable,
        unique: attribute.is_unique,
        fresh: false,
    }
}

fn warning(warning: &Warning) -> &'static str {
    match warning {
        Warning::MissingIdentifier => "Cette entité n'a pas d'identifiant.",
        Warning::NoAssociation => "Cette entité ne participe à aucune association.",
        Warning::MissingRole => {
            "Entité liée plusieurs fois : nommez le rôle de chacune de ses pattes."
        }
        Warning::DuplicateRole => {
            "Les pattes d'une même entité doivent avoir des rôles différents."
        }
        Warning::MaxOneLeg => {
            "Patte à cardinalité maximale 1 : cette association doit être décomposée en associations plus petites."
        }
        Warning::RedundantCif => {
            "CIF redondante : une patte à cardinalité maximale 1 détermine déjà sa cible."
        }
        Warning::MisplacedAttributes => {
            "Avec une patte 0,1 ou 1,1, ces attributs appartiennent à son entité."
        }
    }
}

fn explain(error: &CommandError) -> &'static str {
    match error {
        CommandError::EmptyName => "Le nom ne peut pas être vide.",
        CommandError::DuplicateName => "Ce nom est déjà utilisé dans le modèle.",
        CommandError::NullableIdentifier => "Un identifiant ne peut pas être NULL.",
        CommandError::InvalidLength => "La longueur doit être comprise entre 1 et 65535.",
        CommandError::InvalidDecimal => {
            "Précision : 1 à 65. Échelle : 2 à 14, sans dépasser la précision."
        }
        CommandError::IdentificationNotOneOne => {
            "L'identification relative ne s'applique qu'à une patte 1,1."
        }
        CommandError::IdentificationCycle => {
            "Une identification relative ne peut pas former de cycle."
        }
        CommandError::AssociationIdentifier => "Une association n'a pas d'identifiant.",
        CommandError::TooFewLegs => "Une association relie au moins deux pattes.",
        CommandError::IdentificationNotBinary => {
            "L'identification relative ne s'applique qu'à une association à deux pattes."
        }
        CommandError::IdentifyingAssociation => "Retirez d'abord l'identification relative.",
        CommandError::CifOnBinary => {
            "Sur une association binaire, la cardinalité 1 exprime déjà la dépendance."
        }
        _ => "Cette action n'est pas possible.",
    }
}

/// The names Looping users know.
pub fn type_name(data_type: &DataType) -> String {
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

    fn with_two_attributes() -> Controller {
        let mut controller = Controller::default();
        controller.create_entity(0.0, 0.0);
        controller.add_attribute();
        controller.add_attribute();
        controller
    }

    fn attribute(controller: &Controller, index: usize) -> AttributeData {
        controller.entities().remove(0).attributes.remove(index)
    }

    fn choice(name: &str) -> i32 {
        TYPE_NAMES.iter().position(|&n| n == name).unwrap() as i32
    }

    #[test]
    fn every_listed_type_can_be_chosen() {
        let mut controller = with_two_attributes();
        for (index, name) in TYPE_NAMES.iter().enumerate().rev() {
            controller.set_type(1, index as i32);
            let chosen = attribute(&controller, 1);
            assert_eq!(chosen.type_index, Some(index));
            assert!(chosen.type_name.starts_with(name));
        }
    }

    #[test]
    fn choosing_a_type_is_one_command_and_keeps_a_length() {
        let mut controller = with_two_attributes();
        controller.draft_parameter(1, Parameter::Length, "80");
        controller.set_type(1, choice("Fixe"));
        assert_eq!(attribute(&controller, 1).type_name, "Fixe(80)");

        controller.set_type(1, choice("Fixe"));
        controller.undo();
        assert_eq!(attribute(&controller, 1).type_name, "Variable(80)");
        controller.undo();
        assert_eq!(attribute(&controller, 1).type_name, "Variable(50)");
    }

    #[test]
    fn parameters_are_applied_or_refused_with_a_reason() {
        let mut controller = with_two_attributes();
        for text in ["0", "70000", "", "abc"] {
            let stamp = controller.stamp();
            controller.draft_parameter(1, Parameter::Length, text);
            controller.commit_draft();
            assert_eq!(attribute(&controller, 1).type_name, "Variable(50)");
            assert!(controller.message().contains("longueur"));
            assert_ne!(controller.stamp(), stamp);
        }

        controller.set_type(1, choice("Décimal"));
        controller.draft_parameter(1, Parameter::Precision, "10");
        controller.commit_draft();
        controller.draft_parameter(1, Parameter::Scale, "4");
        controller.commit_draft();
        assert_eq!(attribute(&controller, 1).type_name, "Décimal(10,4)");
        controller.draft_parameter(1, Parameter::Precision, "3");
        controller.commit_draft();
        assert_eq!(attribute(&controller, 1).type_name, "Décimal(10,4)");
        assert!(controller.message().contains("Précision"));

        controller.set_type(1, choice("Entier"));
        controller.set_integer_size(1, 3);
        assert_eq!(attribute(&controller, 1).type_name, "Entier 64");
    }

    #[test]
    fn a_typed_parameter_goes_to_its_attribute_after_a_selection_change() {
        let mut controller = with_two_attributes();
        controller.draft_parameter(1, Parameter::Length, "12");

        controller.select(-1);

        assert_eq!(attribute(&controller, 1).type_name, "Variable(12)");
    }

    #[test]
    fn options_can_be_changed_and_an_identifier_stays_not_null() {
        let mut controller = with_two_attributes();
        controller.set_unique(1, true);
        controller.set_nullable(1, false);
        let second = attribute(&controller, 1);
        assert!(second.unique && !second.nullable);

        controller.set_nullable(0, true);
        assert!(!attribute(&controller, 0).nullable);
        assert!(controller.message().contains("NULL"));
    }

    #[test]
    fn attributes_move_up_and_down_and_undo_restores_the_order() {
        let mut controller = with_two_attributes();
        let stamp = controller.stamp();
        controller.move_attribute(1, -1);
        assert_eq!(names(&controller), ["attribut_2", "attribut_1"]);
        assert_ne!(controller.stamp(), stamp);

        controller.move_attribute(0, -1);
        controller.move_attribute(1, 1);
        controller.undo();
        assert_eq!(names(&controller), ["attribut_1", "attribut_2"]);
    }
}
