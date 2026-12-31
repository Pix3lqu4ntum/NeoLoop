use serde::{Deserialize, Serialize};

/// Where an object stands on the diagram, in model units. Integers keep saved
/// files stable and their diffs readable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}
