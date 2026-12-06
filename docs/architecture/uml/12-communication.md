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
    PL[("Process log")]

    ORC -- "1: directive with questions<br/>12: merge request with head SHA" --> Owner
    Owner -- "2: answers, for example D63-A<br/>13: per-PR merge go" --> ORC
    ORC -- "3: prototype EXACT text<br/>9.1*: prototype addendum" --> Fork
    Fork -- "4: dry-run tree and evidence" --> ORC
    ORC -- "5: re-check (PL-46)<br/>6: directive file<br/>9.2*: addendum directive" --> Builder
    Builder -- "7: draft PR<br/>9.3*: fix pushed" --> GH
    GH -- "8: all-green and CodeQL result" --> ORC
    ORC -- "8.1: tree check, mark ready<br/>9.4*: answer and resolve thread<br/>14: squash-merge at head SHA" --> GH
    GH -- "8.2: review request (VZ-02)" --> Codex
    Codex -- "9*: finding" --> GH
    ORC -- "15: PL-NN lesson" --> PL
```

**What to notice:** the ORC has a link to every other participant and the builder has links only to the ORC and GitHub; a finding (9*) reaches the builder only through the ORC.

## Notes

- `*` marks messages that repeat once per Codex finding (UML recurrence).
- Message 5 is the ORC re-checking the prototype itself; it is drawn on the ORC-to-builder link only because the builder cannot start until it passes. In UML it would be a self-message on the ORC.
- Message 14 happens only outside 00:00 to 06:00 CT (ENG-04, D35).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Message arrow beside the link, one per message | All messages on one link label | The per-message direction on a two-way link |
| Self-link for a self-message | Folded into another link (message 5) | A loop link on the ORC |
| Lifeline name `name : Type` | Plain name | The type part |
