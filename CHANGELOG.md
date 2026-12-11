# Changelog

All notable changes to Vector Field Explorer are recorded here. The project
follows [Semantic Versioning](https://semver.org/). Entries describe the
user-facing result; see the linked release for assets.

## [0.2.0] - 2026-12-11

Second release, following `v0.1.0`.

### Changed

- Redesigned the control panel around focused inspectors: Sources, Appearance
  and field probes now lead with the readings or style they control, and
  Interaction puts searchable shortcuts first.
- Reordered the Physics teaching panels so the model precedes its experiment:
  the ODE model comes before the trajectory, the induction model before the
  Faraday check, the materials model above the field view, and the Maxwell
  panel leads with experiment checks.
- Opened Presets on the example library and made the experiment notebook lead
  with pinned readings.
- Made the CAS panel result-first and compact, stating assumptions once and
  aligning scene-action refusals.
- Floated the prompt glossary in its own window, with title-bar close and
  reopen.
- Added equation disclosures across the teaching workflows: the active
  equation panel, Materials case equations, the current-field ODE equation,
  the induced-electromotive-force equation, and live static Maxwell equations.
- Added streamline tracing for the source, magnetic current-loop, solenoid,
  charged-disc, charged-ring, solid-sphere, applied-material and Maxwell wave
  fields, plus divergence controls.

### Added

- Experiment notebook for capturing and pinning measurements alongside the
  live scene, including test API coverage.
- Prompt interpretation help with an in-context glossary.
- Grandfathered shortcut migration so existing user shortcuts survive the
  Interaction redesign.

### Fixed

- Release-audit fixes for saved-data and CAS truth handling, I/O and lifecycle
  behavior, and formula Unicode normalization.
- Release-audit dipole and plane-wave corrections.
- Rebound panel drafts after Griffiths restores so restored state does not
  leave stale editor text.
- Invalidated flow geometry when a refused bake drops a lattice.
