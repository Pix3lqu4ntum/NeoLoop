# MCD to MLD rules, n-ary associations included

- Status: accepted
- Date: 2026-12-31
- Supersedes: [0003](0003-mcd-to-mld-rules.md)

## Context and Problem Statement

ADR 0003 rejects associations of three legs or more. They can now be drawn, and
some of their legs, or a functional dependency stated on them (CIF), determine
the others. The same model must always give the same tables and the same primary
key. The rules are those of `docs/specs/0002-merise-extensions.md`.

## Considered Options

With several candidate keys:

- The application picks the primary key
- The user picks it

For an association of three legs with a maximum of 1 on one of them:

- A table whose primary key is that leg
- A table whose primary key is made of all the legs
- A foreign key folded into the entity table of that leg

## Decision Outcome

Chosen option: the application picks, so that no setting is added, and the table
is keyed by the determining leg. A key made of all the legs would not be minimal
and would lose the rule. Folding requires a binary association.

The rules of binary associations are unchanged:

- A `(0,1)`-`(x,n)` association becomes a nullable foreign key on the `(0,1)`
  side.
- In a one-to-one, the foreign key goes to the side with
  `forced_pk_side: Some(true)`, else to the `(1,1)` side, else to the first leg.
- A many-to-many association becomes a table.
- A foreign key column is named after the referenced column, followed by the
  role if any, then by the referenced table if the name is already taken.
- A weak entity adds the key of its owner to its own identifier.
- Attributes of an association follow its foreign keys.

An association of three legs or more:

- It always becomes a table, with one `NOT NULL` foreign key per leg, in the
  order of the legs.
- Its candidate keys are the columns of each leg with a maximum of 1, then, for
  each CIF, the columns of every leg but its target, both in leg order.
- A candidate that contains another one is dropped. The first one left is the
  primary key, each other one a `UNIQUE` constraint.
- Without any candidate, the primary key is made of all the foreign keys.
- A minimum of 1 is not enforced, as for many-to-many associations.

### Consequences

- The logical model carries the alternate keys of each table.
- Three legs towards one entity without roles give two columns of the same name,
  which is reported; the diagram already warns about the missing roles.
