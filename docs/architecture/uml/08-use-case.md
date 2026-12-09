# UML use case diagrams: the delivery workflow, and the foundation's owner goals

- **UML 2.5.1 type:** use case diagram (behavioural), chapter "UseCases".
- **Mermaid form:** `usecase-beta` (Mermaid 12.0.0 and later; GitHub renders 12.3.0). Actors, use cases in ellipses, a system boundary, associations, and «include» and «extend». Disposition: **Adopt**, with one caveat: the syntax is beta and may change in a backwards-incompatible way (Mermaid docs, "Use case diagrams").
- **Subjects:** (1) the delivery workflow (STD-02 roles); (2) the MEEP system's owner goals from spec 002 US1 to US6.
- **Question answered:** who takes part in each step, and which steps are always part of another.

## 1. The delivery workflow

```mermaid
usecase-beta
direction LR
actor Owner
actor ORC("ORC orchestrator")
actor Builder("Builder session")
actor Codex("Codex reviewer")
actor TPM("TPM reviewer")
actor CI("GitHub CI")
systemBoundary delivery["Delivery workflow"]
  Answer("Answer owner questions")
  AuthProto("Authorize prototype")
  AuthBuild("Authorize build start")
  Draft("Draft directive")
  Prototype("Prototype directive in a fork")
  Recheck("Re-check prototype")
  Build("Build and open draft PR")
  Checks("Run all-green and CodeQL")
  Review("Review PR")
  Addendum("Apply addendum for a finding")
  GoMerge("Give per-PR merge go")
  Merge("Squash-merge at head SHA")
  Lesson("Record lesson in process log")
  PreCheck("Pre-send check of the directive (A5)")
  Audit("Conformance audit of the PR (Part B)")
  Design("Write wave design package (WDP)")
  Feasible("Check WDP feasibility, at most two rounds")
end
Owner --> Draft
Owner --> Answer
Owner --> AuthProto
Owner --> AuthBuild
Owner --> GoMerge
ORC --> Draft
ORC --> Prototype
ORC --> Recheck
ORC --> Merge
ORC --> Lesson
Builder --> Build
Builder --> Addendum
CI --> Checks
Codex --> Review
TPM --> Design
TPM --> PreCheck
TPM --> Audit
TPM --> Lesson
ORC --> Feasible
Design ..> : include Feasible
Design ..> : include Answer
Draft ..> : include Design
Draft ..> : include Answer
Prototype ..> : include AuthProto
Build ..> : include AuthBuild
Build ..> : include Checks
Merge ..> : include GoMerge
AuthBuild ..> : include PreCheck
Merge ..> : include Audit
Addendum ..> : extend Review
```

**What to notice:** the design comes first: the TPM's wave design package is checked by the ORC and answered by the owner before any directive is drafted. Then the owner gates every stage by name: "draft X" starts the directive, "prototype X" the fork, "start X" the builder, and the merge go the merge. No builder starts without "start X". The work inside each stage is the ORC's, a builder's or a check's.

Notes:
- The owner initiates `Draft directive` ("draft X"), and answers and gates often arrive in one message, for example "D63-A D64-A D65-A, prototype T070" or "D62-A, one PR, start 4d2".
- `Draft directive` includes `Answer owner questions` because a directive is not sent until every owner-facing choice is answered (STD-02 A5 item 8).
- `Apply addendum` extends `Review PR` at the extension point "finding raised"; it runs only when Codex raises a finding (CLAUDE.md rule 11).
- `Merge` includes the merge go: the ORC merges only with the owner's go for that PR, at any hour (the ENG-04 no-change window was lifted, D179).
- `Draft directive` includes `Write wave design package`: the TPM designs each wave first, the ORC checks feasibility (at most two rounds, then the owner decides), and the owner answers the package's questions before the ORC drafts (STD-02 section 2, "Design-first sequence"; ENG-05 item 1).
- `Authorize build start` includes the TPM's `Pre-send check`, which now includes A5 item 12, "Design match": the directive is checked against its wave design package (A5 runs before "start X"), and `Merge` includes its `Conformance audit` (STD-02 section 2, A5 and Part B). The TPM never checks a directive it drafted; then the ORC checks it.

## 2. The foundation's owner goals (spec 002)

```mermaid
usecase-beta
direction LR
actor Owner
actor Feature("Feature code, spec 001 and 010")
actor Keychain("OS keychain")@{ type: hollow }
systemBoundary meep["Meep foundation, spec 002"]
  Open("Open my encrypted store, US1")
  Recover("Open with the recovery key, US1")
  Save("Save a record with its envelope, US2")
  Delete("Delete a record for good, US3")
  History("See the tamper-evident history, US4")
  Backup("Take and restore a backup, US5")
  Local("Reach Meep only from this machine, US6")
end
Owner --> Open
Owner --> Recover
Owner --> History
Owner --> Backup
Owner --> Local
Feature --> Save
Feature --> Delete
Keychain --> Open
Recover ..> : extend Open
```

**What to notice:** the owner never saves or deletes a record directly; features do it through the ports, and the keychain is a secondary actor that only the open path uses.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Extension point named in the base use case | In the notes | The extension point compartment |
| Subject classifier keyword | Boundary title | The `«subsystem»` or similar keyword |
| Secondary actor placement (right side by convention) | Hollow actor style in diagram 2 | Layout is automatic |
