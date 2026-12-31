# MCD to MLD rules

- Status: superseded by [0007](0007-nary-association-keys.md)
- Date: 2026-12-31

## Context and Problem Statement

Merise leaves some choices open when turning a conceptual model into a logical
one. They have to be fixed so that the same model always gives the same tables.

## Considered Options

For a `(0,1)`-`(x,n)` association:

- A nullable foreign key on the `(0,1)` side
- A junction table

## Decision Outcome

Chosen option: the nullable foreign key, as planned in PLAN.md.

The other rules:

- In a one-to-one, the foreign key goes to the side with
  `forced_pk_side: Some(true)`, else to the `(1,1)` side, else to the first leg.
- A foreign key column is named after the referenced column, followed by the
  role if any, then by the referenced table if the name is already taken.
- A weak entity adds the key of its owner to its own identifier.
- Attributes of an association follow its foreign key.

### Consequences

- N-ary associations are rejected for now.
