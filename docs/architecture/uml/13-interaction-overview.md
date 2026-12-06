# UML interaction overview diagram: the directive cycle as linked interactions

- **UML 2.5.1 type:** interaction overview diagram (behavioural), chapter "Interactions", section "Interaction Overview Diagrams".
- **Mermaid form:** `flowchart`. Each `ref` node is an interaction use (a frame that refers to an interaction drawn elsewhere), and one inline sequence fragment is drawn as a subgraph; diamonds are decision nodes. Disposition: **Adapt**. Mermaid cannot nest a sequence diagram inside a flowchart, so the referenced interactions are named and linked, not drawn inline.
- **Subject:** the delivery workflow at the highest level, tying together `09-sequence.md`, `10-activity.md` and `11-state-machine.md`.
- **Question answered:** what are the reusable interactions, and in what order do they run?

```mermaid
flowchart TB
    init(["start"])
    refDirective["ref: Directive and owner answers<br/>(09-sequence.md steps 1-2)"]
    refPrototype["ref: Prototype and dry run<br/>(09-sequence.md steps 3-7)"]
    d1{"re-check passes?"}
    refBuild["ref: Build and CI<br/>(09-sequence.md steps 8-10)"]
    d2{"tree matches dry run<br/>and all-green?"}
    refReview["ref: Codex review<br/>(09-sequence.md steps 11-12)"]
    d3{"finding?"}

    subgraph addendum["sd Addendum (inline)"]
        direction LR
        a1["ORC: prototype addendum,<br/>dry run both sides"] --> a2["Builder: push fix"] --> a3["ORC: answer and<br/>resolve thread"]
    end

    refMerge["ref: Merge go and merge<br/>(09-sequence.md critical fragment)"]
    fin(["end of cycle"])

    init --> refDirective --> refPrototype --> d1
    d1 -- no --> refPrototype
    d1 -- yes --> refBuild --> d2
    d2 -- no --> addendum
    d2 -- yes --> refReview --> d3
    d3 -- yes --> addendum
    addendum --> refBuild
    d3 -- no --> refMerge --> fin
```

**What to notice:** only one interaction, the addendum, can run more than once, and it always re-enters at "Build and CI", never at "Merge".

## Notes

- Step numbers refer to the `autonumber` steps of `09-sequence.md` diagram 1.
- The final node is named `fin`, not `end`, because `end` is a reserved word in Mermaid flowcharts.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Interaction use frame with `ref` in the corner | Rectangle labelled `ref:` | The frame notation and a link to the referenced diagram |
| Inline interaction drawn as a sequence | Subgraph with three actions | Lifelines and messages |
| Fork and join | Not needed here | Not drawn |
