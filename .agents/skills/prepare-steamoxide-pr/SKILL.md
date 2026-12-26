---
name: prepare-steamoxide-pr
description: Prepare or update an SteamOxide pull request: check issue scope and overlapping teammate PRs, audit the final diff against contracts, collect regression and platform evidence, and verify CodeRabbit or reviewer comments.
---

# Prepare an SteamOxide PR

1. Read the linked issue, recent `main` commits, and open PRs to spot overlapping work with teammates. Link any prerequisite PR and state what remains if this PR covers only part of an issue.
2. Read the full diff against the PR base (`git diff origin/main...HEAD`). Verify code, tests, translations, and docs match every claimed behavior. Keep formatting or code moves separate from behavior changes whenever practical.
3. Verify SteamOxide invariants across the diff:
   - User-visible strings go through `t!("…")` with matching `crates/i18n/locales/ru.toml` updates and a passing `cargo test --locked -p i18n`.
   - New non-test code returns typed errors instead of adding `.unwrap()` or `.expect()`, and every new or modified `unsafe` block carries a `// SAFETY:` comment.
   - No code touches, hooks, or bypasses game anti-cheat; payments stay on Steam's website.
4. For bug fixes, demonstrate the regression test failing on the old behavior and passing after the fix when both can be run. Record exact commands, crates/targets tested, and any unrun Proton, overlay, or live-account checks as `pending`.
5. Draft the PR using [.github/pull_request_template.md](../../../.github/pull_request_template.md) with a Conventional Commit title (`feat:`, `fix:`, `perf:`, `ui:`, `i18n:`, `docs:`, `chore:`, `ci:`, `refactor:`, `test:`) because squash-merge puts the title straight into the changelog.
6. Treat CodeRabbit and other automated review comments as claims to verify against the current diff. Fix confirmed defects, explain non-applicable findings concisely, and re-run affected checks after any follow-up edit.
