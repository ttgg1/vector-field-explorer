# Investigation workspace design

Status: approved 2026-12-27; committed as repository design record 2026-12-30.

## Intent

Turn a physics question into an editable model, a plot, and a measurement that
can be checked and recovered. Free exploration stays available throughout the
lesson flow. The workspace unifies the modes, Formula, plotting, notebook,
history, files and assistance behind one legible investigation surface instead
of separate panels that hide state or disagree about what an action changes.

This record captures the approved cross-cutting design. Linked sub-issues carry
their own implementation acceptance criteria; this document does not authorize
new physics, a second solver, a second document format, a replacement command
syntax or a separate undo stack.

## Interaction baseline

Every user-facing path follows the shared interaction contract from #383 and
the workspace-edit contract from #392:

- No dead ends. An unavailable action explains why it is unavailable and, where
  the platform can provide one, offers the action that enables it. Disabled
  controls are not silent.
- Errors sit beside their cause, say what went wrong, and offer a concrete
  recovery. Invalid input does not discard the last valid model.
- Multi-control actions preview their consequence before Apply and confirm what
  changed afterward with a compact receipt that names the changed fields and
  offers Undo.
- One edit-history transaction covers the whole in-memory workspace. A single
  logical action is one undo entry, including notebook edits and
  whole-workspace restores.
- Empty states distinguish "nothing created yet" from physical emptiness and
  offer a relevant starting action.
- Bounded work shows progress and allows cancellation.
- Pointer and keyboard expose the same actions, with visible focus.
- The active model and its limits stay legible: family, softening or other
  numerical choices, units or normalisation, assumptions, applicability,
  warnings, and the sampling context.
- Wide and compact layouts expose the same capabilities. Manual visual checks
  may remain waived, but normal-entry interaction and layout evidence is
  recorded separately from unit-test success.

Use the existing state setters, persisted layout and one history seam. Do not
add a parallel UI model, a second undo stack, or auto-commit while typing.

## Workspace layout

The experiment workspace uses five named regions (#433):

- **Experiment bar** — mode chooser, plain-language model summary, Live or
  Captured state with units and assumptions, and primary actions.
- **Model pane** — the active mode's editor and its next-step actions, with one
  primary action visible at a time.
- **Viewport** — the plotted field, plot or simulation with labelled context
  and direct manipulation.
- **Inspect pane** — tabs for Display, Measure and Library (presets, saved
  scenes and camera views), showing only controls applicable to the current
  model.
- **Notebook strip** — a persistent bottom strip showing notebook state and
  opening the single notebook surface.

The experiment bar (#434) describes the active mode, field or source or scene,
sampling domain, active plane, simulation time when active, and named
parameters. Clicking its summary opens the owning Model-pane editor; changing
the mode or viewing the summary creates no history entry. Primary actions for
Undo, Redo, Library and Export come from the shared action catalogue, including
disabled reasons and existing shortcuts. Compact layouts keep the summary and
essential actions through the existing sheet and overflow patterns.

The pane split (#435) removes the vertical edge rails and permanent Presets
list. Formula expression, variables and workspace actions belong to the Model
pane in Formula mode; every other mode keeps its own editor. Expert controls
sit under one Advanced disclosure. Unexpanded sections show a concise summary
and an entry point. Preserve the existing setters, history semantics, section
order and persisted layout. The compact view presents the same content through
the existing compact sheet rather than a second compact-only model.

Mode entry cards (#436) explain each mode's scope and examples. Labels and
contextual help are plain-language (#437), using the shared UX checklist.
Readings show live or captured state beside units and assumptions (#438).
Visual hierarchy follows one layout standard (#440): one primary action per
pane, consistent section order, and no more than two disclosure levels.
Colour controls include ramp swatches and a legend (#441). Formula editing
(#442) wraps long expressions and makes token cues legible without changing
the expression grammar.

Saved-scene editing state is explicit (#426): saved, dirty, revert and detach
belong to the saved scene and stay separate from File Save/Open. Resetting or
editing a loaded scene must not overwrite the stored Presets-library scene
without an explicit action.

## Formula, CAS and the shared model

One Formula workspace and one parameter set feed plotting, ODE, comparison,
probes and native symbolic checks (#384). Native and web share the same primary
information architecture. The separate native-only CAS rail and typed command
verbs are removed; every operation is re-homed as a visible control in Formula
or another owning pane, or appears disabled with an honest reason and enabling
path (#403). Native symbolic actions keep their existing backend; on the web
they are disabled with a platform reason, never shown as dead buttons.

Formula shows preview before Apply, with an explicit undo-application entry.
Scalar contours, heatmaps and overlays move to the Plot surface. Prompt parsing
is described in plain language as field description rather than a command
syntax. The ring and plane lessons send their expression through the new
Formula entry point with provenance, while their existing tour targets remain
valid. The lesson snapshot remains valid.

## Notebook

One notebook replaces mode-local saved measurements, overlaps and pinned
probe records (#385). The shared entry model records the model or assumption,
expression, parameters, observation geometry or position, simulation time,
value, uncertainty or an explicit reason it is unavailable, and warnings. It
never fabricates uncertainty for an exact formula.

The notebook entry is serializable and validated in the single scene document
schema (#404). Maxwell shell measurement snapshots migrate while preserving
their values and provenance. Captured parameters and scene snapshots are
distinguished from live state. Unknown or invalid records produce actionable
strict-validation errors instead of silent repair.

Notebook entries are saved explicitly from probes, comparison, sweeps and
lessons (#406) through one builder. A skipped or unavailable observation can
be saved with its reason or the save action stays disabled. Saving is one
undoable transaction and never happens automatically on interaction.

The persistent notebook strip (#405) shows the entry count and state and opens
the single notebook surface in every mode, wide and compact. It explains the
difference between notebook entries (fixed saved observations) and the pins
tray (live references). Compatible same-model entries can be compared
side-by-side with units, parameters, geometry, time and warnings (#407); the
comparison never invents a grade, and incompatible models, units or geometry
show the truthful reason. Restoring an entry's scene replaces the whole durable
workspace through the scene-document transaction with confirmation and one
Undo; an invalid snapshot fails without replacing the current scene. There is
no cross-model conversion.

## Scene documents, files and the Presets library

File Save and Open transfer one bounded scene document (#386, #408) on native
and web. Native uses an atomic file write and the platform file dialog; web
download and upload the same schema. Opening validates the document before
committing. The durable workspace includes every mode's scene, formula,
parameters, scalar overlays, camera and saved notebook entries. Session-only
state such as lessons, tours, sweep previews, transient clicks or exploration
answers is not saved.

Opening a scene or restoring a notebook entry replaces the whole durable
workspace as one history transaction (#409). If a lesson, tour or sweep preview
is active, the user confirms leaving it first; Cancel leaves state and activity
untouched. Confirmed replacement clears stale session-only state, synchronises
camera and drafts with the installed document, and makes Undo restore the
exact prior workspace, including notebook and parameters. Validation or
installation failure leaves the live workspace and history unchanged.

The Presets library (Inspect → Library) is a named SceneStore library and
stays separate from File Save/Open. File operations do not insert, replace or
delete library scenes. An explicit Add to library action may follow, and
failed or cancelled file operations leave the library and current scene
unchanged. The startup
last-working-view record is separate and still wins on restart. External file
writes, library writes and preference records are outside undo. There is no
second project format, cloud storage, autosave or telemetry.

Optional, issue-backed follow-ups are kept bounded in the proposal register
below: recent native files (#410), shareable browser links (#411), and
actionable invalid-import recovery (#412). Invalid imports, newer versions and
read or dialog failures always leave the current scene intact and show a
field- or section-specific error beside a concrete choice to choose another
file, retry or start fresh; there is no permissive silent repair format.

## Workspace-wide edit history

The existing edit-history seam expands from the scene snapshot to one
in-memory workspace transaction (#392). It covers committed scene state, panel
controls and drafts that participate in the document, parameters, scalar
overlays, notebook entries and scene-document restores. A multi-field Apply,
notebook save/remove/restore and whole-workspace restore are each one entry and
undo or redo atomically, never half-restored.

Ordinary single-field edits keep the normal undo path without receipt clutter.
Typing updates the live preview but coalesces into one formula-edit session
with explicit boundaries: the first edit begins the session, and focus loss,
Enter or Apply, a menu action, mode or preset load, or a history command ends
it. The text field keeps its local undo while focused; document undo never
intercepts or double-applies typing. Idle frames, focus changes, camera motion
and simulation ticks never record history.

Records name the actual changed fields and disappear or update when the
transaction is no longer reversible. Undo never rewrites external files,
library scenes or preference records. A rejected or failed Apply or restore
leaves both workspace and history unchanged.

## Shared actions, disabled reasons and command palette

One UI-agnostic action-description layer (#389) supplies each action's identity,
label, enabled or disabled state, a truthful reason when disabled and an
optional enabling action. Menus, shortcuts, the experiment bar, command palette
and contextual controls invoke the same control path, setter and history seam.
Disabled controls show their reason beside the control plus the enabling action
(#390); native-only capability does not offer a fake enabling action on web.

The command palette (#387) opens from the platform chord (Ctrl+K or Cmd+K),
searches actions, presets, lessons, modes, notebook entries and scene
operations from the real catalogue, and invokes the same path. Unavailable
entries remain visible with the same reason and enabling action. It supports
visible keyboard focus, Escape dismissal and pointer selection in wide and
compact layouts, and is discoverable from the View menu and help. It adds no
parallel interpreter or action store.

## Viewport, learning and evidence

Viewport comprehension work (#444) adds a cursor inspector with a pinnable
point probe (#445), labelled axes, ticks, orientation aid and standard view
buttons (#446), explicit sampling resolution, missing-sample indication and an
Increase density action (#447), and a field-properties summary (#448). These
read from the current model's existing truth and applicability rules.

Learning work (#449) adds a question-first lesson library with prediction and
check steps (#450), a general parameter scrubber and measurement sweep (#451),
and a reproducible recipe with Copy CLI (#452) using the same document and
model path as the UI, not a second execution path.

Evidence work (#453) adds CSV export (#454), a named edit-history timeline
with jump-to-entry (#455), and an activity and recovery log (#456). These
describe the same committed state and history; they do not create another
undo stack or document format.

Library and accessibility work (#457) adds preset preview cards with concept
tags, search and preview-before-load (#458), accessibility settings and
readable canvas summaries (#459), a presentation mode with enlarged teaching
cues (#460), and keyboard shortcuts for views, probes and the legend (#461).
Presentation mode changes presentation, not the physics or the document.

## Proposal register

These optional proposals were considered alongside the approved design. They
are issue-backed and not part of the implementation acceptance of the core
design unless their own issue is claimed.

- **N2 — folded into the design:** the Formula workspace and CAS fold-in (#384,
  #403) removes the native-only rail and shares one Formula entry across
  native and web. This is part of the approved design above.
- **N1 — optional:** bounded recent native scene files and an unsaved-change
  prompt before closing or opening over unsaved scene changes (#410). Recent
  entries are bounded, sanitized and pruned when missing; the browser keeps no
  filesystem recents unless a safe equivalent exists. No autosave, recovery
  database, cross-device history or telemetry.
- **N3 — optional:** shareable browser scene links encode one scene document
  in the URL fragment through Copy share link (#411). Validation uses the same
  strict open path; oversized documents notify and offer file export instead.
  There is no server storage, shortener or cloud; native either parses and
  shows the equivalent error or hides the action with a reason. Malformed
  base64, malformed JSON and newer versions fail cleanly, and the link
  round-trips the durable workspace without session-only state.
- **N4 — optional:** actionable invalid scene-import recovery (#412) reports a
  field- or section-specific error beside concrete recovery actions. It keeps
  the current scene intact, offers choose another, retry or start fresh, and
  never performs a silent strict repair or introduces another recovery format.

## Non-goals and constraints

- No new physics model, solver, expression grammar, command language, project
  format or second history.
- Preserve bounded-model truth: units, normalisation, softening, assumptions,
  applicability and uncertainty stay explicit. Do not turn a sampled result into
  an analytic claim.
- Keep native and web on one primary information architecture; platform-only
  capability states its limitation honestly.
- Keep the existing persistence, export, interaction profile and lesson seams;
  do not migrate data or change physics as part of a layout change.
- Wide and compact layouts, pointer and keyboard paths, and the normal entry
  point are all acceptance surfaces.
