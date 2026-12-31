# Changelog

## v0.0.8 - It. 8: Entities on screen

- `gui`: create, move, rename and delete entities, with undo and redo.
- `core`: positions of objects are saved in the model.

## v0.0.7 - It. 7: Application skeleton

- `gui`: ribbon, tool palette, canvas with pan and zoom, and properties panel, on demonstration content.

## v0.0.6 - It. 5: SQL

- `sqlgen`: generate PostgreSQL tables and constraints from the logical model.

## v0.0.5 - It. 4: MCD to MLD

- `transform`: turn entities and binary associations, identifying ones included, into tables, primary keys and foreign keys.

## v0.0.4 - It. 3: Command engine

- `neoloop-core` (renamed from `core`): undo/redo through an `Editor` and commands to add, rename and remove objects, keeping IDs stable.
- Removing an association, directly or with one of its entities, now removes its attributes.

## v0.0.3 - It. 2: Persistence

- `core`: save and load models in a versioned JSON format, with typed errors.
- `core`: removing an attribute now also detaches it from associations.

## v0.0.2 - It. 1: Minimal MCD model

- `core`: entities, attributes, associations and the four Merise cardinalities, with stable IDs and a `Model` API that cascades removals.

## v0.0.1 - It. 0: Repository bootstrap

- Cargo workspace, CI, GPLv3 license, README and contributing guide.
