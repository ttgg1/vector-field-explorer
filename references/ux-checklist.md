# UX checklist

Implementer and reviewer checks for user-facing and UI work. The policy gate is
[Workflow](workflow.md#user-facing-acceptance); the product decisions are in
[the investigation workspace design](../docs/superpowers/specs/2026-12-27-investigation-workspace-design.md#interaction-baseline).
Check each applicable item and record its evidence status.

## UI heuristics

`ui-ux-pro-max` is an optional, advisory source of interaction heuristics, not
a dependency, mandatory skill or override of project constraints; see the
[UI heuristics boundary](workflow.md#ui-heuristics).

## Implementer checks

- [ ] **Selection and consequence.** The UI shows what is selected and what an
      action will change before it applies it; multi-control edits preview
      before Apply and apply as one undoable action.
- [ ] **Undo and recovery.** Undo returns the starting experiment or document
      exactly; the receipt names the changed fields and offers Undo while the
      transaction remains reversible.
- [ ] **Inline errors and restore.** An error sits beside its cause, states the
      recovery, and leaves the last valid model and results intact.
- [ ] **Disabled reason and action.** A disabled control states why it is
      disabled and how to enable it when the platform can provide that action;
      no action is silently unavailable.
- [ ] **Empty states.** A not-yet-created result is distinguished from a
      physically empty result and offers a starting action.
- [ ] **Receipts.** Multi-field or multi-control changes show a compact receipt
      naming the actual changed fields; single-field edits keep ordinary undo
      without receipt clutter.
- [ ] **Progress and cancel.** Bounded work shows progress and can be cancelled,
      with the resulting state stated clearly.
- [ ] **Pointer and keyboard parity.** Both input paths reach the same actions;
      focus is visible, keyboard dismissal works, and focus order reaches every
      control.
- [ ] **Units, assumptions and warnings.** Readings identify quantities, units
      or normalisation, model assumptions, meaningful limits, and warnings.
      Analytic predictions and sampled measurements are distinguished, and an
      unavailable check says why.
- [ ] **Live versus captured.** The UI makes clear whether a result follows live
      parameters or is a fixed captured prediction.
- [ ] **Layout and evidence.** Wide and compact layouts expose the same
      capabilities; the normal entry point is verified in the implemented
      layout, and each acceptance item has an automated, manual or waived
      evidence status.

## Reviewer checks

- [ ] Reach the change through its normal entry point in wide and compact
      layouts, with pointer and keyboard.
- [ ] Confirm the observable result answers the named user question and that
      live versus captured state is visible.
- [ ] Check every state named in the brief: initial, empty, disabled, invalid,
      loading and error, where the change can produce them.
- [ ] Confirm disabled reasons enablement, multi-control edits preview/apply/
      undo as one action, and errors show recovery beside their cause.
- [ ] Confirm units, assumptions, limits and warnings are legible where the
      result is read.
- [ ] Check the recorded evidence status for every acceptance item. An
      automated test counts as interaction evidence only when it exercises the
      normal entry point and asserts user-observable state; a waived manual
      check is recorded as waived, not passed.
- [ ] Reject a change that is unreachable, unobservable or irrecoverable, even
      when its unit tests pass.

## Acceptance gate questions

Answer these for the brief, verification report and review:

1. What user question, observable result, normal entry point and recovery path
   does this change serve? For a non-user change, what reliability risk or
   required gate does it serve?
2. Which initial, empty, disabled, invalid, loading and error states can it
   produce, and does the implementation cover them?
3. Do disabled controls state why and how to enable them; do multi-control
   edits preview, apply and undo; do errors sit by their cause with recovery?
4. What verification exercises the normal entry point and at least one
   change-one-input, read-effect, recover-starting-experiment case through an
   automated interaction/layout test, deterministic UI-seam test or recorded
   manual check?
5. What is the evidence status (automated, manual or waived) for each item?
6. Is anything unreachable, unobservable or irrecoverable?
