//! SQL generation from the logical model.

mod postgresql;

use neoloop_core::DataType;
use transform::{ForeignKey, Mld, Table};

pub use postgresql::PostgreSql;

/// What varies from one database to another.
pub trait Dialect {
    /// The type of a column. `generated` asks for the database to fill in the
    /// values of a [`DataType::Counter`].
    fn column_type(&self, data_type: &DataType, generated: bool) -> String;

    fn quote(&self, identifier: &str) -> String {
        format!("\"{}\"", identifier.replace('"', "\"\""))
    }

    fn quote_collation(&self, collation: &str) -> String {
        format!("COLLATE {}", self.quote(collation))
    }

    /// A statement the script needs before any table, if any.
    fn prelude(&self, _mld: &Mld) -> Option<String> {
        None
    }
}

/// Tables are all created before the foreign keys are added, so that their
/// order does not matter and they may reference each other.
pub fn generate(mld: &Mld, dialect: &impl Dialect) -> String {
    let mut statements: Vec<String> = dialect.prelude(mld).into_iter().collect();
    statements.extend(mld.tables.iter().map(|table| create_table(table, dialect)));
    for table in &mld.tables {
        for key in &table.foreign_keys {
            statements.push(add_foreign_key(table, key, dialect));
        }
    }
    statements.join("\n")
}

fn list(names: &[String], dialect: &impl Dialect) -> String {
    let quoted: Vec<String> = names.iter().map(|name| dialect.quote(name)).collect();
    quoted.join(", ")
}

fn create_table(table: &Table, dialect: &impl Dialect) -> String {
    let mut lines = Vec::new();
    for column in &table.columns {
        // A column copied from another table takes its values from there.
        let referencing = table
            .foreign_keys
            .iter()
            .any(|key| key.columns.contains(&column.name));
        let mut line = format!(
            "{} {}",
            dialect.quote(&column.name),
            dialect.column_type(&column.data_type, !referencing)
        );
        if let DataType::Variable(text) | DataType::Fixed(text) = &column.data_type
            && let Some(collation) = &text.collation
        {
            line.push(' ');
            line.push_str(&dialect.quote_collation(collation));
        }
        if !column.nullable {
            line.push_str(" NOT NULL");
        }
        if column.unique && table.primary_key != [column.name.as_str()] {
            line.push_str(" UNIQUE");
        }
        lines.push(line);
    }
    lines.push(format!(
        "PRIMARY KEY ({})",
        list(&table.primary_key, dialect)
    ));
    for key in &table.alternate_keys {
        lines.push(format!("UNIQUE ({})", list(key, dialect)));
    }
    for key in &table.foreign_keys {
        if key.unique
            && key.columns != table.primary_key
            && !table.alternate_keys.contains(&key.columns)
        {
            lines.push(format!("UNIQUE ({})", list(&key.columns, dialect)));
        }
    }
    format!(
        "CREATE TABLE {} (\n    {}\n);\n",
        dialect.quote(&table.name),
        lines.join(",\n    ")
    )
}

fn add_foreign_key(table: &Table, key: &ForeignKey, dialect: &impl Dialect) -> String {
    format!(
        "ALTER TABLE {} ADD FOREIGN KEY ({}) REFERENCES {} ({});\n",
        dialect.quote(&table.name),
        list(&key.columns, dialect),
        dialect.quote(&key.table),
        list(&key.references, dialect)
    )
}
