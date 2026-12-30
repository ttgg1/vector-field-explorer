# OpenCode workflow interface

[Workflow policy](../references/workflow.md) remains authoritative for ownership,
skills, tests, review, quota stops, and integration. This guide describes the
native OpenCode interface that carries it out.

## Entry points

- The **main session** is the orchestrator. It reads `AGENTS.md`,
  `references/workflow.md`, `docs/agents/` and the active task's
  `.superpowers/PROGRESS.md`, checks the GitHub issue, and dispatches
  implementer/reviewer subagents.
- All pipeline subagents use the non-fast model
  `opencode-go/deepseek-v4.1-flash` (DeepSeek V4.1 Flash 1214) per user
  direction. Do not select a different provider, fast/free role, or fallback
  model. Record the model on dispatched sessions.
- The custom `.opencode/agents/` and `.opencode/commands/` lane profiles were
  retired with the localcas workflow adoption (2026-12-30). Use the normal
  `subagent` entry point and the generic roles described in
  [Workflow](../references/workflow.md).
- Project skills live under `.agents/skills/`, with their pinned source in
  `skills-lock.json`. `docs/agents/` configures the issue tracker, triage
  labels and domain docs for those skills. Discover and load only the skills
  needed for the current task.

## Develop a task

1. Read `AGENTS.md` and `references/workflow.md`; inspect the current GitHub
   issue, claims, dependencies, and discussion. GitHub Issues is the
   authoritative tracker.
2. Reuse or create the authorized isolated feature worktree. Record BASE, scope,
   dependencies, owned paths, and the checkpoint in
   `.superpowers/PROGRESS.md` (template: `docs/agents/progress-template.md`)
   before dispatch.
3. Discover and invoke only the required/applicable skills. For features,
   follow brainstorming/planning and SDD/TDD; for bugs, diagnose before fixing.
   Give the implementer only the brief path, acceptance criteria, BASE, owned
   paths, required tests, and relevant references.
4. Implement test-first where behavior changes. Run focused checks during edits,
   then all applicable project gates before acceptance. Record exact commands,
   exit status, HEAD, and limitations. Implementers commit branch progress as
   tasks complete; they do not push or merge unless expressly assigned. The
   controller pushes task branches as work progresses under the standing owner
   integration authority.
5. Apply [Workflow's complex-scope triggers](../references/workflow.md#complex-scope-review)
   when deciding design depth and review needs. Prepare the actual base-to-head
   diff package inside the authorized worktree (for example:
   `git diff --no-ext-diff --binary BASE..HEAD > .review/round-1.diff`).
   Dispatch a fresh, read-only implementer-independent reviewer on task diffs
   and then the whole branch using the `code-review` skill (Standards + Spec).
   Supply the diff path, acceptance criteria, constraints, and verification
   evidence. If the package is missing or incomplete, review must return
   `NEEDS_CONTEXT`. Reviewer read-only behaviour is prompt-only, not an
   enforced sandbox; the controller and operator retain the actual-diff,
   ownership, dangerous-command and integration-identity checks required by
   [Workflow](../references/workflow.md).
6. Fix blocking findings in scope with regression evidence; re-review only the
   changed findings/diff when policy requires it. Preserve the five-round
   ceiling.
7. The controller serializes integration. Verify reviewed HEAD, commit
   identity, ancestry, and target inclusion before describing work as merged.
   Approval is not merge evidence.

## Verification gates

For Rust changes, preserve the current Workflow gates: `cargo build`,
`scripts/test.sh`, clippy with `-D warnings`, docs/link checks, diff checks, and
applicable formatting/smoke tests. Docs-only changes use docs, links, policy,
and diff checks. Python metrics changes use the metrics tests and compilation.
Do not remove or weaken CI gates as part of this workflow migration.

## Context and cleanup

Use file paths for task briefs, reports, diffs and fix reports. Subagents return
status, commits, test summary, concerns, and report path rather than narrating
context. Keep only the current task's progress file and references in active
context; after merge, update the progress summary, compress closed conversation
ranges, remove the merged worktree/branch and slice Cargo target, and retain the
shared `main-check` target. Preserve archived `.superpowers/sdd/<plan-name>/`
evidence when cleaning ephemeral task scratch.

## Quota, security, and limits

At usage, rate, quota, or budget limits, save progress and stop. Do not retry
or switch model, provider, account, or role without owner direction. For
auth/security blocks and ambiguous OpenCode operations, stop and reconcile
manually rather than resubmitting blindly.

## Metrics

The metrics-only utility remains available for session exports:

```sh
opencode session export SESSION_ID --sanitize > /tmp/session.json
python3 scripts/metrics.py /tmp/session.json [MORE_SESSION_EXPORTS...]
```

OpenCode's built-in `opencode stats --json --cost --models` remains a useful
first-line aggregate. The metrics-only utility summarizes exported assistant
usage by model and provider and preserves unknown counts/cost. OpenCode's
reported zero cost is not proof of zero economic cost or Go subscription
allowance consumption. The script does not dispatch agents, read issues,
validate code, or infer accepted/merged task attribution.
