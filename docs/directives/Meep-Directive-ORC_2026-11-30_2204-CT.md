# Meep-Directive-ORC_2026-11-30_2204-CT

| Field | Value |
|---|---|
| Targets | Branch `feat/002-messages-loader` (not yet pushed). Addendum to `Meep-Directive-ORC_2026-11-30_1508-CT`. |
| Expected head | `d2e1d8e`, the builder's local S3 commit. Stop if the branch head differs. |
| Supersedes | In 1508-CT: the S1.4 EXACT `crates/meep-web/tests/i18n.rs`, from the doc comment `/// Every message renders as its catalog text` to the end of the file; and in the S2.6 EXACT `crates/meep-web/src/i18n.rs`, the three lines of the `static_loader!` block from `// The text is also written to standard error` to `customise: |bundle| bundle.set_use_isolating(false),`. Only as changed below. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 1508-CT. Its EXACT `i18n.rs` turned Fluent bidi isolation off, and its tests asserted that no direction marks appear. SEC-05 item 5 is Confirmed: "Fluent bidi isolation stays enabled", confirmed on by default and tested (update of 2026-11-20). `check-sec05.sh` refuses `set_use_isolating(false)` outside test code, and the builder stopped there. This addendum keeps isolation on, the library default, and turns the test around. Every named value must now come back wrapped in exactly one U+2068 (first strong isolate) and one U+2069 (pop directional isolate). That is the runtime test the 2026-11-22 conformance review (row S4) asked for with the first Fluent rendering task. Messages without values, such as `store-already-open`, render with no marks, so their exact texts are unchanged.

Not decided here: how 3c-2 writes a message that carries a value (for example `internal-error` with its code) to standard error. The marks are invisible in most terminals. 3c-2 will raise this as an owner question if it matters.

## Standing rules

The 1508-CT standing rules apply unchanged. Don't edit `check-sec05.sh` or any decision record.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_2204-CT.md`.

## S1. The test: values are isolated (SEC-05 item 5)

- **S1.1** In `crates/meep-web/tests/i18n.rs`, replace everything from the line `/// Every message renders as its catalog text, with each named value put in its place.` to the end of the file with the EXACT text. Keep every line above it.

  EXACT:
  ```
  /// First strong isolate and pop directional isolate: Fluent wraps every named value in them, so
  /// right-to-left text in a value cannot reorder the words around it (SEC-05 item 5).
  const FSI: &str = "\u{2068}";
  const PDI: &str = "\u{2069}";

  /// Every message renders as its catalog text, with each named value put in its place inside
  /// direction isolation marks.
  #[test]
  fn every_foundation_message_renders_as_its_catalog_text() {
      let c = catalog();
      for id in MessageId::ALL {
          let mut expected = c[id.as_str()].clone();
          for (name, value) in VALUES {
              expected = expected.replace(&["{ $", name, " }"].concat(), &[FSI, value, PDI].concat());
          }
          assert_eq!(render(&with_values(*id)), Some(expected), "{}", id.as_str());
      }
  }

  /// The owner-specified text is rendered exactly, and isolation stays on: each named value gets
  /// one pair of marks, and a message without values gets none (SEC-05 item 5).
  #[test]
  fn rendered_text_is_exact_and_values_are_isolated() {
      let none = |id| OwnerMessage {
          id,
          args: Vec::new(),
      };
      assert_eq!(
          render(&none(MessageId::StoreAlreadyOpen)).unwrap(),
          "Meep may already be open. If it isn't, restart your computer and try again."
      );
      let code = OwnerMessage {
          id: MessageId::InternalError,
          args: vec![("code", "E-STORE-TOO-NEW".to_string())],
      };
      assert_eq!(
          render(&code).unwrap(),
          "Something went wrong inside Meep. If this keeps happening, report this code: \u{2068}E-STORE-TOO-NEW\u{2069}"
      );
      let c = catalog();
      for id in MessageId::ALL {
          let text = render(&with_values(*id)).unwrap();
          let values = c[id.as_str()].matches("{ $").count();
          assert_eq!(text.matches(FSI).count(), values, "{}", id.as_str());
          assert_eq!(text.matches(PDI).count(), values, "{}", id.as_str());
      }
  }
  ```
- **S1.2** Two-sided, first side. Commit S0 and S1 as one commit citing 002:T115, SEC-05 and this directive. No trailers. On that commit run `cargo test -p meep-web --test i18n` (hint H1). It must show `2 failed`: `every_foundation_message_renders_as_its_catalog_text` and `rendered_text_is_exact_and_values_are_isolated`, each with an `assert_eq!` mismatch where the left side has no U+2068/U+2069. Report both failure lines.

## S2. The loader: isolation stays on

- **S2.1** In `crates/meep-web/src/i18n.rs`, inside `static_loader!`, replace these three lines:

  ```
          // The text is also written to standard error, so values are not wrapped in Unicode
          // direction marks. v1.0 is English only (PLAN-08).
          customise: |bundle| bundle.set_use_isolating(false),
  ```

  with the EXACT text. Change nothing else.

  EXACT:
  ```
          // Isolation stays on, the library default: every value is wrapped in Unicode direction
          // isolation marks (SEC-05 item 5, Confirmed). v1.0 is English only (PLAN-08).
  ```
- **S2.2** Two-sided, second side: `cargo test -p meep-web --test i18n` passes, with 2 passed.
- **Accept when:**
  ```
  ! grep -rn 'set_use_isolating' crates/meep-web/src \
  && bash .github/scripts/check-sec05.sh \
  && cargo test -p meep-web --test i18n
  ```
- Commit S2 as one commit citing 002:T115, SEC-05 and this directive. No trailers.

## S3. Finish

Go on with 1508-CT from S4: the whole Accept-when on the final tree, then Finish. In the PR body, next to 1508-CT's items, list:
- this addendum's IDs;
- the S1.2 failure lines and the S2.2 pass line;
- the line "SEC-05 item 5: isolation stays on; values rendered inside U+2068/U+2069".

If `check-release-features.sh` fails locally again after passing once, report both runs and rely on the CI job.
