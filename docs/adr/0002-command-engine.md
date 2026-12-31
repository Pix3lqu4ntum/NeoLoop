# Undo/redo through commands that keep IDs stable

- Status: accepted
- Date: 2026-12-31

## Context and Problem Statement

PLAN.md requires every mutation to go through a command so that it can be
undone. Commands and the model refer to objects by ID, so undoing then redoing
must give back the same IDs.

## Considered Options

- A `Command { apply, revert }` trait, using `SlotMap::detach` and `reattach`
- Snapshots of the whole model before each mutation

## Decision Outcome

Chosen option: the command trait. It is the design planned in PLAN.md, and its
memory cost does not grow with the size of the model. Snapshots would be simpler
but copy the model on every change, including each step of a drag.

### Consequences

- `Editor` owns the model and only exposes it read-only, because `reattach`
  panics on a key that was not detached from that map.
- A detached slot is not reused while the model is in memory. Saving writes it
  as an empty slot, which is reclaimed after loading.
- The history is not saved with the model.
