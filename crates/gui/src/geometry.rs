//! Where the legs of an association are drawn, in model units.

/// Sizes of the cards, as drawn in `canvas.slint`.
pub const ENTITY_WIDTH: f32 = 200.0;
pub const ASSOCIATION_WIDTH: f32 = 140.0;
/// Height of a card without attributes.
pub const CARD_HEIGHT: f32 = 44.0;

/// Distance of the bend of a leg from the straight line.
const BEND: f32 = 40.0;
/// Room between an entity and the middle of its cardinality.
const LABEL_GAP: f32 = 22.0;

#[derive(Clone, Copy)]
pub struct Card {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Card {
    fn center(self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// A leg from the middle of the association to the middle of the entity,
/// through a middle point pushed `bend` times sideways.
pub struct Leg {
    pub commands: String,
    /// Just outside the entity, where the cardinality is written.
    pub label: (f32, f32),
}

pub fn leg(association: Card, entity: Card, bend: f32) -> Leg {
    let from = association.center();
    let to = entity.center();
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy).max(1.0);
    let middle = (
        (from.0 + to.0) / 2.0 - dy / length * bend * BEND,
        (from.1 + to.1) / 2.0 + dx / length * bend * BEND,
    );

    // Walk from the entity towards the middle point until out of the card.
    let (dx, dy) = (middle.0 - to.0, middle.1 - to.1);
    let length = dx.hypot(dy).max(1.0);
    let edge = (entity.width / 2.0 / dx.abs()).min(entity.height / 2.0 / dy.abs());
    // The cardinality is wider than high: leave more room on the sides.
    let gap = LABEL_GAP + 8.0 * (dx / length).abs();
    let at = edge.min(1.0) + gap / length;

    Leg {
        commands: format!(
            "M {:.1} {:.1} L {:.1} {:.1} L {:.1} {:.1}",
            from.0, from.1, middle.0, middle.1, to.0, to.1
        ),
        label: (to.0 + dx * at, to.1 + dy * at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(x: f32, y: f32) -> Card {
        Card {
            x,
            y,
            width: 100.0,
            height: 40.0,
        }
    }

    #[test]
    fn the_cardinality_is_written_outside_the_entity() {
        for (x, y) in [(300.0, 0.0), (0.0, 300.0), (-300.0, -200.0), (80.0, 30.0)] {
            let entity = card(x, y);
            let label = leg(card(0.0, 0.0), entity, 0.0).label;
            let (cx, cy) = entity.center();
            assert!((label.0 - cx).abs() > 50.0 || (label.1 - cy).abs() > 20.0);
        }
    }

    #[test]
    fn the_two_legs_of_a_reflexive_association_do_not_overlap() {
        let (entity, association) = (card(0.0, 0.0), card(300.0, 0.0));
        let up = leg(association, entity, 1.0);
        let down = leg(association, entity, -1.0);

        assert_ne!(up.commands, down.commands);
        assert!((up.label.1 - down.label.1).abs() > 20.0);
    }

    #[test]
    fn cards_on_top_of_each_other_give_finite_values() {
        let leg = leg(card(0.0, 0.0), card(0.0, 0.0), 0.0);
        assert!(leg.label.0.is_finite() && leg.label.1.is_finite());
    }
}
