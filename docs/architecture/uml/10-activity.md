# UML activity diagram: the delivery workflow with partitions

- **UML 2.5.1 type:** activity diagram (behavioural), chapter "Activities", with activity partitions.
- **Mermaid form:** `swimlane-beta` (Mermaid 11.16.0 and later; GitHub renders 12.3.0). Lanes are activity partitions; rectangles are actions; diamonds are decision and merge nodes; the stadium shapes are the initial and final nodes. Disposition: **Adapt**: the syntax is beta, and Mermaid has no fork or join bar, object nodes or pins.
- **Subject:** the delivery workflow, one directive from draft to merge.
- **Question answered:** who owns each step, and where does work go back round?

```mermaid
swimlane-beta TB
  subgraph owner [Owner]
    answerWdp[Answer the design package questions by decision ID]
    ownerDecides[Decide when feasibility is still open after two rounds]
    start([Owner says draft X])
    answer[Answer questions by decision ID]
    gateProto[Authorize prototype, says prototype X]
    gateStart[Authorize build, says start X]
    go[Give per-PR merge go]
  end
  subgraph orc [ORC orchestrator]
    feas{Feasible? At most two rounds}
    draft[Draft STD-02 directive with owner questions]
    recheck{Prototype re-check passes? PL-46}
    tree{PR tree equals dry-run tree?}
    investigate{ORC investigates: mismatch is a defect?}
    ready[Mark PR ready]
    resolve[Answer and resolve thread]
    window{Outside 00:00 to 06:00 CT?}
    wait[Wait until 06:00 CT]
    merge[Squash-merge at head SHA, no trailers]
    log[Record lessons as PL-NN]
    done([Merged])
  end
  subgraph fork [Prototype fork]
    proto[Prototype EXACT directive text]
    dry[Two-sided dry run, fail-closed accept block, PL-61 PL-63 PL-64 walks]
  end
  subgraph tpm [TPM reviewer]
    wdp([TPM writes the wave design package])
    revise[Revise the package]
    a5{A5 pre-send check clear, design match included?}
    audit[Part B audit: replay commits, re-run accept, read the AI review gate line]
  end
  subgraph builder [Builder session]
    build[Apply directive in own worktree, open draft PR]
    fix[Apply addendum directive]
  end
  subgraph checks [CI and Codex]
    ci{all-green and CodeQL pass?}
    review{Codex finding?}
  end

  wdp --> feas
  feas -->|no, round 1| revise --> feas
  feas -->|no, after round 2| ownerDecides --> answerWdp
  feas -->|yes| answerWdp --> start
  start --> draft --> answer --> gateProto --> proto --> dry --> recheck
  recheck -->|no| proto
  recheck -->|yes| a5
  a5 -->|no, findings by line| proto
  a5 -->|yes| gateStart --> build --> ci
  ci -->|no| fix
  ci -->|yes| tree
  tree -->|no| investigate
  investigate -->|yes, addendum| fix
  investigate -->|no, expected difference| ready
  tree -->|yes| ready --> review
  review -->|yes, addendum prototyped and dry-run| fix
  fix --> ci
  review -->|no| resolve --> audit --> go --> window
  window -->|no| wait --> merge
  window -->|yes| merge --> log --> done
```

**What to notice:** the flow starts with the TPM's wave design package, not with "draft X"; the ORC checks it for at most two rounds before the owner decides. After that, every loop back goes through the builder and then through CI again, so no change reaches the merge without a fresh `all-green`; and the owner's lane gates each stage: draft, prototype, build start and merge. The TPM's lane sits at the two gates the ORC does not judge alone: the order before the build starts (A5) and the build before the go (Part B audit, STD-02).

An update-only re-merge after the go (ENG-05 item 4) is left out; `11-state-machine.md` draws it.

## Notes

- **Simplification:** a Codex finding is shown going straight to the builder. In practice the ORC first prototypes and dry-runs the addendum on both sides (the label on that edge), in its own scratch worktree or in a fork, then hands it over; see `09-sequence.md`.
- A tree mismatch is not automatically a defect. The ORC investigates first; for 4d2 the only difference was the D62-A status line recorded after the dry run, which was expected and accepted.
- The owner's answers and a gate often come in one message, for example "D62-A, one PR, start 4d2".
- `Answer and resolve thread` runs for every thread, before the merge go (CLAUDE.md rule 11).
- `Wait until 06:00 CT` stands for a UML accept time event action. It is drawn as a plain action because `swimlane-beta` in Mermaid 12.3.0 fails to render a self-loop edge (checked 2026-12-05). ENG-04's incident exception (D5-A) is not drawn.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Fork and join bars (parallel flows) | Not drawn | The workflow is drawn as sequential |
| Object nodes (the directive file, the PR) | Named in action labels | Object flow edges |
| Accept time event action (wait until 06:00) | Plain action `Wait until 06:00 CT` | The hourglass time event symbol |
| Separate decision and merge nodes | Decision diamonds only | Merges are implied where arrows meet |
