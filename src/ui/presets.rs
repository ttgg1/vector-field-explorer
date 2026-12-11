use eframe::egui;
use log::{debug, warn};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::io;
use std::path::PathBuf;

use crate::export::CameraPreset;
#[cfg(not(target_arch = "wasm32"))]
use crate::export::{delete_preset, load_presets, save_preset};
#[cfg(target_arch = "wasm32")]
use crate::export::{load_wasm_presets, save_wasm_presets};
use crate::plot::PlotKind;
use crate::preset_library::{
    PresetEntry, PresetFilters, PresetGroup, PresetLibrary, ScalarPresetSpec,
};
use crate::presets::{Preset, START_HERE, preset_approximation_label, presets};
use crate::render::Camera;
use crate::scalar::ScalarContext;
use crate::scene_document::SceneDocument;
use crate::scene_store::{self, SceneStore};
use crate::source_presets::source_preset;
use crate::source_scene::FieldMode;
use crate::ui::uniform_flux::UniformFluxState;
use crate::view_command::ViewCommand;
use crate::viewmodel::State;

/// Which of the three Presets bodies is showing. Session-only: it is never
/// persisted or written into a scene, so every fresh session starts on
/// [`PresetDestination::Examples`] even when saved data exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresetDestination {
    Examples,
    SavedScenes,
    CameraViews,
}

impl PresetDestination {
    fn label(self) -> &'static str {
        match self {
            PresetDestination::Examples => "Examples",
            PresetDestination::SavedScenes => "Saved scenes",
            PresetDestination::CameraViews => "Camera views",
        }
    }
}

/// A whole-scene action the Saved scenes body selected this frame. The app
/// captures or applies the scene through the merged [`SceneDocument`] and
/// [`SceneStore`] seams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneAction {
    /// Capture the current view, parameters and camera under the typed name.
    Save,
    /// Apply the named saved scene.
    Load(String),
    /// Save an independent copy of the current experiment under a unique name.
    DuplicateCurrent,
    /// Save an independent copy of the named saved scene.
    Duplicate(String),
}

/// Directory where presets.json lives by default: XDG_CONFIG_HOME if set,
/// otherwise ~/.config/vector-field-explorer.
#[cfg(not(target_arch = "wasm32"))]
pub fn default_preset_dir() -> PathBuf {
    match std::env::var("XDG_CONFIG_HOME") {
        Ok(p) => PathBuf::from(p).join("vector-field-explorer"),
        Err(_) => {
            let home = dirs_next::home_dir().unwrap_or_else(|| PathBuf::from("."));
            home.join(".config/vector-field-explorer")
        }
    }
}

/// The camera action buttons the panel offers, in display order. The labels
/// are pinned by the tests and the commands go through the same
/// [`crate::view_command::apply_view_command`] seam as `R` and `F`.
pub const CAMERA_BUTTONS: &[(&str, ViewCommand)] = &[
    ("Reset view", ViewCommand::Reset),
    ("Fit domain", ViewCommand::Fit),
];

/// The catalogue groups in display order. The library holds entries in
/// catalogue order inside each group; the panel renders these headers in this
/// same fixed order and skips a group with no visible entries.
const PRESET_GROUPS: [PresetGroup; 4] = [
    PresetGroup::Classic,
    PresetGroup::Physics,
    PresetGroup::Sources,
    PresetGroup::Gallery,
];

/// Index of `group` in [`PRESET_GROUPS`]; also the persisted expansion slot.
fn group_index(group: PresetGroup) -> usize {
    PRESET_GROUPS
        .iter()
        .position(|candidate| *candidate == group)
        .expect("every PresetGroup is listed")
}

/// Display heading for one catalogue group.
fn group_title(group: PresetGroup) -> &'static str {
    match group {
        PresetGroup::Classic => "Classic",
        PresetGroup::Physics => "Physics",
        PresetGroup::Sources => "Sources",
        PresetGroup::Gallery => "Gallery",
    }
}

/// The row label for a built-in formula preset. A 3D preset says so; a legacy
/// 2D physics formula carries the honest approximation note.
fn field_preset_label(preset: &Preset) -> String {
    if preset.dimension == 3 {
        return format!("{} (3D)", preset.name);
    }
    match preset_approximation_label(preset.name) {
        Some(note) => format!("{} ({note})", preset.name),
        None => preset.name.to_string(),
    }
}

/// The label a library entry shows: formula rows keep their 3D/approximation
/// annotation, source rows use the plain catalogue name (their summary follows
/// inline).
fn entry_label(entry: &PresetEntry) -> String {
    match entry.group {
        PresetGroup::Classic | PresetGroup::Physics => presets()
            .iter()
            .find(|preset| preset.name == entry.name)
            .map(field_preset_label)
            .unwrap_or_else(|| entry.name.to_string()),
        PresetGroup::Sources | PresetGroup::Gallery => entry.name.to_string(),
    }
}

/// UI panel for exploring built-in examples and managing saved whole scenes
/// and camera-only views. A session-only destination shows one body at a time,
/// starting with the searchable Examples library. The panel's user-facing
/// actions (`save_current`, `load`, `delete`, `load_field`) are factored into
/// plain methods so the buttons in [`PresetPanel::show`] route through exactly
/// the behavior the integration tests in `tests/ui_preset_test.rs` exercise.
///
/// Ticket 14 additions: the row whose camera state was last saved/applied is
/// highlighted (`active`), and deleting takes a confirmation click
/// (`pending_delete`) instead of removing on the first click.
pub struct PresetPanel {
    /// Directory where presets.json lives.
    dir: PathBuf,
    /// Cached list of presets.
    presets: Vec<CameraPreset>,
    /// Pending name for the "Save current view" name field.
    pub new_name: String,
    /// The preset last saved or applied; drives the row highlight.
    active: Option<String>,
    /// The built-in field preset last clicked, so duplicate formulas can
    /// highlight only the row the user picked.
    active_field: Option<String>,
    /// The built-in source preset last clicked.
    active_source: Option<String>,
    /// Preset awaiting the delete confirmation.
    pending_delete: Option<String>,
    /// A camera loaded this frame, for the app to hand to the live view. Taken
    /// once so one click applies one camera.
    applied: Option<Camera>,
    /// One non-blocking note when browser storage cannot hold the list.
    pub storage_note: Option<String>,
    /// The merged built-in formula/source catalogue, indexed once.
    library: PresetLibrary,
    /// Which body is showing. Session-only and defaulting to Examples.
    destination: PresetDestination,
    /// Session-only search text; trimmed by the library's search.
    query: String,
    /// Session-only dimension/animated filters.
    filters: PresetFilters,
    /// Whether each group's body is expanded, in [`PRESET_GROUPS`] order.
    expanded: [bool; 4],
    /// A user expansion toggle since the app last drained it.
    layout_changed: bool,
    /// Saved whole scenes, loaded from the panel's directory / browser key.
    scenes: SceneStore,
    /// Pending name in the "Save current scene" field.
    scene_name: String,
    /// The last scene result or error, cleared by the next successful action.
    scene_message: Option<String>,
    /// Saved scene awaiting the delete confirmation.
    pending_scene_delete: Option<String>,
    /// The saved scene the live document is currently editing, if any.
    ///
    /// Loading a scene binds it; edits then update that saved document in
    /// memory and are flushed before switching away, so switching between an
    /// original and its duplicate preserves each one's independent edits.
    active_scene: Option<String>,
    /// The live document as it stood when the scene was bound, so an unchanged
    /// frame writes nothing even if loading clamped a hand-edited camera value.
    active_baseline: Option<SceneDocument>,
    /// Whether `scenes` holds edits not yet written to storage.
    scenes_dirty: bool,
    /// A scene action selected this frame, drained by the app.
    scene_action: Option<SceneAction>,
    /// Portable collection text buffer.
    scene_text: String,
    /// Session-only promoted prompt activity (#218).
    uniform_flux: UniformFluxState,
}

impl Default for PresetPanel {
    fn default() -> Self {
        Self::new()
    }
}

impl PresetPanel {
    /// Panel pointed at the default data directory on native, or at the
    /// browser's localStorage-backed list on wasm. Built-in field presets stay
    /// available on both.
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = default_preset_dir();
            if let Err(error) = fs::create_dir_all(&dir) {
                warn!(
                    "could not create preset directory {}: {error}",
                    dir.display()
                );
            }
            let presets = match load_presets(&dir) {
                Ok(presets) => presets,
                Err(error) => {
                    warn!("preset load failed from {}: {error}", dir.display());
                    Vec::new()
                }
            };
            let (scenes, scene_note) = scene_store::load_dir(&dir);
            Self::from_parts(dir, presets, None, scenes, scene_note)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let (presets, storage_note) = load_wasm_presets();
            let (scenes, scene_note) = scene_store::load_wasm();
            Self::from_parts(PathBuf::new(), presets, storage_note, scenes, scene_note)
        }
    }

    fn from_parts(
        dir: PathBuf,
        presets: Vec<CameraPreset>,
        storage_note: Option<String>,
        scenes: SceneStore,
        scene_note: Option<String>,
    ) -> Self {
        let library = PresetLibrary::builtin().unwrap_or_else(|error| {
            warn!("preset library could not be built: {error}");
            PresetLibrary::from_entries(Vec::new()).expect("an empty library has no duplicate IDs")
        });
        // Surface both notes when the two stores independently fail: the
        // camera note leads, the scene note follows, and an identical message
        // is shown once.
        let storage_note = match (storage_note, scene_note) {
            (None, None) => None,
            (Some(note), None) | (None, Some(note)) => Some(note),
            (Some(camera), Some(scene)) if camera == scene => Some(camera),
            (Some(camera), Some(scene)) => Some(format!("{camera} {scene}")),
        };
        Self {
            dir,
            presets,
            new_name: String::new(),
            active: None,
            active_field: None,
            active_source: None,
            pending_delete: None,
            applied: None,
            storage_note,
            library,
            destination: PresetDestination::Examples,
            query: String::new(),
            filters: PresetFilters::default(),
            expanded: [true; 4],
            layout_changed: false,
            scenes,
            scene_name: String::new(),
            scene_message: None,
            pending_scene_delete: None,
            active_scene: None,
            active_baseline: None,
            scenes_dirty: false,
            scene_action: None,
            scene_text: String::new(),
            uniform_flux: UniformFluxState::default(),
        }
    }

    /// Panel pointed at an explicit native directory (used by tests).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_with_dir(dir: PathBuf) -> io::Result<Self> {
        if let Err(error) = fs::create_dir_all(&dir) {
            warn!(
                "could not create preset directory {}: {error}",
                dir.display()
            );
        }
        let presets = match load_presets(&dir) {
            Ok(presets) => presets,
            Err(error) => {
                warn!("preset load failed from {}: {error}", dir.display());
                Vec::new()
            }
        };
        let (scenes, scene_note) = scene_store::load_dir(&dir);
        Ok(Self::from_parts(dir, presets, None, scenes, scene_note))
    }

    /// Write the browser list through to localStorage; a storage failure
    /// leaves the in-memory list usable and raises the one panel note.
    #[cfg(target_arch = "wasm32")]
    fn persist_wasm(&mut self) {
        match save_wasm_presets(&self.presets) {
            Ok(()) => self.storage_note = None,
            Err(error) => {
                warn!("preset save failed: {error}");
                self.storage_note = Some(crate::export::storage_note());
            }
        }
    }

    /// Directory this panel persists to.
    pub fn dir(&self) -> &PathBuf {
        &self.dir
    }

    /// Presets currently listed in the panel.
    pub fn presets(&self) -> &[CameraPreset] {
        &self.presets
    }

    /// The highlighted preset row, if any.
    pub fn active_name(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// The highlighted built-in field preset row, if any.
    pub fn active_field_name(&self) -> Option<&str> {
        self.active_field.as_deref()
    }

    /// The highlighted built-in source preset row, if any.
    pub fn active_source_name(&self) -> Option<&str> {
        self.active_source.as_deref()
    }

    /// The preset waiting for a delete confirmation, if any.
    pub fn pending_delete(&self) -> Option<&str> {
        self.pending_delete.as_deref()
    }

    /// The non-blocking storage note, if browser/native storage failed.
    pub fn storage_note(&self) -> Option<&str> {
        self.storage_note.as_deref()
    }

    /// The current search text. Session-only: never persisted.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Replace the search text. Applying a preset keeps it.
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
    }

    /// The active dimension/animated filter set. Session-only.
    pub fn filters(&self) -> PresetFilters {
        self.filters
    }

    /// Replace the filters. Applying a preset keeps them.
    pub fn set_filters(&mut self, filters: PresetFilters) {
        self.filters = filters;
    }

    /// Whether `group` is expanded in the panel.
    pub fn expanded(&self, group: PresetGroup) -> bool {
        self.expanded[group_index(group)]
    }

    /// Expand or collapse `group`, reporting a user layout change to the app.
    /// Re-setting the current value is not a change.
    pub fn set_expanded(&mut self, group: PresetGroup, expanded: bool) {
        let slot = &mut self.expanded[group_index(group)];
        if *slot != expanded {
            *slot = expanded;
            self.layout_changed = true;
        }
    }

    /// The persisted expansion slots, in [`PRESET_GROUPS`] order.
    pub fn expanded_state(&self) -> [bool; 4] {
        self.expanded
    }

    /// Apply startup expansion without reporting a layout edit, so restoring
    /// settings never dirties the scene.
    pub fn restore_expanded(&mut self, expanded: [bool; 4]) {
        self.expanded = expanded;
    }

    /// Drain the pending expansion-change report. `true` exactly once per
    /// user toggle, so the app can mark the settings dirty.
    pub fn take_layout_changed(&mut self) -> bool {
        std::mem::take(&mut self.layout_changed)
    }

    /// Saved whole scenes currently listed in the panel.
    pub fn scenes(&self) -> &SceneStore {
        &self.scenes
    }

    /// The saved scene the live document is currently editing, if any.
    pub fn active_scene(&self) -> Option<&str> {
        self.active_scene.as_deref()
    }

    /// Bind the live document to a saved scene after a successful load.
    ///
    /// `baseline` is the live capture immediately after loading; later edits
    /// update the saved scene in memory, while an unchanged frame is a no-op
    /// even when loading clamped a hand-edited camera value.
    pub fn bind_active_scene(&mut self, baseline: SceneDocument) {
        self.active_scene = Some(baseline.name.clone());
        self.active_baseline = Some(baseline);
    }

    /// Stop attributing live edits to the previously bound saved scene.
    ///
    /// A whole-document replacement (undo/redo, or another snapshot apply) can
    /// restore content that belongs to a different experiment, so keeping the
    /// old binding would let the next sync write that content under the old
    /// scene's name, overwriting it. Unbinding leaves the restored document
    /// untitled until the user explicitly loads a scene. Saving under a name
    /// creates a separate entry and does not re-bind the live document. Pending
    /// in-memory edits stay in [`Self::scenes`] and keep their dirty flag; the
    /// next flush writes them to the scene they were actually made against.
    pub fn clear_active_scene(&mut self) {
        self.active_scene = None;
        self.active_baseline = None;
    }

    /// Replace the active scene's saved document with the live capture.
    ///
    /// The store is updated in memory only; [`Self::flush_scenes`] writes it
    /// before switching away. A no-op when nothing is active or the capture
    /// already matches the stored document, so an idle frame writes nothing.
    pub fn sync_active_scene(&mut self, mut document: SceneDocument) {
        let Some(name) = self.active_scene.clone() else {
            return;
        };
        let Some(existing) = self.scenes.get(&name).cloned() else {
            // The active scene was deleted elsewhere; stop binding to it.
            self.active_scene = None;
            self.active_baseline = None;
            return;
        };
        document.name = name;
        if self.active_baseline.as_ref() == Some(&document) || existing == document {
            return;
        }
        let mut next = self.scenes.clone();
        let baseline = document.clone();
        if let Err(error) = next.upsert(document) {
            self.scene_message = Some(format!("Scene could not be updated: {error}"));
            return;
        }
        self.scenes = next;
        self.active_baseline = Some(baseline);
        self.scenes_dirty = true;
    }

    /// Persist in-memory scene edits, if any, and clear the dirty flag.
    ///
    /// A failed write keeps the edits in memory and returns the reason so the
    /// app can refuse to switch away and lose them.
    pub fn flush_scenes(&mut self) -> Result<(), String> {
        if !self.scenes_dirty {
            return Ok(());
        }
        if let Err(error) = self.persist_scenes(&self.scenes) {
            let message = format!("Scene could not be updated: {error}");
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        self.scenes_dirty = false;
        Ok(())
    }

    /// The typed name in the "Save current scene" field.
    pub fn scene_name(&self) -> &str {
        &self.scene_name
    }

    /// Replace the typed name in the "Save current scene" field.
    pub fn set_scene_name(&mut self, name: impl Into<String>) {
        self.scene_name = name.into();
    }

    /// The scene action selected this frame, taken once so one click applies
    /// exactly one save or load.
    pub fn take_scene_action(&mut self) -> Option<SceneAction> {
        self.scene_action.take()
    }

    /// Validate, store and persist `document` at the current format version.
    ///
    /// A duplicate name, an invalid document or a failed write leaves the
    /// in-memory store unchanged and reports the reason in [`Self::scene_message`].
    pub fn insert_scene(&mut self, document: SceneDocument) -> Result<(), String> {
        let name = document.name.clone();
        if self.scenes.get(&name).is_some() {
            let message = format!("A scene named {name:?} already exists.");
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        let mut next = self.scenes.clone();
        if let Err(error) = next.upsert(document) {
            let message = format!("Scene could not be saved: {error}");
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        if let Err(error) = self.persist_scenes(&next) {
            let message = format!("Scene could not be saved: {error}");
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        self.scenes = next;
        self.scenes_dirty = false;
        self.scene_message = Some(format!("Saved scene {name:?}."));
        Ok(())
    }

    /// Remove the named scene, persist the result and report whether one was
    /// removed. A failed write keeps the store and the confirmation pending.
    pub fn delete_scene(&mut self, name: &str) -> bool {
        let mut next = self.scenes.clone();
        if !next.delete(name) {
            return false;
        }
        if let Err(error) = self.persist_scenes(&next) {
            self.scene_message = Some(format!("Scene could not be deleted: {error}"));
            return false;
        }
        self.scenes = next;
        self.scenes_dirty = false;
        if self.active_scene.as_deref() == Some(name) {
            self.active_scene = None;
            self.active_baseline = None;
        }
        if self.pending_scene_delete.as_deref() == Some(name) {
            self.pending_scene_delete = None;
        }
        self.scene_message = Some(format!("Deleted scene {name:?}."));
        true
    }

    /// Save an independent copy of `document` under a unique name and persist
    /// the result. The base name comes from the document itself; an empty name
    /// falls back to `Experiment`. Returns the copy's name.
    ///
    /// Duplicating changes the saved-scene collection, not the live document,
    /// so it is deliberately outside the document undo stack. The result line
    /// states that distinction rather than inventing a hidden history.
    pub fn duplicate_current_experiment(
        &mut self,
        mut document: SceneDocument,
    ) -> Result<String, String> {
        let typed = self.scene_name.trim();
        if !typed.is_empty() {
            document.name = typed.to_string();
        } else if document.name.trim().is_empty() {
            document.name = "Experiment".to_string();
        }
        self.duplicate_document(document)
    }

    /// Duplicate the saved scene named `source` under a unique name, persist
    /// the result and return the copy's name. A missing source or full store is
    /// reported through [`Self::scene_message`].
    pub fn duplicate_scene(&mut self, source: &str) -> Result<String, String> {
        let Some(document) = self.scenes.get(source).cloned() else {
            let message = format!("Scene {source:?} is no longer available.");
            self.scene_message = Some(message.clone());
            return Err(message);
        };
        self.duplicate_document(document)
    }

    fn duplicate_document(&mut self, mut document: SceneDocument) -> Result<String, String> {
        if self.scenes.scenes().len() >= scene_store::MAX_SCENES {
            let message = format!(
                "Scene could not be duplicated: scene store is full: at most {} scenes are allowed",
                scene_store::MAX_SCENES
            );
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        let source = document.name.clone();
        let name = self.scenes.unique_copy_name(&source);
        document.name = name.clone();
        let mut next = self.scenes.clone();
        if let Err(error) = next.upsert(document) {
            let message = format!("Scene could not be duplicated: {error}");
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        if let Err(error) = self.persist_scenes(&next) {
            let message = format!("Scene could not be duplicated: {error}");
            self.scene_message = Some(message.clone());
            return Err(message);
        }
        self.scenes = next;
        self.scenes_dirty = false;
        self.scene_message = Some(format!(
            "Duplicated experiment {source:?} as {name:?}. Saved scenes are outside document undo."
        ));
        Ok(name)
    }

    /// The last scene result or error, if any.
    pub fn scene_message(&self) -> Option<&str> {
        self.scene_message.as_deref()
    }

    /// Replace the scene result line (`None` clears it).
    pub fn set_scene_message(&mut self, message: Option<String>) {
        self.scene_message = message;
    }

    /// The portable collection text buffer.
    pub fn scene_text(&self) -> &str {
        &self.scene_text
    }

    /// Replace the portable collection text buffer.
    pub fn set_scene_text(&mut self, text: impl Into<String>) {
        self.scene_text = text.into();
    }

    /// Persist `store` at the panel's directory or browser key.
    fn persist_scenes(&self, store: &SceneStore) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            scene_store::save_dir(&self.dir, store)
        }
        #[cfg(target_arch = "wasm32")]
        {
            scene_store::save_wasm(store)
        }
    }

    /// Parse the portable text and replace the store only on success.
    fn apply_scene_text(&mut self) {
        let next = match scene_store::import_store(&self.scene_text) {
            Ok(next) => next,
            Err(error) => {
                self.scene_message = Some(format!("Scene text is invalid: {error}"));
                return;
            }
        };
        if let Err(error) = self.persist_scenes(&next) {
            self.scene_message = Some(format!("Scene collection could not be saved: {error}"));
            return;
        }
        self.scenes = next;
        self.scenes_dirty = false;
        self.active_scene = None;
        self.active_baseline = None;
        self.pending_scene_delete = None;
        self.scene_message = Some("Applied scene collection.".to_string());
    }

    /// The typed name currently in the "Save current view" field.
    pub fn new_name(&self) -> &str {
        &self.new_name
    }

    /// Replace the typed name in the "Save current view" field.
    pub fn set_new_name(&mut self, name: impl Into<String>) {
        self.new_name = name.into();
    }

    /// The camera state applied by a `load` this frame, for the app to move
    /// the live view. Taken once per click.
    pub fn take_applied(&mut self) -> Option<Camera> {
        self.applied.take()
    }

    /// Drop the row highlight (e.g. after the camera was reset elsewhere).
    pub fn clear_active(&mut self) {
        self.active = None;
    }

    /// Persist the current camera state under `name` and list it immediately.
    /// Saving with an existing name replaces that entry (existing ruling);
    /// the saved preset becomes the highlighted row.
    pub fn save_current(&mut self, name: &str, camera: &Camera) -> io::Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Err(error) = save_preset(&self.dir, name, camera) {
                warn!("preset save failed: {error}");
                self.storage_note = Some(format!("Camera preset could not be saved: {error}"));
                return Err(error);
            }
            self.storage_note = None;
        }
        self.presets.retain(|p| p.name != name);
        self.presets.push(CameraPreset {
            name: name.to_owned(),
            position: camera.position,
            scale: camera.scale,
        });
        #[cfg(target_arch = "wasm32")]
        self.persist_wasm();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.storage_note = None;
        }
        self.active = Some(name.to_owned());
        debug!("preset saved: {name}");
        Ok(())
    }

    /// Apply the named preset to the camera and highlight its row. Returns
    /// false — leaving the camera and highlight untouched — if no such preset
    /// is listed.
    pub fn load(&mut self, name: &str, camera: &mut Camera) -> bool {
        match self.presets.iter().find(|p| p.name == name) {
            Some(p) => {
                camera.position = p.position;
                camera.scale = p.scale;
                self.active = Some(name.to_owned());
                self.applied = Some(Camera {
                    position: p.position,
                    scale: p.scale,
                });
                debug!("preset loaded: {name}");
                true
            }
            None => {
                warn!("preset load failed: no preset named {name}");
                false
            }
        }
    }

    /// Ask for confirmation before removing the named preset.
    pub fn request_delete(&mut self, name: &str) {
        self.pending_delete = Some(name.to_owned());
    }

    /// Drop the pending delete request (the user cancelled).
    pub fn cancel_delete(&mut self) {
        self.pending_delete = None;
    }

    /// Remove the named preset from the panel list and from disk. Clears both
    /// the pending request and the highlight when they name this preset.
    pub fn delete(&mut self, name: &str) -> io::Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Err(error) = delete_preset(&self.dir, name) {
                warn!("preset delete failed: {error}");
                self.storage_note = Some(format!("Camera preset could not be deleted: {error}"));
                return Err(error);
            }
            self.storage_note = None;
        }
        self.presets.retain(|p| p.name != name);
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }
        if self.pending_delete.as_deref() == Some(name) {
            self.pending_delete = None;
        }
        #[cfg(target_arch = "wasm32")]
        self.persist_wasm();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.storage_note = None;
        }
        debug!("preset deleted: {name}");
        Ok(())
    }

    /// Load a built-in field preset into the scene state: its formula and the
    /// matching 2D/3D mode. Returns false — leaving the state untouched — when
    /// no preset carries that name. Camera preset rows are unaffected.
    pub fn load_field(&mut self, name: &str, state: &mut State) -> bool {
        let scalar = self
            .library
            .entries()
            .iter()
            .find(|entry| entry.name == name)
            .and_then(|entry| entry.scalar);
        if let Some(spec) = scalar {
            return self.load_scalar_preset(name, spec, state);
        }
        match presets().iter().find(|preset| preset.name == name) {
            Some(preset) => {
                // A field preset is always a vector formula: return to Formula
                // before the vector projection/formula setters so the saved
                // source scene is preserved but no longer sampled.
                state.set_field_mode(FieldMode::Formula);
                // A field preset is always a vector field: return there before
                // the vector projection/formula setters so a scalar kind can
                // never reinterpret the preset text as a scalar draft.
                state.set_plot_kind(PlotKind::VectorField);
                state.set_mode(preset.dimension == 3);
                state.set_formula(preset.formula.to_string());
                self.active_field = Some(name.to_owned());
                self.active_source = None;
                debug!("field preset loaded: {name}");
                true
            }
            None => {
                warn!("field preset load failed: no preset named {name}");
                false
            }
        }
    }

    /// Load a scalar catalogue row into the shipped surface workbench. The
    /// vector formula and source scene are left untouched, so switching back to
    /// a vector row is non-destructive. Returns false without mutating the
    /// state when the static row asks for an unsupported contour count.
    fn load_scalar_preset(
        &mut self,
        name: &str,
        spec: ScalarPresetSpec,
        state: &mut State,
    ) -> bool {
        // Check the static row's contour count before any setter runs: unlike
        // `set_scalar_contour_levels`, a rejected row must leave the whole
        // state untouched rather than commit the earlier setters and then fail.
        if spec.contour_levels as usize > crate::scalar_view::MAX_CONTOUR_LEVELS {
            warn!("scalar preset load failed: {name} requests unsupported contour levels");
            return false;
        }
        state.set_field_mode(FieldMode::Formula);
        state.set_plot_kind(spec.kind);
        state.set_scalar_source(ScalarContext::Surface, spec.expr.to_string());
        state.set_show_scalar_heatmap(spec.show_heatmap);
        state
            .set_scalar_contour_levels(spec.contour_levels)
            .expect("the bounds pre-check above already accepted the contour count");
        self.active_field = Some(name.to_owned());
        self.active_source = None;
        debug!("scalar preset loaded: {name}");
        true
    }

    /// Load one built-in source preset through the ordinary source-scene
    /// setters. Returns false — leaving the state and highlight untouched —
    /// when no preset carries that name. Camera preset rows are unaffected.
    pub fn load_source_field(&mut self, name: &str, state: &mut State) -> bool {
        match source_preset(name) {
            Some(preset) => {
                if !crate::source_presets::load_source_preset(preset, state) {
                    warn!("source preset load failed: {name} did not validate");
                    return false;
                }
                self.active_source = Some(name.to_owned());
                self.active_field = None;
                debug!("source preset loaded: {name}");
                true
            }
            None => {
                warn!("source preset load failed: no preset named {name}");
                false
            }
        }
    }

    /// Draw the Examples body: search, dimension/animated filters, the
    /// quick-start rows and the grouped built-in catalogue. A no-match search
    /// offers an explicit clear that touches only this body's query and
    /// filters, so saved scenes and camera views are never filtered by it.
    fn show_examples(&mut self, ui: &mut egui::Ui, state: &mut State) -> bool {
        let mut requested_fit = false;
        // Search and filters narrow the merged library for this frame; the
        // query is session-only while the expansion below persists.
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Search presets")
                .desired_width(200.0),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Dimension");
            ui.selectable_value(&mut self.filters.dimension, None, "All");
            ui.selectable_value(&mut self.filters.dimension, Some(2), "2D");
            ui.selectable_value(&mut self.filters.dimension, Some(3), "3D");
            ui.checkbox(&mut self.filters.animated, "Animated");
        });

        let matches: Vec<PresetEntry> = self
            .library
            .search_filtered(&self.query, self.filters)
            .into_iter()
            .cloned()
            .collect();
        if matches.is_empty() {
            ui.weak("No presets match");
            if ui
                .button("Clear search and filters")
                .on_hover_text("Clear only the example search and dimension/animated filters")
                .clicked()
            {
                self.query.clear();
                self.filters = PresetFilters::default();
            }
            return false;
        }

        // Keep the old quick-start rows above the full catalogue. They follow
        // the same search/filter and load through the same row method, so the
        // panel still opens with the familiar three-row shortlist.
        let start_here: Vec<&PresetEntry> = START_HERE
            .iter()
            .filter_map(|name| matches.iter().find(|entry| entry.name == *name))
            .collect();
        if !start_here.is_empty() {
            ui.weak("Start here");
            for entry in start_here {
                if self.show_entry(ui, entry, state, false) {
                    requested_fit = true;
                }
            }
            ui.add_space(4.0);
        }
        for (index, group) in PRESET_GROUPS.into_iter().enumerate() {
            let entries: Vec<&PresetEntry> = matches
                .iter()
                .filter(|entry| entry.group == group)
                .collect();
            if entries.is_empty() {
                continue;
            }
            let title = format!("{} ({})", group_title(group), entries.len());
            let response = egui::CollapsingHeader::new(title)
                .id_salt(("preset_group", index))
                .open(Some(self.expanded[index]))
                .show(ui, |ui| {
                    for entry in entries {
                        if self.show_entry(ui, entry, state, true) {
                            requested_fit = true;
                        }
                    }
                });
            // A header click is a layout change, never a preset load.
            if response.header_response.clicked() {
                self.expanded[index] = !self.expanded[index];
                self.layout_changed = true;
            }
        }
        requested_fit
    }

    /// Draw the Saved scenes body: whole-scene save/load/duplicate/delete, the
    /// active binding and the portable collection disclosure. Every mutation
    /// persists immediately and reports through [`Self::scene_message`]; a load
    /// is reported to the app as one action.
    fn show_saved_scenes(&mut self, ui: &mut egui::Ui) {
        match &self.active_scene {
            Some(name) => ui.weak(format!("Editing saved scene \"{name}\"")),
            None => ui.weak("Not editing a saved scene"),
        };

        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.scene_name)
                    .hint_text("Scene name")
                    .desired_width(140.0),
            );
            let has_name = !self.scene_name.trim().is_empty();
            if ui
                .add_enabled(has_name, egui::Button::new("Save current scene"))
                .on_hover_text("Save the whole scene: view, parameters and camera")
                .clicked()
            {
                self.scene_action = Some(SceneAction::Save);
            }
            if ui
                .button("Duplicate experiment")
                .on_hover_text(
                    "Save an independent copy of the current view, parameters and camera under a new name",
                )
                .clicked()
            {
                self.scene_action = Some(SceneAction::DuplicateCurrent);
            }
        });

        if self.scenes.scenes().is_empty() {
            ui.weak("No saved scenes yet");
        }
        // Clone the names so the store can be mutated from the rows.
        let names: Vec<String> = self
            .scenes
            .scenes()
            .iter()
            .map(|scene| scene.name.clone())
            .collect();
        for name in &names {
            let is_active = self.active_scene.as_deref() == Some(name.as_str());
            ui.horizontal_wrapped(|ui| {
                ui.label(name);
                if is_active {
                    ui.weak("editing");
                }
                if ui
                    .button("Load")
                    .on_hover_text("Load this scene without touching UI preferences")
                    .clicked()
                {
                    self.pending_scene_delete = None;
                    self.scene_action = Some(SceneAction::Load(name.clone()));
                }
                if ui
                    .button("Duplicate")
                    .on_hover_text("Save an independent copy of this scene under a new name")
                    .clicked()
                {
                    self.scene_action = Some(SceneAction::Duplicate(name.clone()));
                }
                if ui
                    .button("Delete")
                    .on_hover_text("Delete this scene (asks for confirmation)")
                    .clicked()
                {
                    self.pending_scene_delete = Some(name.clone());
                }
            });
            if self.pending_scene_delete.as_deref() == Some(name.as_str()) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 70, 70),
                        format!("Delete scene \"{name}\"?"),
                    );
                    if ui.button("Delete scene").clicked() {
                        self.delete_scene(name);
                    }
                    if ui.button("Cancel").clicked() {
                        self.pending_scene_delete = None;
                    }
                });
            }
        }

        if let Some(message) = &self.scene_message {
            ui.add(egui::Label::new(message).wrap());
        }

        ui.separator();
        egui::CollapsingHeader::new("Portable scene collection")
            .id_salt("portable_scene_collection")
            .default_open(false)
            .show(ui, |ui| {
                ui.weak(
                    "Apply text replaces the whole saved collection; it does not load a scene.",
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Export text")
                        .on_hover_text("Fill the text below with every saved scene")
                        .clicked()
                    {
                        match scene_store::export_store(&self.scenes) {
                            Ok(text) => {
                                self.scene_text = text;
                                self.scene_message =
                                    Some("Exported the scene collection.".to_string());
                            }
                            Err(error) => {
                                self.scene_message =
                                    Some(format!("Scenes could not be exported: {error}"));
                            }
                        }
                    }
                    if ui
                        .add_enabled(!self.scene_text.is_empty(), egui::Button::new("Copy"))
                        .on_hover_text("Copy the portable scene text")
                        .clicked()
                    {
                        ui.ctx().copy_text(self.scene_text.clone());
                    }
                });
                ui.add(
                    egui::TextEdit::multiline(&mut self.scene_text)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Portable scene collection text"),
                );
                if ui
                    .button("Apply text")
                    .on_hover_text("Replace the saved collection with this text, not load a scene")
                    .clicked()
                {
                    self.apply_scene_text();
                }
            });
    }

    /// Draw the Camera views body. These rows save and restore only the camera:
    /// loading one never changes the field model, its parameters or the bound
    /// saved scene. The one-shot `applied` contract is unchanged.
    fn show_camera_views(&mut self, ui: &mut egui::Ui, camera: &mut Camera) {
        ui.weak(
            "Camera views save and restore the view only. Loading one does not change the field model or its inputs.",
        );
        if let Some(note) = &self.storage_note {
            ui.weak(note).on_hover_text(
                "Saving still works for this session; the browser refused persistent storage.",
            );
        }
        if self.presets.is_empty() {
            ui.weak("No saved views yet.");
        }

        // Rows for the current list. Names are cloned so the list can be
        // mutated inside the loop.
        let names: Vec<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        for name in &names {
            let is_active = self.active.as_deref() == Some(name.as_str());
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(is_active, name)
                    .on_hover_text("Apply this saved view (the field model stays put)")
                    .clicked()
                {
                    self.load(name, camera);
                }
                if is_active {
                    ui.weak("active");
                }
                if ui
                    .button("Delete")
                    .on_hover_text("Delete this preset (asks for confirmation)")
                    .clicked()
                {
                    self.request_delete(name);
                }
            });
            if self.pending_delete.as_deref() == Some(name.as_str()) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 70, 70),
                        format!("Delete \"{name}\"?"),
                    );
                    if ui.button("Delete").clicked()
                        && let Err(e) = self.delete(name)
                    {
                        warn!("preset delete failed: {e}");
                    }
                    if ui.button("Cancel").clicked() {
                        self.cancel_delete();
                    }
                });
            }
        }

        // Save the current camera as a preset. Duplicate names replace the
        // existing entry (existing ruling), so the name field is not claimed
        // to be unique.
        ui.separator();
        ui.label("Save current view");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text("Preset name")
                    .desired_width(140.0),
            );
            let name = self.new_name.clone();
            if ui
                .add_enabled(!name.is_empty(), egui::Button::new("Save current view"))
                .on_hover_text(
                    "Save the current camera under this name (replaces an existing name)",
                )
                .clicked()
            {
                if self.save_current(&name, camera).is_ok() {
                    self.new_name.clear();
                } else {
                    warn!("preset save failed");
                }
            }
        });
    }

    /// Draw one library row: its label keeps the formula annotations, its
    /// summary follows inline, and a click applies through the existing
    /// formula/source loader. When `show_prompt` is set for a catalogue (not
    /// quick-start) row, the loaded row's prompt, assumptions and promoted
    /// activity follow the row (#218). Returns true when a source entry loaded,
    /// so the caller can frame it. Expansion/search state is never touched
    /// here.
    fn show_entry(
        &mut self,
        ui: &mut egui::Ui,
        entry: &PresetEntry,
        state: &mut State,
        show_prompt: bool,
    ) -> bool {
        let selected = match entry.group {
            PresetGroup::Classic | PresetGroup::Physics => match entry.scalar {
                Some(spec) => {
                    state.field_mode == FieldMode::Formula
                        && self.active_field.as_deref() == Some(entry.name)
                        && state.plot.kind == spec.kind
                        && state.plot.surface.source == spec.expr
                }
                None => presets()
                    .iter()
                    .find(|preset| preset.name == entry.name)
                    .is_some_and(|preset| {
                        self.active_field.as_deref() == Some(entry.name)
                            && state.formula == preset.formula
                            && state.mode_3d == (preset.dimension == 3)
                    }),
            },
            PresetGroup::Sources | PresetGroup::Gallery => {
                state.field_mode == FieldMode::Sources
                    && self.active_source.as_deref() == Some(entry.name)
            }
        };
        let mut source_loaded = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(selected, entry_label(entry))
                .on_hover_text(if entry.summary.is_empty() {
                    entry.filters.dimension.map_or_else(
                        || format!("Load the {} preset", entry.name),
                        |dimension| format!("Load the {dimension}D {} preset", entry.name),
                    )
                } else {
                    entry.summary.to_owned()
                })
                .clicked()
            {
                match entry.group {
                    PresetGroup::Classic | PresetGroup::Physics => {
                        self.load_field(entry.name, state);
                    }
                    PresetGroup::Sources | PresetGroup::Gallery => {
                        source_loaded = self.load_source_field(entry.name, state);
                    }
                }
            }
            if !entry.summary.is_empty() {
                ui.weak(entry.summary);
            }
        });
        if show_prompt {
            self.show_entry_prompt(ui, entry, state);
        }
        source_loaded
    }

    /// The loaded row's prompt, assumptions and (where promoted) clickable
    /// activity, rendered directly under its catalogue row so it stays beside
    /// the loaded scene in wide and compact layouts. Only prompts with a
    /// tested destination get an action; every other prompt is informational
    /// text (#218).
    fn show_entry_prompt(&mut self, ui: &mut egui::Ui, entry: &PresetEntry, state: &mut State) {
        let active = match entry.group {
            PresetGroup::Classic | PresetGroup::Physics => {
                self.active_field.as_deref() == Some(entry.name)
            }
            PresetGroup::Sources | PresetGroup::Gallery => {
                self.active_source.as_deref() == Some(entry.name)
            }
        };
        if !active || entry.exploration_prompt.is_empty() {
            return;
        }
        ui.separator();
        ui.weak(format!("Exploring {}", entry.name));
        if !entry.assumptions.is_empty() {
            ui.label(format!("Assumptions: {}", entry.assumptions));
        }
        ui.label(entry.exploration_prompt);
        if crate::preset_library::exploration_activity(entry.name).is_some() {
            if self.uniform_flux.is_open() {
                crate::ui::uniform_flux::show(ui, state, &mut self.uniform_flux);
            } else if ui
                .button("Open flux investigation")
                .on_hover_text("Read the closed-box flux of the loaded formula in this session")
                .clicked()
            {
                self.uniform_flux.open();
            }
        }
    }

    /// Draw the panel. Returns the camera command a `Reset view` / `Fit
    /// domain` button asked for this frame (the app applies it through the
    /// view-command seam).
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        camera: &mut Camera,
        state: &mut State,
    ) -> Option<ViewCommand> {
        self.show_compact(ui, camera, state, false)
    }

    pub fn show_compact(
        &mut self,
        ui: &mut egui::Ui,
        camera: &mut Camera,
        state: &mut State,
        compact: bool,
    ) -> Option<ViewCommand> {
        if compact {
            ui.spacing_mut().interact_size.y = crate::ui::layout::COMPACT_ROW_HEIGHT;
            ui.spacing_mut().item_spacing.y = crate::ui::layout::COMPACT_ITEM_SPACING;
        }
        self.show_inner(ui, camera, state)
    }

    fn show_inner(
        &mut self,
        ui: &mut egui::Ui,
        camera: &mut Camera,
        state: &mut State,
    ) -> Option<ViewCommand> {
        ui.heading("Presets");

        // Camera actions (ticket 18): clickable twins of `R` and `F`, kept
        // next to the presets so the view controls live in one place.
        let mut requested = None;
        ui.horizontal_wrapped(|ui| {
            for (label, command) in CAMERA_BUTTONS {
                let tooltip = match command {
                    ViewCommand::Reset => "Restore the default view (R)",
                    ViewCommand::Fit => "Frame the whole domain (F)",
                    _ => "",
                };
                if ui.button(*label).on_hover_text(tooltip).clicked() {
                    requested = Some(*command);
                }
            }
        });

        // One wrapping destination selector, shared by Wide and Compact. Only
        // the selected body draws, so the example query never filters saved
        // data and navigation alone never loads or saves anything.
        ui.horizontal_wrapped(|ui| {
            for destination in [
                PresetDestination::Examples,
                PresetDestination::SavedScenes,
                PresetDestination::CameraViews,
            ] {
                ui.selectable_value(&mut self.destination, destination, destination.label());
            }
        });

        match self.destination {
            PresetDestination::Examples => {
                if self.show_examples(ui, state) {
                    requested = Some(ViewCommand::Fit);
                }
            }
            PresetDestination::SavedScenes => self.show_saved_scenes(ui),
            PresetDestination::CameraViews => self.show_camera_views(ui, camera),
        }

        requested
    }
}
