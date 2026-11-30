# COMMIT-ID: Commit identity

- **ID:** COMMIT-ID
- **Status:** Confirmed
- **Date:** 2026-11-19
- **Owner:** Owner decision (spec 001 clarification)
- **Update 2026-11-27 (owner, D2-A):** commits and pull requests carry no vendor co-author trailers and no "Generated with" lines. Earlier commits that carry such a trailer are kept; history is not rewritten for them. A committed setting and a CI check that enforce this are a separate, later change.
- **Update 2026-11-29 (D2-A enforcement):** `.claude/settings.json` turns off Claude Code's commit and pull request attribution, and the CI job `commit-identity` (`.github/scripts/check-commit-identity.sh`) fails a pull request whose new commits, title or body carry a co-author trailer, a "Generated with <AI tool>" line or an AI session link. Commits already on `main` are not read.

## Decision

1. Exposing the owner's public alias or its matching email in commit metadata is acceptable.
2. The requirement that commits use the GitHub noreply address is removed from the spec and from CLAUDE.md.
3. No history rewrite.
4. Unchanged: no real personal data in the repository (the owner's legal name, maiden name, insurance details).
