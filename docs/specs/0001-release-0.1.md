# Release 0.1: from a blank canvas to a SQL script

- Status: draft, to be reviewed
- Date: 2026-12-31
- Covers: PLAN.md It. 8 (end), It. 9 and It. 10

## Goal

A student or a teacher builds a small MCD, saves it, reopens it, reads the MLD
and exports a PostgreSQL script, without leaving the application.

## Where we start

Done: model, commands with undo/redo, JSON format, MCD to MLD for binary
associations, PostgreSQL generation, and a window where entities can be created,
moved, renamed and deleted.

## Common rules

- Every change to the model is one command, and can be undone.
- A typed value is applied on Enter, on focus loss, or before any other action.
- An action that cannot be done is disabled, or explains why in the status bar.
- The application never loses work without asking.
- UI texts are in French. Code and documents are in English.

## 1. Attributes of entities

In the properties panel, for the selected entity:

| Action | Behavior |
|--------|----------|
| Add | "Ajouter un attribut" appends one and focuses its name. Enter adds the next one. |
| Name | Editable. An empty name is refused. A name used twice in the entity is flagged. |
| Type | Drop-down list with the Looping names. Default: `Variable(50)`. |
| Parameters | Length for Variable and Fixed (1 to 65535). Precision (1 to 65) and scale (2 to 14, at most the precision) for Decimal. |
| Identifier | Check box. An identifier is never nullable. Several make a composite key. |
| Mandatory, unique | Check boxes. Mandatory by default. |
| Order | Move up and move down. |
| Delete | Removes the attribute. |

The first attribute of an entity is proposed as a `Counter` identifier.
Array and free types, comments and complements are not editable in 0.1; they
are displayed and preserved.

On the card: identifiers underlined and first in the given order, types shown
when the "Types" toggle is on. The card widens to fit long names.

An entity without identifier is marked with a warning.

## 2. Associations

- Tool `A`, then click a first entity and a second one. The association is
  placed halfway, and linked to both. `Esc` cancels.
- Clicking the same entity twice makes a reflexive association.
- It is drawn as a rounded box with its name and attributes, and can be moved.
- Each leg shows its cardinality: `0,1`, `1,1`, `0,n` or `1,n`. Default `0,n`.
- The properties panel edits the name, the cardinality and role of each leg, and
  the attributes, as for entities.
- A leg can be marked as identifying, shown `1,1(R)`. Only a `1,1` leg can.
- For one-to-one associations, the side holding the key can be chosen.
- Deleting an entity deletes its associations, and undo restores them.

Three legs or more: not in 0.1, as the MLD rules reject them.

## 3. Files

- New, Open, Save, Save as, with the usual shortcuts and native dialogs.
- Extension `.neoloop.json`.
- The title shows the file name, with a mark when there are unsaved changes.
- New, Open and Quit ask before discarding unsaved changes.
- A file that cannot be read shows the reason and leaves the current model.

## 4. MLD and SQL

- The MLD tab shows each table with its columns, primary key underlined and
  foreign keys marked `#`, read-only.
- The SQL tab shows the PostgreSQL script, with a copy button.
- "Exporter SQL" writes it to a `.sql` file.
- When the model cannot be transformed, both tabs list the problem in French and
  clicking it selects the object. 0.1 reports the first problem only.

## Release criteria

- The goal scenario works on macOS, Linux and Windows.
- The exported script runs on a real PostgreSQL, checked by an automated test.
- README with a capture and installation steps, CHANGELOG, tag `v0.1.0`.

## Not in 0.1

Inheritance, constraints, CIF, business rules, n-ary associations, UML view,
free objects, clipboard, alignment, auto-layout, printing, image export, other
SQL dialects, MCP server.

## Tickets

Each one is usable on its own, in this order.

1. Attributes: add, rename, delete, identifier
2. Attributes: types and their parameters, mandatory, unique, order
3. Associations: create, draw and move
4. Associations: cardinalities, roles, attributes, identification
5. Files: save and open, unsaved changes
6. MLD view
7. SQL view and export, tested against PostgreSQL
8. Release 0.1: three platforms, README, packaging

## Open questions

| Question | Proposal |
|----------|----------|
| Are attributes mandatory by default? | Yes |
| Must attribute names be unique in the whole model, as in a Merise dictionary? | No, only within their object |
| Is editing on the card itself needed in 0.1, beside the panel? | No, after 0.1 |
| Which systems must have a ready-made download? | macOS, Windows and Linux |
