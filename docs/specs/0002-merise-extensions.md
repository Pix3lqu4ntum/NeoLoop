# Merise extensions: n-ary associations, CIF and inheritance

- Status: accepted
- Date: 2026-12-31
- Covers: PLAN.md Phase D, items "Associations réflexives et n-aires",
  "Héritage/spécialisation + contraintes" and "CIF"

## Goal

A student or a teacher draws an association between three entities, constrains it
with a CIF, specialises an entity, and gets an MLD and a PostgreSQL script that
keep every rule the MCD states.

## Where we start

| Part | N-ary | CIF | Inheritance |
|------|-------|-----|-------------|
| `core` model | `Association.legs` is a list: any number of legs is stored and saved | Nothing | Nothing |
| `core` commands | An association is created with two legs or more. No command adds or removes a leg | Nothing | Nothing |
| `transform` | Refused (`UnsupportedAssociation`). ADR 0003 records it | Nothing | Nothing |
| `sqlgen` | Nothing specific. A `UNIQUE` constraint comes from a column or a one-to-one key only | Nothing | Nothing |
| `gui` | Two clicks make two legs. The panel already lists legs one by one | "CIF" tool greyed out | "Héritage" and "Contrainte" tools greyed out |

Two existing behaviours need correcting once n-ary associations can be drawn:

- Relative identification is accepted by `core` on any association, but
  `transform` handles it for two legs only.
- The missing role warning asks for a role on every leg, including those of an
  entity that appears once.

## Common rules

Those of spec 0001 apply: one command per change, all undoable, "refused" and
"warned" with the same meaning, UI in French.

One action that changes several things, such as removing a leg and the CIF it
invalidates, is **one** command, and the status bar says what else changed.

## Vocabulary

| Term | Meaning here |
|------|--------------|
| Leg (patte) | The link between an association and an entity, carrying a cardinality |
| Dimension | The number of legs |
| CIF | Contrainte d'intégrité fonctionnelle: within an association, the occurrences of some entities determine a single occurrence of another one |
| Source, target | In `A, B → C`, A and B are the sources and C the target |
| Parent, child | Sur-type and sous-type of a specialisation (entité mère, entités filles) |

## 1. Associations with three legs or more

### Modelling rules

| Rule | Enforcement |
|------|-------------|
| An association has two legs or more. There is no maximum. | Refused |
| Each leg has one of the four cardinalities. | By construction |
| When one entity holds several legs of an association, each of those legs has a role. | Warned |
| These roles differ from each other. | Warned |
| A leg of an association of three legs or more has a maximum of `n`. | Warned |
| Relative identification applies to an association of two legs only. | Refused |

A maximum of 1 on such a leg means that its entity alone determines all the
others. Merise then decomposes the association into smaller ones: the Merise FAQ
states that a max 1 leg gives as many CIF towards the other entities, "and
decomposition of the initial relation" [1]. It is warned rather than refused,
because the cardinality is often set before the model is finished. The warning
reads: « Patte à cardinalité maximale 1 : cette association doit être décomposée
en associations plus petites ».

### UI

| Action | How | Result |
|--------|-----|--------|
| Create | As today: tool `A`, two entities | Two legs |
| Add a leg | "Ajouter une patte" under "PATTES" in the panel, or tool `A` and click the association; then click an entity. `Esc` cancels | A `0,n` leg is added. The association does not move |
| Remove a leg | Cross on the leg in the panel, disabled when two remain | The leg is removed |
| Link the same entity again | Add a leg to an entity already linked | Allowed, warned until roles are set |

- Legs towards one same entity are spread apart, so that none covers another.
- Adding a leg to an identifying association is refused: « Retirez d'abord
  l'identification relative ».
- "Identification relative" and "Clé étrangère portée par" are hidden when the
  association does not have two legs.
- Adding or removing a leg removes the CIF of the association (section 2).
- Deleting an entity still deletes its associations, whatever their dimension.

### MCD to MLD

An association of three legs or more always becomes a table, whatever its
cardinalities. It is never folded into an entity table: that conversion requires
a binary association [2].

- One foreign key per leg, in the order of the legs, all `NOT NULL`.
- Columns are named as today: the referenced column, then the role, then the
  referenced table if the name is taken.
- The attributes of the association follow the keys.
- Without CIF nor max 1 leg, the primary key is made of all the foreign keys.
- With a max 1 leg, the key of the first such leg alone is the primary key, and
  each other max 1 leg gets a `UNIQUE` constraint. A key made of all the columns
  would not be minimal and would lose the rule.
- A minimum of 1 is not enforced, as for binary many-to-many associations today.

### Worked example

`Enseignant (id_enseignant, nom_enseignant)`, `Classe (code_classe)`,
`Matiere (code_matiere)` and the association
`Enseigner (nb_heures)` with legs Enseignant `0,n`, Classe `1,n`, Matiere `0,n`.

```
Enseignant (id_enseignant, nom_enseignant)
Classe     (code_classe)
Matiere    (code_matiere)
Enseigner  (#id_enseignant, #code_classe, #code_matiere, nb_heures)
           primary key: id_enseignant, code_classe, code_matiere
```

### SQL consequences

None beyond the table itself: a composite primary key and three foreign keys,
which `sqlgen` already writes. The `UNIQUE` of a second max 1 leg needs the
addition described in section 2.

## 2. CIF

### What a CIF is

On a binary association, a max 1 leg already is a functional dependency: it needs
no symbol [1]. An explicit CIF is for associations of three legs or more, where
the dependency does not follow from the cardinalities [1]. The cardinalities stay
on the legs, not on the CIF [1].

This application supports the **complete** CIF only: its sources are all the legs
of the association except the target. So a CIF is fully described by its target.

This follows the Merise FAQ: a CIF involving fewer entities than the association
calls for a decomposition, and a CIF that stays modelled involves all of them [1].

**Sources disagree here.** Looping accepts more: several targets on one CIF,
which its author calls "an extension of the formalism which is debatable", and
CIF described as incomplete, which produce alternate keys and are drawn unfolded
[3]. The thread does not define "incomplete" formally, and we found no official
Looping documentation that does (decision 2).

### Modelling rules

| Rule | Enforcement |
|------|-------------|
| A CIF belongs to an association of three legs or more. | Refused |
| A CIF has one target leg; all the other legs are its sources. | By construction |
| A leg is the target of at most one CIF. | By construction |
| A CIF is redundant when one of its source legs has a maximum of 1. | Warned |

Two constraints with two targets are two CIF. On a ternary association,
`A, B → C` and `B, C → A` are valid together.

A dependency that involves only some of the other legs, such as `A → B` inside
`A, B, C`, cannot be drawn: the model is to be decomposed into `A - B` and the
rest. Attributes are not judged, as in spec 0001.

### UI

| Action | How | Result |
|--------|-----|--------|
| Add | Tool "CIF" (`C`): click an association, then one of its entities. Or check "Cible d'une CIF" on the leg in the panel | The leg becomes a target |
| Remove | The same check box, or select the CIF circle and press Delete | |
| Move | Drag the circle | Its position is saved |

- Each CIF is a circle marked "CIF", with a dashed line to the association, solid
  lines to the source entities, and an arrow towards the target entity [1].
- On a reflexive association, the panel designates the leg, and the status bar
  asks for it when the clicked entity holds several.
- Looping also has a compact form: an arrow on the target leg, set by the check
  box "Entité ciblée par CIF" [3] (decision 3).
- The check box is absent on binary associations. The tool refuses them:
  « Sur une association binaire, la cardinalité 1 exprime déjà la dépendance ».
- Removing or adding a leg removes all CIF of the association, since their
  sources are no longer what was stated: « CIF supprimée : les pattes ont
  changé ».

### MCD to MLD

The candidate keys of the association table are:

1. for each max 1 leg, the columns of that leg;
2. for each CIF, the columns of all the legs except its target.

A candidate that contains another one is dropped. The primary key is the first
candidate, max 1 legs before CIF, each in leg order. Every other candidate is an
alternate key, written as a `UNIQUE` constraint. Without any candidate, the key
is made of all the legs.

A target column stays a foreign key, `NOT NULL`.

Looping does the same for one CIF: it removes the identifier of the target from
the primary key [3]. For two, its author holds that a primary key plus an
alternate key is the only valid result [3].

### Worked example

The example of section 1, with the rule "a class has one teacher per subject",
that is a CIF targeting Enseignant:

```
Enseigner (#id_enseignant, #code_classe, #code_matiere, nb_heures)
          primary key: code_classe, code_matiere
```

A second rule, "a teacher teaches one subject per class", is a CIF targeting
Matiere. It adds the alternate key `(id_enseignant, code_classe)`.

### SQL consequences

```sql
CREATE TABLE "Enseigner" (
    "id_enseignant" INTEGER NOT NULL,
    "code_classe" VARCHAR(10) NOT NULL,
    "code_matiere" VARCHAR(10) NOT NULL,
    "nb_heures" INTEGER,
    PRIMARY KEY ("code_classe", "code_matiere"),
    UNIQUE ("id_enseignant", "code_classe")
);
```

The CIF is fully enforced by the database. `transform::Table` gets a list of
alternate keys, which `sqlgen` writes as `UNIQUE` table constraints.

## 3. Inheritance

### Model

An inheritance links one parent to one or more children and carries at most one
constraint. It is drawn as a triangle.

| Constraint | Name | An occurrence of the parent belongs to |
|------------|------|----------------------------------------|
| none | sans contrainte | any number of children, or none |
| `X` | exclusivité, exclusion | at most one child |
| `T` | totalité, couverture | at least one child |
| `XT` | partition | exactly one child |

These four cases and the letters `X`, `T`, `XT` are those of the Merise sources
[1][2].

**Notation differs.** Partition is written `XT`, and also `+`, `XOR` or `P`
[4]; `P` and `+` are therefore not a fifth constraint. That list comes from a
course that is not specific to Merise. The application writes `XT` (decision 6).

One FAQ example words totality as "persons who are both contact and client" [1].
Totality only says "at least one": overlap is allowed by it, not required.

### Modelling rules

| Rule | Enforcement |
|------|-------------|
| A parent may have several inheritances, each a separate criterion. | Allowed |
| A child has a single parent: no multiple inheritance. | Refused |
| An entity is not its own ancestor. | Refused |
| A child appears once in an inheritance. | Refused |
| A child has no identifier of its own: it inherits that of its parent. | Refused |
| A child is not the weak entity of a relative identification. | Refused |
| The root of a hierarchy has an identifier. | Warned |
| An inheritance with a single child has no `X` nor `T`, which would mean nothing or make both entities the same. | Warned |

- Several inheritances on one parent keep distinct criteria, which Merise allows
  [1]. Constraints apply to the children of one triangle only.
- Every new entity starts with an identifier. So linking an entity as a child
  **removes the identifier mark** of its attributes and makes them mandatory and
  unique, in the same command: « L'identifiant est hérité de « Personne » ».
  Nothing is deleted (decision 7).
- A child inherits the attributes and associations of its ancestors. They are not
  repeated on its card: the data dictionary keeps one owner per attribute.
- A child, or a parent, without association is not warned "no association".

### UI

| Action | How | Result |
|--------|-----|--------|
| Create | Tool "Héritage" (`H`): click the parent, then a child. `Esc` cancels | A triangle below the parent |
| Add a child | Tool `H`, click the triangle then an entity; or "Ajouter une fille" in the panel | |
| Remove a child | Cross in the panel, or delete the child entity | The last one removes the inheritance |
| Constraint | Drop-down "Contrainte": Aucune, X (exclusivité), T (totalité), XT (partition) | Written inside the triangle |
| Move | Drag the triangle | |
| Delete | Delete key on the selected triangle | Entities stay. Former identifier marks are not restored, undo does |

- Tool `H` on a parent that already has a triangle starts a new criterion; a
  child is added by clicking the triangle first.
- A line joins the parent to the apex, and one line each child to the base.
- Deleting the parent deletes its inheritances. Undo restores them.
- The "Identifiant" check box of a child entity is disabled.
- The "Contrainte" tool stays greyed out: it is for constraints between
  associations, which are out of scope.

### MCD to MLD

Three conversions exist [4][5]:

| Conversion | Tables | Price |
|------------|--------|-------|
| By reference | Parent and each child; the child key is also a foreign key to the parent | A join to read a child |
| Single table (absorbed by the parent) | One, with a discriminator column | Child columns all become nullable |
| Children only (pushed down) | One per child, repeating the parent columns | Valid with `T` or `XT` only; an association on the parent has no table to reference |

**This spec uses conversion by reference only** (decision 9). It applies to the
four constraints, keeps every column constraint of the MCD, and is recommended as
the default [5]. It is also what Looping does: children take the primary key of
the parent [6]. Some tools offer to copy the parent attributes into the children
[7]; we did not verify which options Looping itself has for this.

Rules:

- A child table has for primary key the columns of the primary key of its parent,
  with the same names, each `NOT NULL`, forming a foreign key to the parent.
- Its own attributes follow. No discriminator column is added.
- Keys are resolved from the root down, together with relative identifications,
  which may change the key of a parent. A cycle through both is refused.
- Associations of a child reference the child table; those of the parent
  reference the parent table.

### Worked example

`Personne (id_personne, nom_personne)`, specialised with `XT` into
`Etudiant (num_carte)` and `Enseignant (bureau)`.

```
Personne   (id_personne, nom_personne)
Etudiant   (#id_personne, num_carte)
Enseignant (#id_personne, bureau)
```

### SQL consequences

Keys and foreign keys are declarative. `X`, `T` and `XT` are not: they span
several tables, and PostgreSQL has no `CREATE ASSERTION`.

Looping does not change its script according to these constraints: the user
writes the code, in a field provided for it [8][9]. It is therefore **generated**
(decision 10), since a script that silently drops a stated rule is not faithful
to the MCD.

For each constrained inheritance, after the foreign keys: a function checking one
occurrence of the parent, and deferred constraint triggers calling it.

```sql
CREATE FUNCTION "neoloop_inheritance_1_check"(k INTEGER) RETURNS void LANGUAGE plpgsql AS $$
DECLARE n INTEGER;
BEGIN
    -- Serialises concurrent checks of the same occurrence.
    PERFORM 1 FROM "Personne" WHERE "id_personne" = k FOR NO KEY UPDATE;
    IF NOT FOUND THEN RETURN; END IF;
    n := (EXISTS (SELECT 1 FROM "Etudiant" WHERE "id_personne" = k))::int
       + (EXISTS (SELECT 1 FROM "Enseignant" WHERE "id_personne" = k))::int;
    -- XT: n <> 1. X: n > 1. T: n < 1.
    IF n <> 1 THEN
        RAISE EXCEPTION 'XT on Personne violated for %', k USING ERRCODE = 'check_violation';
    END IF;
END $$;

CREATE FUNCTION "neoloop_inheritance_1_trigger"() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP <> 'INSERT' THEN PERFORM "neoloop_inheritance_1_check"(OLD."id_personne"); END IF;
    IF TG_OP <> 'DELETE' THEN PERFORM "neoloop_inheritance_1_check"(NEW."id_personne"); END IF;
    RETURN NULL;
END $$;

CREATE CONSTRAINT TRIGGER "neoloop_inheritance_1" AFTER INSERT OR UPDATE ON "Personne"
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION "neoloop_inheritance_1_trigger"();
-- On each child table:
CREATE CONSTRAINT TRIGGER "neoloop_inheritance_1" AFTER INSERT OR UPDATE OR DELETE ON "Etudiant"
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION "neoloop_inheritance_1_trigger"();
```

- Checks run at `COMMIT`, so a parent and its child are inserted in one
  transaction, and an occurrence can move from a child to another.
- A composite key gives one parameter per column.
- `TRUNCATE` is not covered. Under `REPEATABLE READ`, two concurrent
  transactions can still break a constraint; `READ COMMITTED` and `SERIALIZABLE`
  are safe.
- Without constraint, nothing is generated.

The `XT` form of this script was tried by hand on PostgreSQL 17 for the refusal
of a missing child, a second child and the deletion of the only child, and for a
move between children. Concurrency was not tested; the tickets require it.

## 4. Files

New data, all optional:

| Field | Content |
|-------|---------|
| `model.associations[].legs[].cif_target` | `true` on a target leg, omitted otherwise |
| `model.associations[].cif_positions` | Where each CIF circle was moved, in leg order |
| `model.inheritances` | Parent, ordered children, constraint, position |

- N-ary associations need no change: the format already stores them.
- Version 0.1 ignores unknown fields. It would open a model with a CIF or an
  inheritance, and **lose them on the next save**. So a file that uses one of
  these features is written with `"version": 2`, which 0.1 refuses with a
  message.
- Any other model is still written as `"version": 1`, byte for byte as before.
- The new version reads both.
- Loading checks, as for other references: that the entities of an inheritance
  exist, the hierarchy rules, and that a CIF sits on three legs or more.
- A version 1 file with an association of three legs, written by hand or by an
  agent, already loads in 0.1 and keeps doing so.

This changes the data model and the format: it needs an ADR 0008, and an ADR
superseding 0003 for the new conversion rules.

## Release criteria

- The three worked examples can be drawn, saved, reopened and exported.
- Their scripts run on a real PostgreSQL in the automated tests, which also check
  that rows breaking a CIF or an inheritance constraint are rejected, two
  concurrent transactions included.
- A version 1 file is saved back unchanged.

## Proposed tickets

In this order, each usable on its own. Release 0.2 is tickets 1 to 5, release
0.3 is tickets 6 to 9, and each release ends with ticket 10.

1. `core` and `gui`: add and remove legs, rules and warnings of n-ary
   associations, identification limited to two legs
2. `transform`: n-ary associations to tables, alternate keys in the MLD, the SQL
   and the MLD view, ADR replacing 0003
3. `core`, format version 2 and ADR 0008: CIF, commands and checks
4. `gui`: CIF tool, panel and drawing
5. `transform`: keys from CIF, tested against PostgreSQL
6. `core` and format: inheritances, commands and rules
7. `gui`: inheritance tool, triangle and panel
8. `transform`: inheritance by reference, combined with identification
9. `sqlgen`: `X`, `T` and `XT` triggers, tested against PostgreSQL
10. README, CHANGELOG and release

## Out of scope

- Constraints between associations: `I`, `S`, and `X`, `T`, `XT` on legs
- Partial CIF, CIF across several associations
- Single table and children-only conversions, discriminator column
- Multiple inheritance
- Associations on associations (agrégation)
- Automatic decomposition of an association
- UML view, MCP tools for these objects, other SQL dialects

## Sources

Consulted on 2026-12-31. We found no official Looping documentation of these
features: what is said of Looping comes from forum posts, several of them by
Paprick, who from those posts appears to be its author. Nothing was tried in
Looping itself.

1. [FAQ Merise, developpez.com](https://merise.developpez.com/faq/?page=MCD): CIF
   (entry signed Nanci, 2004), constraints and inheritance
2. [Initiation à Merise, developpez.com](https://ineumann.developpez.com/tutoriels/merise/initiation-merise/):
   conversion rules, inheritance, CIF
3. [Looping forum, "CIF dépliées et compactées"](https://www.developpez.net/forums/d2099422/general-developpement/alm/outils/looping/cif-depliees-compactees/)
4. [S. Crozat, relational modelling course](https://stph.scenari-community.org/bdd/mod4.pdf):
   constraint notations and inheritance conversions
5. [OpenClassrooms, inheritance conversions](https://openclassrooms.edu/fr/courses/6938711-modelisez-vos-bases-de-donnees/7562106-transformez-vos-relations-d-heritage)
6. [Looping forum, inheritance and PostgreSQL](https://www.developpez.net/forums/d2134208/general-developpement/alm/outils/looping/heritage-postgresql/)
7. [Forum, inheritance from MCD to MLD](https://www.developpez.net/forums/d2136419/general-developpement/alm/modelisation/schema/transformation-heritage-mcd-mld/):
   the setting described is that of JMerise
8. [Looping forum, constraints from MCD to SQL](https://www.developpez.net/forums/d2176008/general-developpement/alm/outils/looping/contraintes-d-inclusion-mcd-code-sql/)
9. [Forum, exclusivity on inheritance](https://www.developpez.net/forums/d2164385/general-developpement/alm/modelisation/schema/contrainte-exclusivite-heritage/)

## Decisions

All taken on 2026-12-31.

| # | Question | Decision | Why |
|---|----------|----------|-----|
| 1 | A `0,1` or `1,1` leg on an association of three legs or more: forbid it, or only warn? | Warn | A diagram in progress stays editable; the script still keeps the rule |
| 2 | CIF: only "complete" ones (all the other legs determine the target), or also partial and multi-target ones as Looping allows? | Complete only | Strict Merise: a partial CIF means the association should be split |
| 3 | CIF drawing: textbook circle, or Looping's compact arrow on the leg? | Circle | It is what students see in class. The arrow can come later, the data is the same |
| 4 | With several candidate keys, who picks the primary key? | The application: max 1 legs first, then leg order | Predictable; Looping's author prefers leaving the choice to the user, which would be one more setting |
| 5 | Deleting one of three linked entities: delete the association, or only that leg? | Delete the association | With one leg less it no longer means the same thing. Undo restores it |
| 6 | How to write partition: `XT`, `+` or `P`? | `XT` | The most explicit, and used by the Merise sources |
| 7 | Making an entity a child when it has an identifier: convert it automatically, or refuse? | Convert, with a message | Every new entity has an identifier, so refusing would block the normal case |
| 8 | Allow a child with two parents? | No | Which key it would take is undefined; no source gave a rule |
| 9 | Inheritance to tables: one conversion, or let the user choose among three? | By reference only | It is correct for all constraints; the others can be added without changing files |
| 10 | `X`, `T`, `XT` in SQL: generate triggers, write a comment only, or leave it to the user as Looping does? | Generate PostgreSQL triggers | The script then enforces what the diagram says. Cost: longer script, PL/pgSQL only |
| 11 | Delivery: one release with everything, or n-ary and CIF first, inheritance next? | Two releases: n-ary and CIF in 0.2, inheritance in 0.3 | Tickets 1 to 5 are useful alone and do not depend on inheritance |
