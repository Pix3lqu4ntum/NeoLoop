# JSON as the model file format

- Status: accepted
- Date: 2026-12-31

## Context and Problem Statement

Models have to be saved to a text file that diffs well under git and that AI
agents can read and edit. PLAN.md left the choice between JSON and RON open.

## Considered Options

- JSON (`serde_json`)
- RON (`ron`)

## Decision Outcome

Chosen option: JSON, because it is supported by virtually every tool and is
easy for AI agents to manipulate. RON is closer to Rust types but much less
widespread.

A file is a pretty-printed object:

```json
{
  "version": 1,
  "model": { "entities": [], "attributes": [], "associations": [] }
}
```

### Consequences

- `version` is checked before the model is read. Unknown versions are rejected.
- References between objects are checked on save and on load, including that
  each attribute has a single owner.
- The three collections are `slotmap` dumps: IDs are slot indexes with a
  generation number, and removed objects leave an empty slot. The layout is
  therefore tied to `slotmap`, and replacing it requires a new format version.
- A field added with a default value, such as the position of objects, does not
  change the version: files without it still load.
