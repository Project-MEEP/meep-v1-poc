# UML deployment diagrams: where MEEP runs, and where its delivery runs

- **UML 2.5.1 type:** deployment diagram (structural), chapter "Deployments".
- **Mermaid form:** `architecture-beta` (Mermaid 11.1.0 and later): groups stand for «device» and «executionEnvironment» nodes, services for «artifact»s, edges for communication paths. Disposition: **Adapt**.
- **Subjects:** (1) the MEEP system at run time, spec 002 (R5, FR-005, FR-020, PLAN-14, PLAN-15); (2) the delivery workflow: where the sessions, the repository and the checks run.
- **Question answered:** which node holds each artifact, and which paths cross a machine boundary.

## 1. The MEEP system on the owner's machine

```mermaid
architecture-beta
    group pc(server)[Owner PC device]
    group browser(internet)[Browser execution environment] in pc
    group proc(server)[meep-web process] in pc
    group folder(disk)[Per-user app data folder] in pc
    group os(server)[Operating system] in pc

    service page(internet)[Meep pages] in browser
    service bin(server)[meep-web binary] in proc
    service db(database)[store db SQLCipher] in folder
    service keys(disk)[store keys slot file] in folder
    service lock(disk)[store lock] in folder
    service kc(database)[OS keychain entry] in os

    page:R -- L:bin
    bin:R -- L:db
    bin:B -- T:keys
    bin:T -- B:lock
    bin:B -- T:kc
```

**What to notice:** everything is on one device; the only network path is browser to `meep-web`, and spec 002 US6 limits it to loopback (`contracts/local-access.md`, FR-020).

Notes:
- The keychain is the Windows Credential Manager, the macOS login keychain or the Linux Secret Service, through `keyring-core` and one store crate per platform (PLAN-15). On Windows the entry has `Local` persistence, so it never roams (D21-A).
- The folder holds `store.db` (with its WAL), `store.keys` (D25) and `store.lock`, plus `store.creating` during first run only (D26). Backups (US5) are not built yet.
- **Fact:** the loopback shell is not built on `main` 318d371 (re-checked 2026-12-06; first written at 9945540) (`meep-web/src/main.rs` is empty). The browser path is the target design, not current code.

## 2. The delivery workflow

```mermaid
architecture-beta
    group ws(server)[Owner workstation device]
    group app(server)[Claude desktop app] in ws
    group wt(disk)[Git worktrees] in ws
    group gh(cloud)[GitHub]
    group runners(cloud)[GitHub Actions runners] in gh
    group codex(cloud)[Codex review service]

    service orc(server)[ORC session] in app
    service fork(server)[Prototype fork] in app
    service builder(server)[Builder session] in app
    service tree(disk)[Feature branch worktree] in wt
    service repo(database)[meep-v1-poc repository] in gh
    service ci(server)[CI jobs and CodeQL] in runners
    service reviewer(server)[Codex reviewer] in codex

    orc:R -- L:fork
    orc:B -- T:builder
    builder:R -- L:tree
    tree:R -- L:repo
    repo:B -- T:ci
    repo:R -- L:reviewer
```

**What to notice:** all agent sessions and worktrees run on the owner's workstation; only the repository, the CI runners and the Codex review run elsewhere, and they meet at the pull request.

Notes:
- CI is one workflow, `.github/workflows/ci.yml`, run on GitHub-hosted Ubuntu, Windows and macOS runners: 14 jobs (`guard`, `lint`, `deps`, `unit`, `build-windows`, `build-macos`, `release-features`, `forbid-unsafe`, `ai-security-review`, `agent-rules`, `commit-identity`, `codeql`, `acceptance-domain`, `acceptance-web`) gated by `all-green` (ENG-02, ENG-03). `ai-security-review` is VZ-02's first reviewer (Claude Code Action); Codex is the second reviewer, outside CI.
- The ORC (Opus) drafts and checks; builders run on Sonnet in their own worktrees (STD-02 roles: Orchestrator; Codex is the Second reviewer, VZ-02).

## What Mermaid loses

| UML element | Here | Lost |
|---|---|---|
| «device» and «executionEnvironment» nodes (3-D boxes) | Groups with an icon | The node shape and the stereotype keyword |
| «artifact» with its document icon | Service with an icon | The artifact icon; «manifest» links to components |
| Communication path with a protocol name (for example HTTP on 127.0.0.1) | Unlabelled edge | `architecture-beta` edges carry no labels, so protocols are in the notes |
| Deployment specification | Not drawn | Configuration is in the notes |
