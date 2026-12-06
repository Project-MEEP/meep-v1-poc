# UML profile diagram: a delivery-workflow profile for MEEP

- **UML 2.5.1 type:** profile diagram (structural), chapter "Packages", section "Profiles".
- **Mermaid form:** `classDiagram`. Each «stereotype» is a class; the UML metaclass it extends is a class marked «metaclass»; tagged values are attributes. Disposition: **Deviate**: Mermaid has no extension arrow (a solid line with a filled triangle), so extension is drawn as a plain association labelled `extends`; this is not UML notation and must not be read as generalization.
- **Subject:** the delivery workflow. The profile names the stereotypes used to model it in `08-use-case.md` to `14-timing.md`, and the tagged values each one must carry, taken from STD-02 (`docs/standards/SOP-DIRECTIVES.md`), NAMING.md and CLAUDE.md.
- **Question answered:** what does each workflow artifact have to carry so that it can be audited (STD-02 Part B)?

```mermaid
classDiagram
    direction LR

    class Artifact {
        <<metaclass>>
    }
    class Activity {
        <<metaclass>>
    }

    class Directive {
        <<stereotype>>
        fileStem : String
        expectedHeadSha : String
        supersedes : String [0..*]
        ownerConfirms : String [1..*]
    }
    class Addendum {
        <<stereotype>>
        answersFinding : String
        parentDirective : String
    }
    class DecisionRecord {
        <<stereotype>>
        id : String
        status : Pending or Confirmed
        ownerAnswers : String [0..*]
    }
    class OwnerQuestion {
        <<stereotype>>
        id : DNN
        options : String [2..*]
        recommendation : String
    }
    class DryRun {
        <<stereotype>>
        failsBefore : Boolean
        passesAfter : Boolean
        treeHash : String
    }
    class ProcessLogEntry {
        <<stereotype>>
        id : PL-NN
        lesson : String
    }
    class PullRequest {
        <<stereotype>>
        draft : Boolean
        headSha : String
        allGreen : Boolean
    }

    Directive --> Artifact : extends
    Addendum --> Artifact : extends
    DecisionRecord --> Artifact : extends
    ProcessLogEntry --> Artifact : extends
    PullRequest --> Artifact : extends
    DryRun --> Activity : extends
    OwnerQuestion --> Artifact : extends
```

**What to notice:** every stereotype carries an identifier that another artifact cites (`fileStem`, a decision ID, `PL-NN`, a SHA); that is what lets a conformance audit trace intent to evidence.

## Tagged values and their sources

| Stereotype | Tagged value | Source |
|---|---|---|
| Directive | `fileStem` as `Meep-Directive-<Target>_<YYYY-MM-DD>_<HHMM>-CT` | STD-02 A1, NAMING.md section 3 |
| Directive | `expectedHeadSha`, `supersedes` | STD-02 A2 item 1 |
| Directive | `ownerConfirms` | STD-02 A2 item 2 |
| Addendum | `answersFinding` | STD-02 A1 (an answer that changes scope becomes an addendum file); CLAUDE.md rule 11 |
| DecisionRecord | `id` such as `ENG-04`, `status`, `ownerAnswers` such as `D35` | CLAUDE.md rule 2 (only Confirmed is binding); `docs/decisions/` |
| OwnerQuestion | `id` as `DNN`; the owner answers with the ID and a letter, such as `D63-A`; `options`, `recommendation` | STD-02 A5 item 8 |
| DryRun | `failsBefore`, `passesAfter`, `treeHash` | The ORC's prototype step: tests fail before and pass after; the PR tree must match the dry-run tree |
| ProcessLogEntry | `id` as `PL-NN` | The process log (kept outside this repository) |
| PullRequest | `draft`, `headSha`, `allGreen` | CLAUDE.md rules 5 and 11; ENG-03 |

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| Extension (solid line, filled triangle) | Association labelled `extends` | The notation itself; this is the main deviation |
| «profile» package around the stereotypes | Not drawn | Profile application to a model |
| Required extension `{required}` | Not drawn | Whether every instance of the metaclass must carry the stereotype |
| Enumeration type for `status` | Free text `Pending or Confirmed` | A typed enumeration |
