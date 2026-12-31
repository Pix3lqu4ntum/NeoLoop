# CIF in the model, and file format version 2

- Status: accepted
- Date: 2026-12-31

## Context and Problem Statement

An association of three legs or more may carry functional integrity constraints
(CIF). They have to be stored in the model and its file. Release 0.1 ignores
unknown fields: it would open such a file and lose them on the next save. The
rules are those of `docs/specs/0002-merise-extensions.md`.

## Considered Options

For the model:

- A flag on the target leg: the sources are all the other legs
- A list of constraints, each with its sources and targets

For the file:

- Version 2 for the files that need it, version 1 for the others
- Version 2 for every file
- Keep version 1

## Decision Outcome

Chosen options: a flag, since only complete CIF are supported, and version 2 for
the files that need it, which release 0.1 refuses with a message while every
other file stays readable by it, byte for byte as before.

- `legs[].cif_target` is `true` on a target leg, omitted otherwise.
- `associations[].cif_positions` holds where each circle was moved, in the order
  of the target legs, `null` for one that was not. Trailing `null` are omitted,
  and so is an empty list.
- A file with a CIF is written with `"version": 2`, any other with
  `"version": 1`. Both are read.
- Loading refuses a CIF on an association of two legs.

### Consequences

- ADR 0001 still holds; only the set of accepted versions grows.
- Any feature that an older release would silently drop raises the version of
  the files that use it.
