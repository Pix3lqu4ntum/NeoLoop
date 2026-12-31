//! The arguments of the tools.

use neoloop_core::{Attribute, Cardinality, DataType, IntegerWidth, TextProperties};
use rmcp::schemars;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TypeName {
    /// Text of variable length (VARCHAR).
    Variable,
    /// Text of fixed length (CHAR).
    Fixed,
    LongText,
    Integer,
    Decimal,
    Real,
    Monetary,
    /// Auto-incremented integer, the usual type of an identifier.
    Counter,
    Boolean,
    Date,
    Time,
    Datetime,
    Json,
    Geometry,
    Geography,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttributeInput {
    /// Unique in the whole model, as in a Merise data dictionary.
    pub name: String,
    #[serde(rename = "type")]
    pub kind: TypeName,
    /// For `variable` and `fixed`, 50 by default.
    pub length: Option<u32>,
    /// For `decimal`, 15 by default.
    pub precision: Option<u8>,
    /// For `decimal`, 2 by default.
    pub scale: Option<u8>,
    /// For `integer`: 8, 16, 32 (default) or 64.
    pub bits: Option<u8>,
    /// Part of the identifier of its entity.
    #[serde(default)]
    pub identifier: bool,
    #[serde(default)]
    pub nullable: bool,
    #[serde(default)]
    pub unique: bool,
}

impl AttributeInput {
    pub fn into_attribute(self) -> Result<Attribute, String> {
        use TypeName as T;
        let text = matches!(self.kind, T::Variable | T::Fixed);
        let decimal = matches!(self.kind, T::Decimal);
        let misplaced = [
            ("length", self.length.is_some() && !text),
            ("precision", self.precision.is_some() && !decimal),
            ("scale", self.scale.is_some() && !decimal),
            (
                "bits",
                self.bits.is_some() && !matches!(self.kind, T::Integer),
            ),
        ];
        if let Some((parameter, _)) = misplaced.iter().find(|(_, misplaced)| *misplaced) {
            return Err(format!(
                "attribute `{}`: `{parameter}` does not apply to this type",
                self.name
            ));
        }
        let properties = || TextProperties {
            length: Some(self.length.unwrap_or(50)),
            collation: None,
        };
        let data_type = match self.kind {
            T::Variable => DataType::Variable(properties()),
            T::Fixed => DataType::Fixed(properties()),
            T::LongText => DataType::LongText,
            T::Integer => DataType::Integer(match self.bits.unwrap_or(32) {
                8 => IntegerWidth::Bits8,
                16 => IntegerWidth::Bits16,
                32 => IntegerWidth::Bits32,
                64 => IntegerWidth::Bits64,
                _ => {
                    return Err(format!(
                        "attribute `{}`: `bits` must be 8, 16, 32 or 64",
                        self.name
                    ));
                }
            }),
            T::Decimal => DataType::Decimal {
                precision: self.precision.unwrap_or(15),
                scale: self.scale.unwrap_or(2),
            },
            T::Real => DataType::Real,
            T::Monetary => DataType::Monetary,
            T::Counter => DataType::Counter,
            T::Boolean => DataType::Boolean,
            T::Date => DataType::Date,
            T::Time => DataType::Time,
            T::Datetime => DataType::DateTime,
            T::Json => DataType::JSON,
            T::Geometry => DataType::Geometry,
            T::Geography => DataType::Geography,
        };
        Ok(Attribute {
            conceptual_name: self.name,
            logic_name: String::new(),
            data_type,
            is_nullable: self.nullable,
            is_unique: self.unique,
            is_identifier: self.identifier,
            complement: String::new(),
            comment: String::new(),
        })
    }
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
pub enum CardinalityInput {
    #[serde(rename = "0,1")]
    ZeroOne,
    #[serde(rename = "1,1")]
    OneOne,
    #[serde(rename = "0,n")]
    ZeroMany,
    #[serde(rename = "1,n")]
    OneMany,
}

impl From<CardinalityInput> for Cardinality {
    fn from(cardinality: CardinalityInput) -> Self {
        match cardinality {
            CardinalityInput::ZeroOne => Self::ZeroOne,
            CardinalityInput::OneOne => Self::OneOne,
            CardinalityInput::ZeroMany => Self::ZeroMany,
            CardinalityInput::OneMany => Self::OneMany,
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LegInput {
    /// Name of an existing entity.
    pub entity: String,
    /// How many times an occurrence of this entity takes part.
    pub cardinality: CardinalityInput,
    /// Names this end, needed to tell the ends of a reflexive association apart.
    pub role: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Entity,
    Association,
    Attribute,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateEntity {
    pub name: String,
    #[serde(default)]
    pub attributes: Vec<AttributeInput>,
    /// Position on the diagram. A free place is chosen without it.
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddAttributeTo {
    /// Name of the entity or association receiving the attribute.
    pub owner: String,
    /// Needed only when an entity and an association share the name.
    pub owner_kind: Option<Kind>,
    pub attribute: AttributeInput,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAssociation {
    pub name: String,
    /// At least two. The same entity twice makes a reflexive association.
    pub legs: Vec<LegInput>,
    #[serde(default)]
    pub attributes: Vec<AttributeInput>,
    /// Relative identification: the name of the entity, on a 1,1 leg, that
    /// this association identifies.
    pub identifies: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub kind: Kind,
    pub name: String,
    pub new_name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Delete {
    pub kind: Kind,
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct New {
    /// Drop the changes that are not saved.
    #[serde(default)]
    pub discard_unsaved: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Open {
    /// Absolute path of a `.neoloop.json` file.
    pub path: String,
    /// Drop the changes to the current model that are not saved.
    #[serde(default)]
    pub discard_unsaved: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Save {
    /// Absolute path of a `.neoloop.json` file. Without it, the file opened or
    /// last saved.
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportSql {
    /// Absolute path of a `.sql` file to write. Without it, the script is only
    /// returned.
    pub path: Option<String>,
}
