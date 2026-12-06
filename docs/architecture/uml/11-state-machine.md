# UML state machine diagram: the life of a pull request

- **UML 2.5.1 type:** state machine diagram (behavioural state machine), chapter "StateMachines".
- **Mermaid form:** `stateDiagram-v2`, with composite states, a choice pseudostate and notes. Disposition: **Adopt**.
- **Subject:** the delivery workflow: one pull request driven by a directive. The store's own lifecycle is already drawn in `../v1-poc-diagrams.md` ("Store lifecycle") and is not repeated here.
- **Question answered:** which events move a PR forward, and which send it back?

```mermaid
stateDiagram-v2
    [*] --> Draft: builder opens draft PR
    state Draft {
        [*] --> Checking
        Checking --> Red: a job fails
        Red --> Checking: builder pushes a fix
        Checking --> Green: all-green and CodeQL pass
    }
    Draft --> Draft: [Green and tree difference is a defect] / addendum
    Draft --> InReview: ORC marks ready [Green and (tree matches or difference expected)]
    state InReview {
        [*] --> Reviewing
        Reviewing --> FindingOpen: Codex finding
        FindingOpen --> Rechecking: addendum pushed
        Rechecking --> Reviewing: all-green again
        Reviewing --> Clean: every thread answered or resolved
    }
    InReview --> Audited: Clean / TPM Part B audit
    Audited --> AwaitingGo: audit clear or deviations reported
    AwaitingGo --> Held: owner go received
    Held --> Held: GitHub merges main in [no conflict, same patch-id, checks green, no open alert, gate shows a review or a stated skip]
    Held --> AwaitingGo: head moves any other way / a new go is needed
    state window <<choice>>
    Held --> window
    window --> Merged: [outside 00:00 to 06:00 CT]
    window --> Held: [inside the window] wait
    Merged --> [*]

    note right of Merged
        Squash-merged pinned to the head SHA, no trailers.
        Lessons go to the process log as PL-NN.
    end note
```

**What to notice:** an addendum never skips a state: a pushed fix always returns to checking, and the merge needs the TPM's audit, the owner's go and the time window (ENG-04, D35). A go survives only an update that changes no line of the PR's own diff (same patch-id; ENG-05 item 4 as amended 2026-12-06, D114-A); any other head move needs a new go. The window still applies after such an update.

## Notes

- Transition labels follow UML `trigger [guard] / effect` where Mermaid's single label allows it.
- A PR can also be closed without merge from any state; that transition is left out for readability.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Trigger, guard and effect as separate parts | One free-text label | Mermaid does not parse them |
| Time event `at(06:00 CT)` | Choice pseudostate and a guard | A true time trigger |
| Exit from a nested state straight out of the composite | Transitions from the composite | Mermaid draws them from the composite boundary |
