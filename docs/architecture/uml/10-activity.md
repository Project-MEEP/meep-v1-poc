# UML activity diagram: the delivery workflow with partitions

- **UML 2.5.1 type:** activity diagram (behavioural), chapter "Activities", with activity partitions.
- **Mermaid form:** `swimlane-beta` (Mermaid 11.16.0 and later; GitHub renders 12.3.0). Lanes are activity partitions; rectangles are actions; diamonds are decision and merge nodes; the stadium shapes are the initial and final nodes. Disposition: **Adapt**: the syntax is beta, and Mermaid has no fork or join bar, object nodes or pins.
- **Subject:** the delivery workflow, one directive from draft to merge.
- **Question answered:** who owns each step, and where does work go back round?

```mermaid
swimlane-beta TB
  subgraph owner [Owner]
    answer[Answer questions by decision ID]
    go[Give per-PR merge go]
  end
  subgraph orc [ORC orchestrator]
    start([Ask arrives])
    draft[Draft STD-02 directive with owner questions]
    recheck{Prototype re-check passes? PL-46}
    tree{PR tree equals dry-run tree?}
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
  subgraph builder [Builder session]
    build[Apply directive in own worktree, open draft PR]
    fix[Apply addendum directive]
  end
  subgraph checks [CI and Codex]
    ci{all-green and CodeQL pass?}
    review{Codex finding?}
  end

  start --> draft --> answer --> proto --> dry --> recheck
  recheck -->|no| proto
  recheck -->|yes| build --> ci
  ci -->|no| fix
  ci -->|yes| tree
  tree -->|no| fix
  tree -->|yes| ready --> review
  review -->|yes, addendum prototyped and dry-run| fix
  fix --> ci
  review -->|no| resolve --> go --> window
  window -->|no| wait --> merge
  window -->|yes| merge --> log --> done
```

**What to notice:** every loop back goes through the builder and then through CI again, so no change reaches the merge without a fresh `all-green`; the owner's lane has only two actions.

## Notes

- **Simplification:** a Codex finding is shown going straight to the builder. In practice the ORC first prototypes and dry-runs the addendum on both sides (the label on that edge), then hands it over; see `09-sequence.md`.
- `Answer and resolve thread` runs for every thread, before the merge go (CLAUDE.md rule 11).
- `Wait until 06:00 CT` stands for a UML accept time event action. It is drawn as a plain action because `swimlane-beta` in Mermaid 12.3.0 fails to render a self-loop edge (checked 2026-12-05). ENG-04's incident exception (D5-A) is not drawn.

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Fork and join bars (parallel flows) | Not drawn | The workflow is drawn as sequential |
| Object nodes (the directive file, the PR) | Named in action labels | Object flow edges |
| Accept time event action (wait until 06:00) | Plain action `Wait until 06:00 CT` | The hourglass time event symbol |
| Separate decision and merge nodes | Decision diamonds only | Merges are implied where arrows meet |
