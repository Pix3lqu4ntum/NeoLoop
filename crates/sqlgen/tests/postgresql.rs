use neoloop_core::{
    Association, Attribute, Cardinality, DataType, EntityId, IntegerWidth, Leg, Model,
    TextProperties,
};
use sqlgen::{PostgreSql, generate};

fn attribute(name: &str, data_type: DataType, is_identifier: bool) -> Attribute {
    Attribute {
        conceptual_name: name.into(),
        logic_name: String::new(),
        data_type,
        is_nullable: false,
        is_unique: false,
        is_identifier,
        complement: String::new(),
        comment: String::new(),
    }
}

fn entity(model: &mut Model, name: &str) -> EntityId {
    let id = model.add_entity(name);
    model.add_attribute(id, attribute("id", DataType::Counter, true));
    id
}

fn link(model: &mut Model, name: &str, sides: [(EntityId, Cardinality); 2]) {
    model.add_association(Association {
        name: name.into(),
        logic_name: String::new(),
        attributes: vec![],
        legs: sides
            .into_iter()
            .map(|(entity_id, cardinality)| Leg {
                entity_id,
                cardinality,
                role: None,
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

fn sql(model: &Model) -> String {
    generate(&transform::to_mld(model).expect("valid model"), &PostgreSql)
}

#[test]
fn keys_and_constraints() {
    let mut model = Model::new();
    let client = entity(&mut model, "Client");
    let order = entity(&mut model, "Order");
    let product = entity(&mut model, "Product");
    let card = entity(&mut model, "Loyalty \"card\"");
    link(
        &mut model,
        "Places",
        [
            (client, Cardinality::ZeroMany),
            (order, Cardinality::OneOne),
        ],
    );
    link(
        &mut model,
        "Contains",
        [
            (order, Cardinality::OneMany),
            (product, Cardinality::ZeroMany),
        ],
    );
    link(
        &mut model,
        "Owns",
        [(card, Cardinality::OneOne), (client, Cardinality::ZeroOne)],
    );

    insta::assert_snapshot!(sql(&model));
}

/// The example of spec 0002, with two legs that determine all the others.
#[test]
fn a_ternary_association() {
    use Cardinality::{OneMany, OneOne, ZeroMany, ZeroOne};

    let mut model = Model::new();
    for (name, max_one) in [("Ternary", [false, false]), ("Keyed", [true, true])] {
        let entities: Vec<_> = ["A", "B", "C"]
            .map(|letter| entity(&mut model, &format!("{letter} {name}")))
            .into();
        let cardinalities = [
            if max_one[0] { ZeroOne } else { OneMany },
            if max_one[1] { OneOne } else { ZeroMany },
            ZeroMany,
        ];
        model.add_association(Association {
            name: name.into(),
            logic_name: String::new(),
            attributes: vec![],
            legs: entities
                .into_iter()
                .zip(cardinalities)
                .map(|(entity_id, cardinality)| Leg {
                    entity_id,
                    cardinality,
                    role: None,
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

    insta::assert_snapshot!(sql(&model));
}

#[test]
fn column_types() {
    let mut model = Model::new();
    let entity = entity(&mut model, "Sample");
    let text = |length, collation: Option<&str>| TextProperties {
        length,
        collation: collation.map(String::from),
    };
    let types = [
        DataType::Variable(text(Some(80), Some("fr_FR"))),
        DataType::Variable(text(None, None)),
        DataType::Fixed(text(Some(2), None)),
        DataType::LongText,
        DataType::Integer(IntegerWidth::Bits8),
        DataType::Integer(IntegerWidth::Bits16),
        DataType::Integer(IntegerWidth::Bits32),
        DataType::Integer(IntegerWidth::Bits64),
        DataType::Decimal {
            precision: 15,
            scale: 2,
        },
        DataType::Real,
        DataType::Monetary,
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
        column.is_nullable = index % 2 == 0;
        column.is_unique = index == 1;
        model.add_attribute(entity, column);
    }

    insta::assert_snapshot!(sql(&model));
}
