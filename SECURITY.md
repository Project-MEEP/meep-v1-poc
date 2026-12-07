# Security policy

## Reporting a vulnerability or a fake

Please report privately using GitHub's "Report a vulnerability" button on the
Security tab of this repository. Do not open a public issue for a security
problem.

To report a fake or lookalike "Meep" (a build, site or message that is not from
this project), use the same private channel.

## If a secret leaks

This project keeps no secrets in the repository (decision SEC-07). If a key,
token or password used by the project is ever exposed (in a commit, a pull
request, a CI log, an issue or an AI session transcript):

1. **Revoke or rotate it first.** Anything exposed in public is revoked within
   1 hour of detection, even if something breaks. Rewriting history does not
   undo a leak; revocation does.
2. **Update every place that uses it,** and check each one works.
3. **Check the issuer's logs** for use of the leaked value while it was exposed.
4. **Purge the copies** (history, logs, transcripts, cached views) as clean-up.
5. **Tell everyone whose work depends on it.**
6. **Record the cause** and the automatic check that would have stopped it.

The maintainer keeps the full response runbook privately. To report a leak you
found, use the private channel above.

## Genuine releases

Genuine releases are signed and verifiable (see the spec, DIST-01). Only trust
builds published from this repository.

## Notice

Meep is always free. We will never charge you, call you, or ask for your
passwords or insurance login. If "Meep" asks for your password in a chat, it's
fake.
