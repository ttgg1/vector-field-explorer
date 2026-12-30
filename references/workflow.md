# Workflow — current policy

Tracked policy authority, reconciled with the owner's 2026-11-16 rulings and the
2026-12-30 adoption of the localcas execution pipeline and context-efficient
workflow. New owner rulings take precedence; update durable policy here, not
across wiki pages.
Local evidence paths below are relative to the **main checkout**,
`/home/paul/projects/vector-field-explorer`, unless explicitly stated otherwise.
Historical ledger citations resolve to the owning SDD workspace's
`archive/progress-through-2026-11-11.md`; original line numbers refer to that
snapshot, not the compact current `progress.md`. Archives are evidence, not policy.

## Authority and scope

**User experience priority.** After design and ownership gates, user experience
is the first prioritization constraint. Prefer dependency-ready authorized work
that removes a user-visible roadblock or joins existing workflow steps. Among
eligible tasks, choose the strongest user-visible improvement per relative
effort; when improvements are comparable, lower relative effort breaks the tie.
Infrastructure or cleanup work must
name the user roadblock, reliability risk, or required gate it serves.
Historical phase order is not mandatory and creates no artificial dependencies.

- [GitHub Issues](https://github.com/ttgg1/vector-field-explorer/issues) owns
  **all outstanding requirements, claims, status, discussion and dependencies**,
  including blocked/future work. Link the owning spec and evidence there; update
  dispatch, review, blocker, reprioritization and merge transitions there.
  Before dispatch, read the issue's current assignees, explicit agent claims,
  discussion and dependencies. An empty assignee list does not cancel an active
  agent claim; coordinate ownership rather than assigning a human stand-in.
- The controller keeps a compact active-task progress file at
  `.superpowers/PROGRESS.md` (template: `docs/agents/progress-template.md`),
  recording progress and `Ruling: <decision> — <why>` with
  `git rev-parse`-verifiable commits and GitHub links. Update it at every
  handoff, review and merge boundary. Git plus verified reports establish
  completion, not a status line. Plan-specific
  `.superpowers/sdd/<plan-name>/progress.md` ledgers remain evidence/recovery.
  Preserve `.scratch/field-viewport/issues/` and `QUEUE.md` beside it as historical
  evidence/recovery aids, not a parallel tracker. Old handoffs are dated evidence.
  For legacy IDs, consult `github-issue-migration-2026-11-14.md` beside the ledger;
  its later physics mapping/decisions are in `physics-ticket-publication-2026-11-14.md`
  and `physics-roadmap-decisions-2026-11-14.md`. Distinguish GitHub and local IDs.
- The owner resumed the queue and authorized integration when ready; the former
  stop after local ticket 76 is retired. Physics
  [#17](https://github.com/ttgg1/vector-field-explorer/issues/17) owns the
  roadmap; [#24](https://github.com/ttgg1/vector-field-explorer/issues/24) is an
  evidence/design frontier, not evaluator implementation or numerical approval.
  Planning approval and evidence spikes do not approve algorithms, tolerances,
  query envelopes or work limits; follow the current issue's design/review gates.
- Before creating tickets from feedback, use the installed `grilling`; add
  `domain-modeling` for terminology/hard-to-reverse decisions. Group/deduplicate
  findings, extend the owning ticket for refinements, ledger rulings, and obtain
  confirmation of the resulting ticket set. Ask the whole current frontier in
  rounds before finalizing feedback-derived tickets. AI-created GitHub issues
  require the `opencode` label. Approved scope still needs just-in-time design.
- Feature work uses brainstorming/planning then SDD + TDD; bugs use systematic
  diagnosis before fixes. Use `domain-modeling` for glossary/ADR changes,
  `writing-for-agents` for agent-facing docs, and `code-review` for task and
  branch review (Standards + Spec). Use `handoff` only when transferring an
  active task to another session; do not load all skills by default. Project
  skills live under `.agents/skills/`; `docs/agents/` configures the issue
  tracker, triage labels and domain docs.

## Execution pipeline

Orchestrator (main session) coordinates implementer and reviewer subagents,
using the non-fast model `opencode-go/deepseek-v4.1-flash` (DeepSeek V4.1 Flash
1214) for all pipeline subagents per user direction. Implementers work
ticket-by-ticket following the plan and commit branch progress as tasks
complete; the controller pushes task branches as work progresses under the
integration authority below. Reviewers check each task and then the whole
branch using the `code-review` skill (Standards + Spec).

Recover the active task from `.superpowers/PROGRESS.md`, the owning issue and
the relevant disk reports. Keep one active task per main-session context:
finish, review, merge and clean up the current task before starting the next,
except genuinely independent work sharing the Cargo thread budget. Pass
subagents file paths plus only the minimum interface/decision notes; they
return status, commits, test summary, concerns and report path, keeping the
main context lean. Prefer `rg -n`, `sed -n`, `git diff --stat` and `tail` of
logs over full-file/full-suite output; subagents run focused tests and the main
session reruns full checks at branch integration.

## User-facing acceptance

Start user-facing or UI work, and every UX review, with the
[UX checklist](ux-checklist.md); its checkable items apply to the fields below.
For every user-facing change, the issue or plan, dispatch brief, implementation
verification and independent review carry the same acceptance fields:

1. **Question to result.** Name the user question, the observable result, the
   normal entry point and the recovery path. For a non-user change, name the
   reliability risk or required gate it serves instead.
2. **States.** Cover the initial, empty, disabled, invalid, loading and error
   states the change can produce.
3. **Control behaviour.** Disabled controls state why they are disabled and how
   to enable them. Multi-control edits preview before Apply, apply as one
   undoable action and offer Undo afterward. Errors sit beside their cause and
   state their recovery.
4. **Normal-entry verification.** Exercise the normal entry point and at least
   one acceptance case that changes one input, reads the observable effect and
   recovers the starting experiment. Use an automated interaction/layout test,
   a deterministic UI-seam test or a recorded manual check as appropriate.
5. **Reviewer check.** The independent reviewer checks reachability, observable
   result, legible state and recovery against the brief, not only test results.
6. **Rejection.** Reject a change that is unreachable, unobservable or
   irrecoverable, even when its unit tests pass.

Record each acceptance item's evidence status as automated, manual or waived,
with the reason when waived. A waiver never counts as passed evidence.
Unit-test success is not proof of visible interaction unless the test exercises
the normal entry point and asserts the user-observable state.

### UI heuristics

Optional interaction heuristics may come from `ui-ux-pro-max` when available.
It is a heuristic source only, not an app or build dependency and not a
mandatory tool; its web-specific layout advice does not override this project's
egui, physics, platform or bounded-model constraints.

## Complex-scope review

A change is complex scope when it does either of these:

- changes a **cross-mode user workflow or shared workspace surface** (mode
  chooser, experiment bar, pane layout, navigation or cross-mode state), because
  a local edit can break another mode's reachable path, visible state or
  recovery; or
- changes a **shared document or edit schema** (`SceneDocument`, `SceneStore`,
  notebook entries or history transactions), because one change affects file
  compatibility, validation or migration, undo/redo and multiple modes at once.

Complex-scope work needs just-in-time design and independent Standards + Spec
review of the task and whole branch. Complex-scope fixes require scoped
re-review rather than the simple-fix waiver. Record the trigger and why the
change is complex in the brief, review package and acceptance evidence.
Single-mode or single-surface local edits remain standard scope unless another
trigger applies.

## Dispatch and evidence

1. Record BASE, brief, accepted scope, dependencies, exclusive file ownership,
   and for user-facing changes the **User-facing acceptance** fields and
   expected evidence status. Use one `feature/<topic>` branch/worktree per
   request. Clear, bounded tasks need no separate plan artifact; applicable
   skills such as brainstorming and TDD still apply. Serialize shared files;
   parallelize only independent, file-disjoint, dependency-ready tasks when
   worthwhile. Use the ignored `.superpowers/PROGRESS.md` as the task checkpoint
   and keep briefs, reports, diffs and fix reports on disk.
2. The controller keeps the progress file and serializes integration. The
   implementer reads its brief, uses TDD (observe the right RED before
   production changes), runs focused checks then applicable gates, verifies
   the acceptance case through its normal entry point, records the evidence
   status for each user-facing acceptance item, self-reviews, commits as tasks
   complete, and reports exact BASE/HEAD, evidence, and
   `DONE | DONE_WITH_CONCERNS | BLOCKED | NEEDS_CONTEXT`. Implementers do not
   merge without an explicit assignment. The controller pushes task branches as
   work progresses under the integration authority below.
3. Run every applicable deterministic validation before acceptance. A validated,
   explicitly trivial, nonbinary docs-only diff of at most 30 changed lines and
   at most two Markdown files may skip LLM review **only** when every file is
   root-level Markdown or under `docs/`, and formatting, link, policy, and diff
   checks pass. ADR, architecture, executable/configuration, and agent-instruction
   paths always require review. Record the reason and diff identity. Otherwise,
   a fresh read-only independent reviewer checks the original requirements and
   complete actual diff, using the `code-review` skill (Standards + Spec): once
   per task and then on the whole branch. For user-facing work the reviewer
   checks the recorded acceptance fields and evidence status, then verifies
   reachability, observable result, legible state and recovery against the brief
   rather than treating tests alone as proof. High-risk work still requires
   independent review; do not weaken or omit the review gate. Subagent
   reviewers are not sandboxed: read-only behaviour is a prompt instruction,
   not an enforced API or filesystem permission boundary. The controller or
   operator must inspect the actual diff, verify worktree/branch ownership,
   approve dangerous commands, run trusted checks and prove integration
   identity; if those checks cannot be established, stop rather than claiming
   runtime-equivalent enforcement.
4. Use [the fix loop](fix-loop.md) for actionable findings. Simple, low-risk fixes
   with passing applicable tests may skip independent re-review with closure
   evidence; complex-scope (see above) and other high-risk fixes require scoped
   re-review. Limit a task to
   three implementation attempts and three review rounds; the finding fix loop
   stops after five rounds. Unresolved work remains failed/blocked, not accepted
   or parked. Preserve failed edits and usage evidence.
5. Use `feat:` / `fix:` / `docs:` commits, one set per task. A subject containing
   `(ticket NN)` requires a matching [review record](../docs/wiki/process/review-records.md).
   Future AI-created commits require the `Generated-by: OpenCode` trailer;
   preserve old/shared history rather than rewriting it to add attribution.

Helpers/templates are under
`~/.cache/opencode/npm/git-superpowers-*/<version>/node_modules/superpowers/skills/subagent-driven-development/`.
Use `scripts/task-brief` and `scripts/review-package` with the owning plan from
[the plan index](../docs/superpowers/README.md); they resolve that plan's SDD
workspace. Provide explicit main-root artifact output paths for worktree seats.
Review packages use the last reviewed HEAD as round BASE; verify ancestry.

## Model, stops, and recovery

Catalog discovery confirms model IDs/capabilities, not internal checkpoints,
actual billing, or subscription allowance consumption. All pipeline subagents
must use the non-fast `opencode-go/deepseek-v4.1-flash` model per the user
direction; do not substitute fast/free roles or silently change provider,
model, or account. Do not use Kimi K3.x, NVIDIA/Nemotron, LM Studio, or Strata
seats. If a configured model is unavailable or fails, stop and request owner
direction; do not fall back. Higher-cost model changes require explicit owner
authorization.

**Usage/rate/quota/budget limit: save progress and STOP.** No retries or
model/provider hopping unless the owner explicitly resumes/chooses a seat. An
authentication/security block likewise needs owner resolution, not a workaround.
Preserve session IDs, relevant logs, worktree, and edits for manual reconciliation;
do not resubmit an ambiguous request blindly. A review approval is not a merge:
verify commit identity, reviewed HEAD, ancestry, and inclusion in the intended
target before reporting merged status.

## Local verification

For Rust changes: `cargo build`, `scripts/test.sh` (full
`cargo test --all-targets`), `cargo clippy --all-targets -- -D warnings`,
`python3 scripts/check-docs.py`, `git diff --check`, and changed-file formatting.
Run `scripts/smoke-run.sh 15` for renderer, shader, windowing or input changes,
or when the ticket requires it: build/tests create no wgpu device.
Docs-only changes need docs, diff, link and policy-consistency checks, not Cargo.
For metrics tooling, run `python3 -m unittest discover -s scripts/tests -v`
and compile changed Python files. Tests remain offline and consume fixtures;
never generate model output as verification.

Use the Rustup toolchain explicitly:
`PATH=/home/paul/.cargo/bin:/usr/bin:/bin`,
`RUSTC=/home/paul/.cargo/bin/rustc`, `/home/paul/.cargo/bin/cargo`.
At most **two concurrent Cargo processes**, each with its own persistent
`CARGO_TARGET_DIR` and `TMPDIR` under
`/home/paul/.cache/vector-field-explorer-targets/`; retain the configured
**10-job cap**. Preserve shared/persistent targets; do not clean them as a shortcut.

**Disk and workspace hygiene.** Before dispatch, check free space
(`df -h /home`) and keep per-task Cargo targets bounded; a full filesystem
aborts implementer gates and is not a task failure. When a slice merges,
delete that slice's own `CARGO_TARGET_DIR`, which is the sanctioned exception
to the preservation rule above; keep the shared post-merge-gate target
`/home/paul/.cache/vector-field-explorer-targets/main-check`. Remove the
merged worktree and branch and prune deleted remote branches at each merge
boundary rather than in a later cleanup pass. Copy out any unmerged evidence
before removing a worktree.

**Current verification waiver:** dedicated web/wasm compatibility and browser/
manual visual, screenshot and separate visual/painted-ink checks are owner-waived,
not passed. A waiver is not UX verification: keep existing automated functional/
layout tests and platform behavior, and record automated, manual or waived
evidence for each required user-facing acceptance item. Native gates and
applicable runtime smoke remain required. This is not a permanent change to
accepted product/platform scope.

## Integration and handoff

Standing owner authority permits feature push → PR → serialized preserving merge
after required design, independent review/finding closure and local gates.
Reconcile changed main; substantive unreviewed changes need review and refreshed
gates. Preserve reviewed commits (non-squash PR merge is allowed); the old
linear-only/rebase-and-fast-forward rule is retired. Synchronize local main,
run post-merge tests and non-force `git push origin main` as needed.

Observe CI asynchronously, without waiting before the next authorized task;
branch protection may enforce a wait. Record pending/failed results honestly,
repair known regressions, and never infer success. Standing authority excludes
releases, visibility changes, destructive/security-sensitive operations, and
work beyond an explicit stop point. Never force-push main.

At each phase boundary (a task closes and the next is not yet dispatched), run
a DCP compression pass (the model `compress` tool, or `/dcp-compress` from the
TUI) and direct its focus to preserving paths, rulings, hashes, blockers,
reviewed HEADs and open findings; re-read the compact progress summary and plan
ledger before dispatching the next task. DCP is configured globally as
`@tarquinen/opencode-dcp`; if neither entry point is available, install it with
`opencode plugin add @tarquinen/opencode-dcp@latest` and restart OpenCode
rather than silently skipping compression. Compression supplements, never
replaces, the durable progress file and evidence files, which remain recovery
authority. Final handoff records verified HEAD/merge, gates and waivers, GitHub
work/claim links, open findings, active/parked seats and the resume boundary.
Clean up merged worktrees, branches, slice Cargo targets and ephemeral task
scratch while preserving archived `.superpowers/sdd/<plan-name>/` evidence and
keeping only the current task's progress file and references in active context.
