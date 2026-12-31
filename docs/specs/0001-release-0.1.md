# Release 0.1: from a blank canvas to a SQL script

- Status: accepted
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
- A refused value restores the previous one, and the status bar says why.
- The application never loses work without asking.
- UI texts are in French. Code and documents are in English.

## Merise rules

The application follows the Merise method. "Refused" means the action cannot be
done. "Warned" means it can, and the object is marked until it is fixed: a model
being drawn is often incomplete.

### Data dictionary

| Rule | Enforcement |
|------|-------------|
| An attribute name is unique in the whole MCD, entities and associations together. | Refused |
| Names are compared without case or surrounding spaces: `Nom` and `nom ` are the same. | Refused |
| An attribute belongs to exactly one entity or association. | Refused |
| An attribute name is not empty. | Refused |

So two entities cannot both have `nom`: they are named `nom_client` and
`nom_produit`. A new attribute gets a free default name (`attribut_1`, ...).

### Entities and associations

| Rule | Enforcement |
|------|-------------|
| Entity names are unique, as are association names. | Refused |
| An entity has an identifier. | Warned |
| An identifier is never NULL. | Refused |
| An entity takes part in at least one association. | Warned |
| An association has no identifier of its own. | Refused |
| An association links at least two legs. | Refused |
| A leg has one of the cardinalities `0,1`, `1,1`, `0,n`, `1,n`. | By construction |
| A reflexive association names the role of each leg. | Warned |
| An association with a `0,1` or `1,1` leg carries no attribute: it belongs to that entity. | Warned |
| Relative identification applies to a `1,1` leg only, without cycle. | Refused |

### Not checked

Whether an attribute is elementary, or whether the model is normalized, depends
on the meaning of the data. The application does not judge it.

## 1. Attributes of entities

The properties panel lists the attributes of the selected entity, one row each.

| Action | How | Result |
|--------|-----|--------|
| Add | "Ajouter un attribut" button, or Enter in the last name | A row is appended and its name is selected, ready to be typed over |
| Rename | Type in the name field | Applied as described in the common rules |
| Choose a type | Drop-down list | See below |
| Identifier | "Identifiant" check box | Makes the attribute NOT NULL. Several make a composite identifier |
| Nullable | "NULL autorisé" check box | Checked by default. Disabled for an identifier |
| Unique | "Unique" check box | Unchecked by default |
| Reorder | Up and down buttons | |
| Delete | Cross at the end of the row | No confirmation, undo restores it |

The first attribute of an entity is created as its identifier, with the
`Counter` type. The next ones are `Variable(50)`, nullable.

| Type shown | Parameters | Allowed values |
|------------|------------|----------------|
| Variable, Fixe | length | 1 to 65535 |
| Volumineux, Réel, Monétaire, Compteur, Booléen | none | |
| Entier | size | 8, 16, 32 or 64 bits |
| Décimal | precision, scale | precision 2 to 65, scale 2 to 14 and at most the precision |
| Date, Heure, Date/Heure | none | |
| JSON, Géométrique, Géographique | none | |
| Tableau, Libre | | Displayed and preserved, not editable in 0.1 |

Comments and complements are preserved but not editable in 0.1.

On the card, identifiers come in their order, underlined as in Merise. Types are
shown when the "Types" toggle is on. The card widens to fit long names.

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
- Saving over a file that another program changed or deleted since it was opened or last saved asks first: overwrite, save as or cancel.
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
- A download is published for each of the three systems.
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

## Decisions

| Question | Decision |
|----------|----------|
| Attributes by default | Nullable, except identifiers |
| Attribute names | Unique in the whole model (Merise data dictionary) |
| Ready-made downloads | macOS, Windows and Linux |
| Editing names and attributes | In the properties panel only, not on the card |
