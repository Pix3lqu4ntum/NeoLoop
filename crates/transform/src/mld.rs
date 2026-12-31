//! The logical data model: tables, keys and references.

use neoloop_core::DataType;

#[derive(Debug, PartialEq, Eq)]
pub struct Mld {
    pub tables: Vec<Table>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    /// Names of the columns forming the primary key.
    pub primary_key: Vec<String>,
    /// The other sets of columns that identify a row, each unique.
    pub alternate_keys: Vec<Vec<String>>,
    pub foreign_keys: Vec<ForeignKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub data_type: DataType,
    pub nullable: bool,
    pub unique: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignKey {
    pub columns: Vec<String>,
    /// The referenced table and, in the same order as `columns`, its columns.
    pub table: String,
    pub references: Vec<String>,
    /// A value of the referenced key appears at most once, as in a one-to-one.
    pub unique: bool,
}
