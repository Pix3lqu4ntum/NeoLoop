//! The placement itself, on plain rectangles. Cards are numbered with the
//! entities first, then the associations. It only uses the basic operations and
//! square roots, whose results are the same on every platform.

use neoloop_core::Position;

use crate::{GRID, Size};

/// Room wanted between two linked cards.
const IDEAL_GAP: f32 = 110.0;
/// Room kept between any two cards, where the cardinalities are written.
const MARGIN: f32 = 2.0 * GRID;
const ITERATIONS: usize = 300;
/// Starting orders tried on a small model. A large one gets a single one.
const ATTEMPTS: usize = 12;
const SMALL_MODEL: usize = 60;

type Point = (f32, f32);

/// `legs` lists, for each association, the distinct entities it links. Returns
/// the top left corner of each card.
pub fn place(sizes: &[Size], entities: usize, legs: &[Vec<usize>]) -> Vec<Position> {
    if sizes.is_empty() {
        return Vec::new();
    }
    let attempts = if sizes.len() <= SMALL_MODEL {
        ATTEMPTS
    } else {
        1
    };
    let mut order = breadth_first(sizes.len(), entities, legs);
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut best: Option<(f32, Vec<Point>)> = None;
    for attempt in 0..attempts {
        if attempt > 0 {
            shuffle(&mut order, &mut random);
        }
        let centers = simulate(sizes, entities, legs, &order);
        let corners = separate(sizes, entities, legs, &centers);
        let score = score(sizes, entities, legs, &corners);
        if best.as_ref().is_none_or(|(lowest, _)| score < *lowest) {
            best = Some((score, corners));
        }
    }
    let corners = best.expect("there is at least one attempt").1;
    let left = corners.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
    let top = corners.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
    corners
        .iter()
        .map(|&(x, y)| Position {
            x: (x - left + GRID) as i32,
            y: (y - top + GRID) as i32,
        })
        .collect()
}

/// Linked cards follow each other, starting from the most linked entity.
fn breadth_first(count: usize, entities: usize, legs: &[Vec<usize>]) -> Vec<usize> {
    let mut neighbours = vec![Vec::new(); count];
    for (rank, linked) in legs.iter().enumerate() {
        for &entity in linked {
            neighbours[entities + rank].push(entity);
            neighbours[entity].push(entities + rank);
        }
    }
    let mut starts: Vec<usize> = (0..count).collect();
    starts.sort_by_key(|&card| std::cmp::Reverse(neighbours[card].len()));
    let mut seen = vec![false; count];
    let mut order = Vec::with_capacity(count);
    for start in starts {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut next = order.len();
        order.push(start);
        while next < order.len() {
            for &neighbour in &neighbours[order[next]] {
                if !seen[neighbour] {
                    seen[neighbour] = true;
                    order.push(neighbour);
                }
            }
            next += 1;
        }
    }
    order
}

/// Fisher-Yates with a xorshift generator: seeded, so always the same.
fn shuffle(order: &mut [usize], random: &mut u64) {
    for last in (1..order.len()).rev() {
        *random ^= *random << 13;
        *random ^= *random >> 7;
        *random ^= *random << 17;
        order.swap(last, (*random % (last as u64 + 1)) as usize);
    }
}

/// Distance from the center of a card to its border, towards a unit vector.
fn radius(size: Size, (ux, uy): Point) -> f32 {
    (size.width / 2.0 / ux.abs()).min(size.height / 2.0 / uy.abs())
}

/// The centers of the cards once the forces have settled.
fn simulate(sizes: &[Size], entities: usize, legs: &[Vec<usize>], order: &[usize]) -> Vec<Point> {
    let count = sizes.len();
    let side = (1..).find(|side| side * side >= count).unwrap_or(1);
    let mut centers = vec![(0.0, 0.0); count];
    for (slot, &card) in order.iter().enumerate() {
        let (row, column) = (slot / side, slot % side);
        // Every other row is reversed, so that neighbours in the order stay so.
        let column = if row % 2 == 0 {
            column
        } else {
            side - 1 - column
        };
        centers[card] = (column as f32 * 340.0, row as f32 * 220.0);
    }

    let mut moves = vec![(0.0, 0.0); count];
    for iteration in 0..ITERATIONS {
        moves.fill((0.0, 0.0));
        // Pushes `a` and `b` apart by `force`, or together when negative.
        let gap_of = |a: usize, b: usize| {
            let (dx, dy) = (centers[a].0 - centers[b].0, centers[a].1 - centers[b].1);
            let distance = (dx * dx + dy * dy).sqrt();
            // Two cards at the same place are parted sideways.
            let unit = if distance > 0.01 {
                (dx / distance, dy / distance)
            } else {
                (1.0, 0.0)
            };
            let gap = distance - radius(sizes[a], unit) - radius(sizes[b], unit);
            (gap, unit)
        };
        let mut push = |a: usize, b: usize, (ux, uy): Point, force: f32| {
            moves[a].0 += ux * force;
            moves[a].1 += uy * force;
            moves[b].0 -= ux * force;
            moves[b].1 -= uy * force;
        };
        for a in 0..count {
            for b in a + 1..count {
                let (gap, unit) = gap_of(a, b);
                // Cards far from each other ignore each other, or a large model
                // would be spread thin.
                if gap > 3.0 * IDEAL_GAP {
                    continue;
                }
                let repulsion = IDEAL_GAP * IDEAL_GAP / gap.max(IDEAL_GAP / 10.0);
                push(a, b, unit, repulsion);
            }
        }
        for (rank, linked) in legs.iter().enumerate() {
            for &entity in linked {
                let (gap, unit) = gap_of(entities + rank, entity);
                let attraction = gap.max(0.0) * gap.max(0.0) / IDEAL_GAP;
                push(entities + rank, entity, unit, -attraction);
            }
        }

        let middle = barycentre(&centers, 0..count);
        for (card, step) in moves.iter_mut().enumerate() {
            // Gathers the parts of the model that nothing links. It is stronger
            // vertically, as screens are wider than high.
            step.0 += (middle.0 - centers[card].0) * 0.05;
            step.1 += (middle.1 - centers[card].1) * 0.08;
        }
        for (rank, linked) in legs.iter().enumerate() {
            if linked.len() > 1 {
                let target = barycentre(&centers, linked.iter().copied());
                let card = entities + rank;
                moves[card].0 += (target.0 - centers[card].0) * 0.5;
                moves[card].1 += (target.1 - centers[card].1) * 0.5;
            }
        }

        let temperature = 120.0 * (1.0 - iteration as f32 / ITERATIONS as f32) + 1.0;
        for (center, &(dx, dy)) in centers.iter_mut().zip(&moves) {
            let length = (dx * dx + dy * dy).sqrt();
            if length > 0.0 {
                let scale = length.min(temperature) / length;
                center.0 += dx * scale;
                center.1 += dy * scale;
            }
        }
    }
    centers
}

fn barycentre(points: &[Point], of: impl ExactSizeIterator<Item = usize>) -> Point {
    let count = of.len() as f32;
    let (x, y) = of.fold((0.0, 0.0), |sum, i| {
        (sum.0 + points[i].0, sum.1 + points[i].1)
    });
    (x / count, y / count)
}

/// Puts the cards on the grid without overlap, as close as possible to where
/// the forces left them. Entities go first, the middle of the model before its
/// sides, then each association as near as it can to its entities. Returns the
/// top left corners.
fn separate(sizes: &[Size], entities: usize, legs: &[Vec<usize>], centers: &[Point]) -> Vec<Point> {
    let middle = barycentre(centers, 0..centers.len());
    let from_middle = |i: usize| {
        let (dx, dy) = (centers[i].0 - middle.0, centers[i].1 - middle.1);
        dx * dx + dy * dy
    };
    let mut order: Vec<usize> = (0..entities).collect();
    order.sort_by(|&a, &b| from_middle(a).total_cmp(&from_middle(b)));
    order.extend(entities..sizes.len());

    let mut corners: Vec<Point> = vec![(0.0, 0.0); sizes.len()];
    let mut placed = Vec::with_capacity(sizes.len());
    for card in order {
        let target = match card.checked_sub(entities).map(|rank| &legs[rank]) {
            Some(linked) if linked.len() > 1 => {
                let (x, y) = linked.iter().fold((0.0, 0.0), |sum, &e| {
                    (
                        sum.0 + corners[e].0 + sizes[e].width / 2.0,
                        sum.1 + corners[e].1 + sizes[e].height / 2.0,
                    )
                });
                (x / linked.len() as f32, y / linked.len() as f32)
            }
            _ => centers[card],
        };
        let size = sizes[card];
        let wanted = (
            ((target.0 - size.width / 2.0) / GRID).round(),
            ((target.1 - size.height / 2.0) / GRID).round(),
        );
        corners[card] = nearest_free(wanted, size, &placed);
        placed.push((corners[card], size));
    }
    corners
}

/// The free grid point nearest to `wanted`, given in grid steps.
fn nearest_free(wanted: Point, size: Size, placed: &[(Point, Size)]) -> Point {
    let free = |(x, y): Point| {
        placed.iter().all(|&((ox, oy), other)| {
            x >= ox + other.width + MARGIN
                || ox >= x + size.width + MARGIN
                || y >= oy + other.height + MARGIN
                || oy >= y + size.height + MARGIN
        })
    };
    let mut best: Option<(i32, Point)> = None;
    // Square rings around the wanted point. A point of a ring is at least
    // `ring` steps away, which tells when no further ring can do better.
    for ring in 0.. {
        if best.is_some_and(|(distance, _)| distance <= ring * ring) {
            break;
        }
        for dy in -ring..=ring {
            let step = if dy.abs() == ring {
                1
            } else {
                2 * ring as usize
            };
            for dx in (-ring..=ring).step_by(step.max(1)) {
                let distance = dx * dx + dy * dy;
                if best.is_some_and(|(lowest, _)| distance >= lowest) {
                    continue;
                }
                let point = ((wanted.0 + dx as f32) * GRID, (wanted.1 + dy as f32) * GRID);
                if free(point) {
                    best = Some((distance, point));
                }
            }
        }
    }
    best.expect("the rings only stop once a point is found").1
}

/// Lower is easier to read: short legs, which cross neither each other nor a
/// card.
fn score(sizes: &[Size], entities: usize, legs: &[Vec<usize>], corners: &[Point]) -> f32 {
    let center = |i: usize| {
        (
            corners[i].0 + sizes[i].width / 2.0,
            corners[i].1 + sizes[i].height / 2.0,
        )
    };
    let segments: Vec<(usize, usize)> = legs
        .iter()
        .enumerate()
        .flat_map(|(rank, linked)| linked.iter().map(move |&e| (entities + rank, e)))
        .collect();
    let mut score = 0.0;
    for (index, &(a, b)) in segments.iter().enumerate() {
        let (from, to) = (center(a), center(b));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        score += (dx * dx + dy * dy).sqrt();
        for &(c, d) in &segments[index + 1..] {
            let shared = a == c || a == d || b == c || b == d;
            if !shared && cross(from, to, center(c), center(d)) {
                score += 1000.0;
            }
        }
        for card in 0..sizes.len() {
            let (x, y) = corners[card];
            let (right, bottom) = (x + sizes[card].width, y + sizes[card].height);
            // A segment crosses a rectangle when it crosses a diagonal of it.
            if card != a
                && card != b
                && (cross(from, to, (x, y), (right, bottom))
                    || cross(from, to, (x, bottom), (right, y)))
            {
                score += 1500.0;
            }
        }
    }
    // Among equal drawings, the most compact, wider than high.
    let right = (0..sizes.len()).map(|i| corners[i].0 + sizes[i].width);
    let bottom = (0..sizes.len()).map(|i| corners[i].1 + sizes[i].height);
    let left = corners.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
    let top = corners.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
    let width = right.fold(f32::NEG_INFINITY, f32::max) - left;
    let height = bottom.fold(f32::NEG_INFINITY, f32::max) - top;
    score + 0.5 * width.max(1.8 * height)
}

/// Whether the segments `ab` and `cd` cross each other.
fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}
