//! The model shown in the README.

use neoloop_core::Model;
use sqlgen::{PostgreSql, generate};

#[test]
fn the_example_model_loads_and_becomes_a_script() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/examples/shop.neoloop.json"
    );
    let model = Model::load(path).expect("the example loads");

    let script = generate(
        &transform::to_mld(&model).expect("valid model"),
        &PostgreSql,
    );

    assert_eq!(script.matches("CREATE TABLE").count(), 4, "{script}");
    println!("{script}");
}
