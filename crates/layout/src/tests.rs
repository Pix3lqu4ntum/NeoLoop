use neoloop_core::{Association, Attribute, Cardinality, DataType, Editor, Leg};

use super::*;

fn link(model: &mut Model, first: EntityId, second: EntityId) -> AssociationId {
    let leg = |entity_id| Leg {
        entity_id,
        cardinality: Cardinality::ZeroMany,
        role: None,
        forced_pk_side: None,
        cif_target: false,
    };
    model.add_association(Association {
        name: "Lie".into(),
        logic_name: String::new(),
        attributes: Vec::new(),
        legs: vec![leg(first), leg(second)],
        comment: String::new(),
        cif_positions: Vec::new(),
        identification: None,
        position: Position::default(),
    })
}

/// Eight entities, one of them alone, with a cycle, a reflexive association
/// and two associations between the same entities.
fn shop() -> Model {
    let mut model = Model::new();
    let e: Vec<EntityId> = (0..8)
        .map(|i| model.add_entity(format!("Entité {i}")))
        .collect();
    for (number, &entity) in e.iter().enumerate() {
        for attribute in 0..number % 5 {
            model.add_attribute(
                entity,
                Attribute {
                    conceptual_name: format!("attribut_{number}_{attribute}"),
                    logic_name: String::new(),
                    data_type: DataType::Date,
                    is_nullable: false,
                    is_unique: false,
                    is_identifier: false,
                    complement: String::new(),
                    comment: String::new(),
                },
            );
        }
    }
    for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (1, 4), (4, 5), (4, 6)] {
        link(&mut model, e[a], e[b]);
    }
    link(&mut model, e[5], e[5]);
    link(&mut model, e[1], e[2]);
    model
}

fn assert_tidy(model: &Model, moves: &[(Object, Position)]) {
    assert_eq!(moves.len(), model.entities.len() + model.associations.len());
    let cards: Vec<(f32, f32, Size)> = moves
        .iter()
        .map(|&(object, p)| (p.x as f32, p.y as f32, default_size(model, object)))
        .collect();
    for (rank, &(x, y, size)) in cards.iter().enumerate() {
        assert!(x >= GRID && y >= GRID, "{x} {y}");
        assert_eq!((x % GRID, y % GRID), (0.0, 0.0));
        for &(ox, oy, other) in &cards[rank + 1..] {
            assert!(
                x + size.width < ox
                    || ox + other.width < x
                    || y + size.height < oy
                    || oy + other.height < y,
                "overlap at {x},{y} and {ox},{oy}"
            );
        }
    }
}

#[test]
fn cards_are_on_the_grid_positive_and_apart() {
    let model = shop();
    assert_tidy(&model, &arrange(&model, |o| default_size(&model, o)));
}

#[test]
fn the_same_model_is_always_laid_out_the_same_way() {
    let (first, mut second) = (shop(), shop());
    for entity in second.entities.values_mut() {
        entity.position = Position { x: 900, y: 7 };
    }
    let lay = |model: &Model| arrange(model, |o| default_size(model, o));
    assert_eq!(lay(&first), lay(&second));
}

#[test]
fn an_association_stands_between_its_entities() {
    let mut model = Model::new();
    let (a, b) = (model.add_entity("A"), model.add_entity("B"));
    link(&mut model, a, b);
    let moves = arrange(&model, |o| default_size(&model, o));

    let center = |rank: usize| {
        let (object, p) = moves[rank];
        let size = default_size(&model, object);
        (
            p.x as f32 + size.width / 2.0,
            p.y as f32 + size.height / 2.0,
        )
    };
    let (a, b, between) = (center(0), center(1), center(2));
    assert!((between.0 - (a.0 + b.0) / 2.0).abs() <= GRID);
    assert!((between.1 - (a.1 + b.1) / 2.0).abs() <= GRID);
}

#[test]
fn a_large_model_stays_tidy() {
    let mut model = Model::new();
    let e: Vec<EntityId> = (0..50).map(|i| model.add_entity(format!("E{i}"))).collect();
    for i in 1..50 {
        link(&mut model, e[i], e[i / 3]);
    }
    assert_tidy(&model, &arrange(&model, |o| default_size(&model, o)));
}

#[test]
fn the_layout_is_one_step_of_the_history() {
    let mut editor = Editor::new(shop());
    let command = AutoLayout::new(editor.model());
    assert!(!command.is_noop(editor.model()));
    editor.execute(command).unwrap();

    assert!(AutoLayout::new(editor.model()).is_noop(editor.model()));
    let laid_out = |editor: &Editor| editor.model().entities.values().all(|e| e.position.x > 0);
    assert!(laid_out(&editor));

    assert!(editor.undo());
    assert_eq!(*editor.model(), shop());
    assert!(!editor.can_undo());

    assert!(editor.redo());
    assert!(laid_out(&editor));
}

#[test]
fn a_layout_of_removed_objects_changes_nothing() {
    let model = shop();
    let command = AutoLayout::new(&model);
    let mut editor = Editor::default();

    assert!(editor.execute(command).is_err());
    assert!(!editor.can_undo());
}

#[test]
fn an_empty_model_has_nothing_to_move() {
    assert!(AutoLayout::new(&Model::new()).is_noop(&Model::new()));
}

#[test]
fn moved_cif_circles_return_to_their_association() {
    let mut model = shop();
    let id = model.associations.keys().next().expect("one");
    let moved = vec![Some(Position { x: 900, y: 900 })];
    model.associations[id].cif_positions = moved.clone();
    let mut editor = Editor::new(model);

    let command = AutoLayout::new(editor.model());
    editor.execute(command).unwrap();
    assert!(editor.model().associations[id].cif_positions.is_empty());
    assert!(AutoLayout::new(editor.model()).is_noop(editor.model()));

    editor.undo();
    assert_eq!(editor.model().associations[id].cif_positions, moved);
}
