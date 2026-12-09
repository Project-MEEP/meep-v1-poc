# UML timing diagram: one PR across a night and the merge window

> **Historical (superseded 2026-12-08, D179).** The owner lifted the no-change window: "I'm also lifting the hours for changing because I now have an accountable system." This diagram shows the rule as it stood under ENG-04 (D35, D5-A); merges now happen at any hour under the normal gates.

- **UML 2.5.1 type:** timing diagram (behavioural), chapter "Interactions", section "Timing Diagrams".
- **Mermaid form:** `gantt`. Each section is a lifeline; each bar is the time that lifeline spends in one state; the `crit` bar is the no-merge window. Disposition: **Deviate**. A UML timing diagram plots state (on a vertical axis) against time for each lifeline, with state changes as steps and messages between lifelines. `gantt` has no state axis and no messages, so it can show durations and overlap but not the step shape or the cause of each change.
- **Subject:** the delivery workflow and the merge window: no merge or push to `main` between 00:00 and 06:00 US Central time (ENG-04, owner decision D35; the incident exception D5-A is not drawn).
- **Question answered:** what happens when a PR is ready to merge inside the window?
- **Times are illustrative (estimate)**, chosen to show the rule. They are not measurements from a real PR.

```mermaid
gantt
    title One PR, merge go given at 00:15 CT, merged after 06:00 CT
    dateFormat YYYY-MM-DD HH:mm
    axisFormat %H:%M
    tickInterval 2hour

    section Main branch
    Open for merges           :done, m1, 2026-01-01 17:00, 7h
    No-merge window ENG-04 D35 :crit, m2, 2026-01-02 00:00, 6h
    Open for merges           :done, m3, 2026-01-02 06:00, 4h

    section PR
    Draft with CI running     :active, p1, 2026-01-01 20:00, 2h
    In review                 :p2, after p1, 105m
    Audited by the TPM        :p2b, after p2, 15m
    Awaiting owner go         :p3, after p2b, 15m
    Held by window            :crit, p4, 2026-01-02 00:15, 2026-01-02 06:30
    Merged                    :milestone, p5, 2026-01-02 06:30, 0h

    section Owner
    Answers package questions :milestone, ow, 2026-01-01 17:00, 0h
    Says draft X              :milestone, o0, 2026-01-01 17:30, 0h
    Answers and prototype X   :milestone, o1, 2026-01-01 18:00, 0h
    Says start X              :milestone, o3, 2026-01-01 20:00, 0h
    Gives merge go            :milestone, o2, 2026-01-02 00:15, 0h

    section TPM
    Writes design package     :tw, 2026-01-01 15:00, 90m
    A5 pre-send check         :t0, 2026-01-01 19:00, 45m
    Part B audit              :t1, 2026-01-01 23:45, 15m

    section ORC
    Feasibility check         :rf, 2026-01-01 16:30, 30m
    Drafts directive          :r0, 2026-01-01 17:30, 30m
    Prototype and re-check    :r1, 2026-01-01 18:00, 1h
    Watches CI and review     :r2, 2026-01-01 20:00, 2026-01-02 00:15
    Merges at head SHA        :milestone, r3, 2026-01-02 06:30, 0h
```

**What to notice:** the PR exists only after the owner's "start X" at 20:00, and the owner's go at 00:15 does not merge the PR; it waits, in the "Held" state, until the window ends, and the merge runs after 06:00 pinned to the same head SHA.

## Notes

- Work on branches and draft PRs goes on inside the window (ENG-04 item 1); only `main` is closed.
- The merge is pinned to the head SHA (`gh pr merge --match-head-commit`). If a push lands while the PR is held, the head moves and the pinned merge is refused, so the change cannot slip in under an earlier go. One exception (ENG-05 item 4 as amended 2026-12-06, D114-A): GitHub merging `main` into the branch with no conflict keeps the go when the PR's patch-id is unchanged, every check passes with no open code-scanning alert, the AI review gate shows a review that ran or a stated skip, and it is outside the window.
- The TPM's wave design package comes first (15:00), the ORC checks its feasibility, and the owner answers its questions before "draft X" (STD-02 section 2).
- The TPM's A5 check, including item 12 "Design match", runs between the ORC's prototype and the owner's "start X"; its audit runs after the review is clean and before the go.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| State or condition axis per lifeline | One bar per state | The step-shaped timeline |
| Messages between lifelines | Not drawn | What caused each change; see `09-sequence.md` |
| Duration and time constraints `{d..2d}` | Bar lengths and a `crit` bar | Formal constraints |
| Time ruler shared by lifelines | Gantt axis | Same idea, no loss |
