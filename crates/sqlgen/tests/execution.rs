//! Runs the generated script on a real PostgreSQL with PostGIS, named by
//! `NEOLOOP_TEST_DATABASE_URL`. Skipped when the variable is unset or empty.

use neoloop_core::{
    Association, Attribute, Cardinality, DataType, EntityId, Identification, IntegerWidth, Leg,
    Model, TextProperties,
};
use postgres::{Client, NoTls};
use sqlgen::{PostgreSql, generate};

fn attribute(name: &str, data_type: DataType, is_identifier: bool) -> Attribute {
    Attribute {
        conceptual_name: name.into(),
        logic_name: String::new(),
        data_type,
        is_nullable: !is_identifier,
        is_unique: false,
        is_identifier,
        complement: String::new(),
        comment: String::new(),
    }
}

fn entity(model: &mut Model, name: &str, identifier: &str) -> EntityId {
    let id = model.add_entity(name);
    model.add_attribute(id, attribute(identifier, DataType::Counter, true));
    id
}

fn link(model: &mut Model, name: &str, sides: [(EntityId, Cardinality, Option<&str>); 2]) {
    model.add_association(Association {
        name: name.into(),
        logic_name: String::new(),
        attributes: vec![],
        legs: sides
            .into_iter()
            .map(|(entity_id, cardinality, role)| Leg {
                entity_id,
                cardinality,
                role: role.map(String::from),
                forced_pk_side: None,
                cif_target: false,
            })
            .collect(),
        comment: String::new(),
        position: Default::default(),
        cif_positions: Vec::new(),
        identification: None,
    });
}

/// Every type and every transformation rule at once.
fn model() -> Model {
    use Cardinality::{OneMany, OneOne, ZeroMany, ZeroOne};

    let mut model = Model::new();
    let client = entity(&mut model, "Client", "id_client");
    let order = entity(&mut model, "Order", "id_order");
    let line = entity(&mut model, "Line", "number");
    let product = entity(&mut model, "Product", "id_product");
    let card = entity(&mut model, "Carte \"fidélité\"", "id_card");

    let text = |length| TextProperties {
        length,
        collation: Some("C".into()),
    };
    let types = [
        DataType::Variable(text(Some(65535))),
        DataType::Variable(text(None)),
        DataType::Fixed(text(Some(2))),
        DataType::LongText,
        DataType::Integer(IntegerWidth::Bits8),
        DataType::Integer(IntegerWidth::Bits16),
        DataType::Integer(IntegerWidth::Bits32),
        DataType::Integer(IntegerWidth::Bits64),
        DataType::Decimal {
            precision: 65,
            scale: 14,
        },
        DataType::Real,
        DataType::Monetary,
        DataType::Counter,
        DataType::Boolean,
        DataType::Date,
        DataType::Time,
        DataType::DateTime,
        DataType::Array(Box::new(DataType::Array(Box::new(DataType::Counter)))),
        DataType::JSON,
        DataType::Geometry,
        DataType::Geography,
        DataType::Free("tsvector".into()),
    ];
    for (index, data_type) in types.into_iter().enumerate() {
        let mut column = attribute(&format!("c{index}"), data_type, false);
        column.is_unique = true;
        model.add_attribute(product, column);
    }

    link(
        &mut model,
        "Places",
        [(client, ZeroMany, None), (order, OneOne, None)],
    );
    link(
        &mut model,
        "Numbers",
        [(line, OneOne, None), (order, OneMany, None)],
    );
    let numbers = model.associations.keys().last().expect("just added");
    model.associations[numbers].identification = Some(Identification { weak_entity: line });
    // References the composite key of the weak entity.
    link(
        &mut model,
        "Concerns",
        [(line, ZeroMany, None), (product, ZeroMany, None)],
    );
    let quantity = model
        .attributes
        .insert(attribute("quantity", DataType::Real, false));
    let concerns = model.associations.keys().last().expect("just added");
    model.associations[concerns].attributes.push(quantity);
    link(
        &mut model,
        "Owns",
        [(card, OneOne, None), (client, ZeroOne, None)],
    );
    link(
        &mut model,
        "Sponsors",
        [(client, ZeroOne, None), (client, ZeroMany, Some("sponsor"))],
    );
    link(
        &mut model,
        "Composes",
        [
            (product, ZeroMany, Some("whole")),
            (product, ZeroMany, Some("part")),
        ],
    );
    // Three legs, two of which each determine the others.
    model.add_association(Association {
        name: "Ships".into(),
        logic_name: String::new(),
        attributes: vec![],
        legs: [(client, ZeroOne), (order, OneOne), (product, ZeroMany)]
            .map(|(entity_id, cardinality)| Leg {
                entity_id,
                cardinality,
                role: None,
                forced_pk_side: None,
                cif_target: false,
            })
            .into(),
        comment: String::new(),
        position: Default::default(),
        cif_positions: Vec::new(),
        identification: None,
    });
    model
}

#[test]
fn the_script_runs_on_postgresql() {
    let url = std::env::var("NEOLOOP_TEST_DATABASE_URL").unwrap_or_default();
    if url.is_empty() {
        eprintln!("skipped: NEOLOOP_TEST_DATABASE_URL is not set");
        return;
    }
    let script = generate(&transform::to_mld(&model()).expect("valid"), &PostgreSql);
    let mut client = Client::connect(&url, NoTls).expect("the database is reachable");

    // Never committed, so the database is left as it was.
    let mut transaction = client.transaction().expect("a transaction");
    transaction
        .batch_execute("CREATE SCHEMA neoloop_test; SET LOCAL search_path TO neoloop_test, public;")
        .expect("an empty schema");
    transaction
        .batch_execute(&script)
        .unwrap_or_else(|error| panic!("{error:?}\n{script}"));

    let tables: i64 = transaction
        .query_one(
            "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'neoloop_test'",
            &[],
        )
        .expect("the tables are listed")
        .get(0);
    assert_eq!(tables, 8);
}
