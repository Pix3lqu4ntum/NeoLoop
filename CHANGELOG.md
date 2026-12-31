# Changelog

## Unreleased

- `gui`: saving a file that another program changed or deleted since it was opened or last saved now asks first: overwrite, save as or cancel. Before, those changes were lost without a word.
- `gui`: "Organiser", in the "Disposition" tab, lays the whole diagram out without overlapping cards, as one step that can be undone. Cards glide to their new place.
- `gui`: the drawing area grows with the diagram.
- `layout`: force-directed layout of a model, independent of the GUI.
- `mcp`: MCP server over stdio, started with `neoloop --mcp`, to model, generate the MLD and SQL, lay the diagram out, and open and save files from an AI agent. It does not overwrite files it has not opened or written.
- `gui`: the CIF tool (`C`) and the "Cible d'une CIF" check box of a leg. Each CIF is drawn as a circle that can be moved and deleted.
- `core`: functional integrity constraints (CIF) on associations of three legs or more, removed when the legs change. A model with a CIF is saved as format version 2, which 0.1 refuses with a message.
- `transform`, `sqlgen`: an association of three legs or more becomes a table. A leg with a maximum of 1 is its key, any other one a `UNIQUE` constraint, also listed in the MLD view.
- `core`, `gui`: add and remove the legs of an association, up to any number. The same entity may be linked several times, each leg then taking a role. A `0,1` or `1,1` leg among three or more is warned, and relative identification is limited to two legs.

## v0.1.0 - From a blank canvas to a SQL script

- Downloads for macOS (universal), Windows (installer) and Linux (`.deb` and archive), built by the release workflow. The binary is now named `neoloop`.
- Every download carries the licence of NeoLoop and the notices of the third-party components.
- `gui`: entity cards and association boxes widen to fit their content, by whole grid steps. Association boxes are now at least 160 wide.
- `gui`: new, open, save and save as, with a question before unsaved changes are lost, on quit included.
- `core`: a failed save keeps the previous file.
- `gui`: read-only MLD and SQL views, with copy and "Exporter SQL". A model that cannot be transformed is explained, and the problem selects the object.
- `sqlgen`: the script creates the PostGIS extension when a column needs it. It is tested against PostgreSQL.
- `gui`: create, move and delete associations, with cardinalities, roles, attributes, relative identification and warnings on the diagram.
- `core`: commands to edit associations, and the warned Merise rules.

## v0.0.9 - It. 9: Attributes

- `gui`: add, rename, delete and reorder attributes, set their type, parameters and nullable and unique options, with undo and redo.
- `gui`: identifiers are underlined on entity cards, which show types on demand.
- `gui`: the magnet aligns cards on the drawn grid and snaps them when released.
- `core`: commands to change the type, options and position of attributes.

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
