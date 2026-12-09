# UML communication diagram: who talks to whom in one directive cycle

- **UML 2.5.1 type:** communication diagram (behavioural), chapter "Interactions", section "Communication Diagrams".
- **Mermaid form:** `flowchart`. Nodes are lifelines; each link carries its messages with UML sequence numbers (`1`, `2`, `9.1` for a nested step, `*` for iteration). Disposition: **Adapt**. Mermaid has no communication diagram; this keeps the UML numbering and the links, but the message arrows are drawn as the link direction rather than as small arrows beside the link.
- **Subject:** the delivery workflow: the same interaction as `09-sequence.md` diagram 1, arranged by who is linked to whom instead of by time.
- **Question answered:** which participants have a direct link, and how many messages cross each link?

```mermaid
flowchart LR
    Owner(["Owner"])
    ORC["ORC orchestrator"]
    Fork["Prototype fork"]
    Builder["Builder session"]
    GH["GitHub PR and CI"]
    Codex["Codex reviewer"]
    TPM["TPM reviewer"]
    PL[("Process log")]

    ORC -- "0.3: the package's D-questions<br/>2: directive with questions<br/>15: merge request with head SHA and audit result" --> Owner
    Owner -- "0.4: answers, package confirmed<br/>1: draft X<br/>3: answers and prototype X<br/>7: start X<br/>16: per-PR merge go" --> ORC
    ORC -- "4: prototype EXACT text<br/>11.1*: prototype addendum, when a fork is used" --> Fork
    Fork -- "5: dry-run tree and evidence" --> ORC
    ORC -- "6: re-check (PL-46)<br/>8: directive file<br/>11.2*: addendum directive" --> Builder
    Builder -- "9: draft PR<br/>11.3*: fix pushed" --> GH
    GH -- "10: all-green and CodeQL result" --> ORC
    ORC -- "10.1 [all-green]: tree check, mark ready<br/>11.4*: answer and resolve thread<br/>17: squash-merge at head SHA" --> GH
    GH -- "10.2: review request (VZ-02)" --> Codex
    Codex -- "11*: finding" --> GH
    ORC -- "18: PL-NN lesson" --> PL
    ORC -- "0.2*: feasibility findings, at most two rounds<br/>6.1: A5 request<br/>12: audit request" --> TPM
    TPM -- "13: replay commits, read CI and the AI review gate line" --> GH
    TPM -- "0.1: wave design package<br/>6.2: clear or findings, design match included<br/>14: audit result (docs PR)" --> ORC
    TPM -- "18.1: lessons and retrospectives" --> PL
```

**What to notice:** the ORC has a link to every other participant and the builder has links only to the ORC and GitHub; the owner's four messages (1, 3, 7, 16) all go to the ORC, and a finding (11*) reaches the builder only through the ORC. The TPM talks to the ORC, reads GitHub and keeps the process records (ENG-05 item 1): it checks, it never builds or merges (STD-02 section 2).

## Notes

- `*` marks messages that repeat once per Codex finding (UML recurrence).
- Message 11.1* goes to a fork only when one is used; the ORC often prototypes an addendum itself, which would be a self-message.
- Message 6 is the ORC re-checking the prototype itself; it is drawn on the ORC-to-builder link only because the builder cannot start until it passes. In UML it would be a self-message on the ORC.
- Message 10.1 carries the guard `[all-green]`: the tree check and the ready mark happen only after a green CI (ENG-03).
- Message 7 ("start X") is the build gate: no builder starts without it.
- Message 17 can happen at any hour (the ENG-04 no-change window was lifted, D179).
- Messages 0.1 to 0.4 are the design-first stage (STD-02 section 2): the TPM's wave design package, the ORC's feasibility findings (repeated at most twice, then the owner decides), and the owner's answers. They come before "draft X".
- Messages 6.1 and 6.2 are the A5 pre-send check, including item 12, "Design match", run after the ORC's own re-check and before "start X". Messages 12 to 14 are the Part B audit, after the last review thread and before the merge request (STD-02). The numbering follows `09-sequence.md` diagram 1 in order, not its step numbers.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Message arrow beside the link, one per message | All messages on one link label | The per-message direction on a two-way link |
| Self-link for a self-message | Folded into another link (message 5) | A loop link on the ORC |
| Lifeline name `name : Type` | Plain name | The type part |
