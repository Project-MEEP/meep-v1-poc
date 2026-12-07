# UML interaction overview diagram: the directive cycle as linked interactions

- **UML 2.5.1 type:** interaction overview diagram (behavioural), chapter "Interactions", section "Interaction Overview Diagrams".
- **Mermaid form:** `flowchart`. Each `ref` node is an interaction use (a frame that refers to an interaction drawn elsewhere), and one inline sequence fragment is drawn as a subgraph; diamonds are decision nodes. Disposition: **Adapt**. Mermaid cannot nest a sequence diagram inside a flowchart, so the referenced interactions are named and linked, not drawn inline.
- **Subject:** the delivery workflow at the highest level, tying together `09-sequence.md`, `10-activity.md` and `11-state-machine.md`.
- **Question answered:** what are the reusable interactions, and in what order do they run?

```mermaid
flowchart TB
    init(["start"])
    refDesign["ref: TPM wave design package, ORC feasibility, owner answers<br/>(09-sequence.md steps 1-6)"]
    dFeas{"feasible within<br/>two rounds?"}
    ownerDecides["Owner decides"]
    refDirective["ref: draft X, directive, answers and prototype X<br/>(09-sequence.md steps 7-9)"]
    refPrototype["ref: Prototype and dry run<br/>(09-sequence.md steps 10-14)"]
    d1{"re-check passes?"}
    refA5["ref: TPM A5 pre-send check<br/>(09-sequence.md steps 15-17)"]
    dA5{"A5 clear?"}
    refBuild["ref: start X, build and CI<br/>(09-sequence.md steps 18-21)"]
    dCI{"all-green and<br/>CodeQL pass?"}
    dTree{"PR tree matches<br/>dry-run tree?"}
    refReview["ref: ready and Codex review<br/>(09-sequence.md steps 22-28)"]
    d3{"finding?"}
    inv{"ORC investigates:<br/>a defect?"}

    subgraph addendum["sd Addendum (inline)"]
        direction LR
        a1["ORC (or a fork): prototype addendum,<br/>dry run both sides"] --> a2["Builder: push fix"] --> a3["ORC: answer and<br/>resolve thread"]
    end

    refAudit["ref: TPM Part B audit<br/>(09-sequence.md steps 29-31)"]
    refMerge["ref: Merge go and merge<br/>(09-sequence.md steps 32-35)"]
    fin(["end of cycle"])

    init --> refDesign --> dFeas
    dFeas -- yes --> refDirective
    dFeas -- "no, after two rounds" --> ownerDecides --> refDirective
    refDirective --> refPrototype --> d1
    d1 -- no --> refPrototype
    d1 -- yes --> refA5 --> dA5
    dA5 -- "no, findings" --> refPrototype
    dA5 -- yes --> refBuild --> dCI
    dCI -- no --> addendum
    dCI -- yes --> dTree
    dTree -- no --> inv
    inv -- yes --> addendum
    inv -- "no, expected difference" --> refReview
    dTree -- yes --> refReview --> d3
    d3 -- yes --> addendum
    addendum -- "fix pushed, CI runs again" --> dCI
    d3 -- no --> refAudit --> refMerge --> fin
```

**What to notice:** the TPM's design package opens the cycle, before any directive, and the TPM's two checks bracket the build: the A5 check before "start X", the audit before the merge go. Only one interaction, the addendum, can run more than once, and it always re-enters at the CI check, never at "Merge". The tree check runs only after a green CI, so neither outcome of the ORC's investigation can skip `all-green` (ENG-03). The owner gates three entries by name: "draft X", "prototype X" and "start X".

## Notes

- Step numbers refer to the `autonumber` steps of `09-sequence.md` diagram 1.
- The final node is named `fin`, not `end`, because `end` is a reserved word in Mermaid flowcharts.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Interaction use frame with `ref` in the corner | Rectangle labelled `ref:` | The frame notation and a link to the referenced diagram |
| Inline interaction drawn as a sequence | Subgraph with three actions | Lifelines and messages |
| Fork and join | Not needed here | Not drawn |
