# UML diagrams for MEEP v1 PoC

All 14 diagram types of UML 2.5.1 (OMG formal/17-12-05), drawn in Mermaid so that GitHub renders them. They cover two subjects:

- **The MEEP system:** the Rust workspace of spec 002 (`meep-core`, `meep-storage`, `meep-backup`, `meep-web`, `tests/acceptance`), read from the code at `main` 318d371 and from `specs/002-foundation/`. First drawn at 9945540; refreshed 2026-12-06 for waves 6a to 6d1 and the TPM's role in the delivery workflow.
- **The delivery workflow:** how a directive becomes a merged PR (STD-02, `docs/standards/SOP-DIRECTIVES.md`; CLAUDE.md rules 5 and 11; ENG-03; ENG-04).

These build on [`../v1-poc-diagrams.md`](../v1-poc-diagrams.md), which already holds the functional view, the store tables, the key hierarchy and the store lifecycle. Those are not repeated here.

**Renderer.** GitHub rendered Mermaid **12.3.0** when these were checked on 2026-12-05 (an `info` diagram on this branch). Two forms used here are beta in that version: `usecase-beta` (12.0.0 and later) and `swimlane-beta` (11.16.0 and later). Beta syntax may change in a backwards-incompatible way, so re-check those two files when GitHub upgrades Mermaid.

## Structural diagrams

| File | UML type | Subject | What it shows |
|---|---|---|---|
| [01-class.md](01-class.md) | Class | System | The three feature-facing ports plus `FoundationLog`, the envelope, the batch types, and which types realize the ports |
| [02-object.md](02-object.md) | Object | System | A snapshot after first run with one name saved: header, two key slots, envelope, wrapped key, two log entries (synthetic values) |
| [03-component.md](03-component.md) | Component | System | The crates as components, the interfaces they provide and use, and the only two that reach the database and the keychain |
| [04-deployment.md](04-deployment.md) | Deployment | System and workflow | Where Meep runs on the owner's machine; where sessions, worktrees, CI and Codex run |
| [05-composite-structure.md](05-composite-structure.md) | Composite structure | System | The parts inside `Records` and the two ports through which features reach them |
| [06-package.md](06-package.md) | Package | System | 15 modules across the four crates, and that every cross-crate dependency points toward `meep-core` |
| [07-profile.md](07-profile.md) | Profile | Workflow | Stereotypes for the workflow artifacts (directive, addendum, decision, dry run, PR, PL entry) and the tagged values each must carry |

## Behavioural diagrams

| File | UML type | Subject | What it shows |
|---|---|---|---|
| [08-use-case.md](08-use-case.md) | Use case | Workflow and system | Who takes part in each workflow step; the owner's goals for the foundation (spec 002 US1 to US6) |
| [09-sequence.md](09-sequence.md) | Sequence | Workflow and system | One directive from draft to merge, with the findings loop; one `RecordStore::save` in one transaction |
| [10-activity.md](10-activity.md) | Activity | Workflow | The workflow in partitions by owner of each step, with every loop back through CI |
| [11-state-machine.md](11-state-machine.md) | State machine | Workflow | The life of a PR from draft to merged |
| [12-communication.md](12-communication.md) | Communication | Workflow | The same cycle as the sequence, arranged by link, with UML message numbers |
| [13-interaction-overview.md](13-interaction-overview.md) | Interaction overview | Workflow | The cycle as linked interactions, with the addendum as the only repeatable one |
| [14-timing.md](14-timing.md) | Timing | Workflow | Historical: one PR held by the former 00:00 to 06:00 CT no-merge window (ENG-04, D35; lifted 2026-12-08, D179); times are illustrative |

## Standards alignment (comply or explain)

UML 2.5.1 is the standard for every element. Mermaid is the drawing tool, chosen because GitHub renders it in place. The disposition says how far each Mermaid form departs from UML notation:

- **Adopt:** a native Mermaid form exists for this UML type.
- **Adapt:** a nearby Mermaid form, tailored, with what is lost said in the file.
- **Deviate:** no form keeps the type's defining notation; the file names the missing part.

| Element | UML 2.5.1 type | Mermaid form | Disposition | Reason |
|---|---|---|---|---|
| Ports and record types | Class | `classDiagram` | Adopt | Native classes, interfaces, realization, multiplicity |
| Store snapshot | Object (InstanceSpecification) | `classDiagram` with `name : Type` boxes and values | Adapt | No instance notation; the underline is lost |
| Crates and interfaces | Component | `flowchart` with «component», circles for provided interfaces, `«use»` arrows | Adapt | No component, lollipop or socket shapes |
| Run time and delivery nodes | Deployment | `architecture-beta` (11.1.0 and later) | Adapt | Groups for nodes, services for artifacts; edges cannot carry protocol labels |
| Inside `Records` | Composite structure | `flowchart` with subgraph, part nodes and `port:` nodes | Deviate | Ports cannot sit on the boundary; this is a sketch, not UML notation |
| Crates and modules | Package | `flowchart` subgraphs and dashed dependencies | Adapt | No folder shape; `classDiagram` namespaces cannot carry dependencies; «import» and «access» look the same |
| Workflow stereotypes | Profile | `classDiagram` with «stereotype» and «metaclass» | Deviate | No extension arrow (filled triangle); drawn as an association labelled `extends` |
| Workflow and owner goals | Use case | `usecase-beta` (12.0.0 and later) | Adopt | Native actors, use cases, boundary, «include», «extend»; beta syntax |
| Directive cycle, record save | Sequence | `sequenceDiagram` | Adopt | Native lifelines, messages and combined fragments |
| Workflow with owners | Activity | `swimlane-beta` (11.16.0 and later) | Adapt | Partitions are native; fork and join bars, object nodes and time events are not |
| PR life | State machine | `stateDiagram-v2` | Adopt | Native states, composite states, choice, notes |
| Directive cycle by link | Communication | `flowchart` with numbered messages on links | Adapt | No per-message arrows beside links |
| Cycle overview | Interaction overview | `flowchart` with `ref:` nodes and one inline subgraph | Adapt | Interaction uses are named, not drawn as frames |
| Merge window (historical, lifted 2026-12-08, D179) | Timing | `gantt` | Deviate | No state axis and no messages; durations and overlap only |

Totals: Adopt 4, Adapt 7, Deviate 3.

Forms considered and not used: `C4` diagrams (a different notation, not UML), `zenuml` (sequence only, already native), `block-beta` (no UML meaning for its blocks), `timeline` (no lifelines).

## Conventions

- Each file states its UML type, Mermaid form, disposition, subject, the question it answers, its sources, one "what to notice" line under each diagram, and a "What Mermaid loses" table.
- Spec and decision IDs are cited where a rule comes from (CLAUDE.md rule 8).
- All values in the object diagram are synthetic (CLAUDE.md rule 4).
- When the code changes, re-read the sources named in each file. Diagrams record `main` 318d371 (the profile diagram was re-read and needed no change; the deployment diagram's pin was updated).
