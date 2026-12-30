# Vector Field Explorer — agent router

Rust eframe/egui vector-field explorer, native and WebAssembly. **GPL-3.0-only**;
keep dependencies compatible.

## Agent skills

### Issue tracker

Issues live in GitHub Issues on `ttgg1/vector-field-explorer`; use `gh`. See `docs/agents/issue-tracker.md`.

### Triage labels

Default canonical labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout: root `GLOSSARY.md` and `docs/adr/` when they exist. See `docs/agents/domain.md`.

## Product vision

Help physics students and enthusiasts turn a question into an editable model, a plot, and a measurement they can use to check their reasoning. Keep free exploration available throughout guided work.

- For a user-facing change, name one question the user can answer and the observable result that would answer it. Connect the feature to the relevant existing scene, CAS expression, probe, plot, or lesson.
- Give users control over the inputs and the consequences of an action. Show what is selected, what will change, and how to revise or undo it. Make it clear when a result follows live parameters and when it captures a fixed prediction.
- Keep the physics legible. Identify quantities, units or normalization, model assumptions, and meaningful limits where the result is read. Distinguish analytic predictions from sampled measurements and show when a check is unavailable.
- Verify the interaction through its normal entry point. A useful acceptance case is a student changing one physical input, reading the effect, and recovering the starting experiment.

## Start here

1. Read [Workflow](references/workflow.md) before dispatch, implementation,
   review, or integration: it is the single tracked authority for current policy.
    For the OpenCode entry points and metrics tool, read the
    [agent workflow guide](docs/agent-workflow.md).
2. Reconcile outstanding requirements, claims, status, discussion and dependencies
   in [GitHub Issues](https://github.com/ttgg1/vector-field-explorer/issues)
   before dispatch. Workflow defines claim checks, attribution and scheduling.
   For recovery/provenance, read the active task's ignored
   `.superpowers/PROGRESS.md` (use `docs/agents/progress-template.md`) and
   relevant reports; plan-specific evidence remains under
   `.superpowers/sdd/<plan-name>/`. Historical migration and physics mapping
   pointers are in Workflow; preserved local tickets/queue and old handoffs are
   historical evidence, not current authority. Verify completion against Git and
   reports.
3. Read only the references needed for the task:
   - **Code/navigation:** [module map](docs/CODEBASE.md). When `.codegraph/`
     exists, every agent, including dispatched subagents, answers code questions
     and locates edits with `codegraph_explore` before grep or file reads.
   - **Rust, UI, rendering, persistence:** [engineering notes](references/rust.md).
   - **User-facing/UI work and UX review:** [UX checklist](references/ux-checklist.md).
   - **Tests:** [layout and test-profile rationale](docs/wiki/process/test-layout-and-gates.md).
   - **Review fixes:** [fix loop](references/fix-loop.md).
   - **Product/release scope:** [constraints](references/product-scope.md).
   - **Design:** [glossary](GLOSSARY.md), [ADRs](docs/adr/),
     [plan/spec index](docs/superpowers/README.md).
   - **History:** [wiki index](docs/wiki/index.md), [review records](docs/reviews/).
4. Use the project skills under `.agents/skills/`; `docs/agents/` configures
   the issue tracker, triage labels and domain docs. Load only applicable
   skills and task-relevant references. Use `writing-for-agents` when changing
   agent-facing instructions.

## Workflow route

- Follow [Workflow](references/workflow.md) for issue ownership, task selection,
  skill use, model policy, tests, review, quota stops, and integration. It is the
  single policy authority; the [agent workflow guide](docs/agent-workflow.md)
  explains the OpenCode interface and metrics tool.
- Index every fresh worktree with `codegraph init` (each worktree has its own
  `.codegraph/`) before dispatching subagents, so they can use codegraph.
- Follow Workflow for the execution pipeline, context-efficient workflow,
  progress-file checkpoint and cleanup rules. The
  [agent workflow guide](docs/agent-workflow.md) explains the OpenCode entry
  points and metrics tool.

Prune superseded instructions rather than appending another policy copy.
