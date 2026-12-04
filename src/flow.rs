//! Flow: the vector field as the tracer sees it.
//!
//! A [`Flow`] maps a point in the space being traced to the velocity there.
//! The world [`FieldExpr`] is one flow; a projected slice is another, whose
//! points live in the plane's local `(u, v, 0)` frame and whose velocities are
//! the field projected onto that frame. Keeping this seam generic lets the
//! RK4 tracer walk either space without knowing which one it is in.

use glam::Vec3;
use std::cell::{Cell, RefCell};

use crate::field::FieldExpr;
use crate::field_bake::BakedField;
use crate::plane::PlaneFrame;

/// A velocity field the streamline tracer can integrate.
pub trait Flow {
    /// Velocity at `point` at time `t`; `None` where the field cannot be
    /// evaluated (the trace stops there).
    fn eval(&self, point: Vec3, t: f32) -> Option<Vec3>;

    /// Whether an exact zero velocity means "stationary in this space" rather
    /// than "cannot move, respawn". A plane slice is a lower-dimensional
    /// space: a purely normal world field has no in-plane motion, so its dots
    /// should stay put instead of jumping to a new random spot every frame.
    /// The world flow keeps the historical respawn behavior.
    fn zero_velocity_is_stationary(&self) -> bool {
        false
    }
}

impl Flow for FieldExpr {
    fn eval(&self, point: Vec3, t: f32) -> Option<Vec3> {
        self.eval3_at(point, t)
    }
}

/// A slice's flow: local plane coordinates in, projected local velocity out.
///
/// Positions are `(u, v, 0)` in [`PlaneFrame`]'s basis; evaluation lifts the
/// point to world space for the field, then projects the world velocity back
/// onto the plane so the tracer never leaves the slice.
#[derive(Debug)]
pub struct PlaneFlow<'a, F: Flow = FieldExpr> {
    pub field: &'a F,
    pub frame: PlaneFrame,
}

impl<F: Flow> Copy for PlaneFlow<'_, F> {}

impl<F: Flow> Clone for PlaneFlow<'_, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F: Flow> Flow for PlaneFlow<'_, F> {
    fn eval(&self, point: Vec3, t: f32) -> Option<Vec3> {
        let world = self.frame.to_world(point);
        self.field
            .eval(world, t)
            .map(|velocity| self.frame.project(velocity))
    }

    fn zero_velocity_is_stationary(&self) -> bool {
        true
    }
}

/// A baked lattice viewed through the same seam as [`FieldExpr`] or
/// [`PlaneFlow`].
///
/// The lattice is stored in world coordinates. With `plane = Some(frame)`,
/// evaluation lifts the local `(u, v, 0)` point through
/// [`PlaneFrame::to_world`], samples the world bake, then projects the velocity
/// with [`PlaneFrame::project`], so the result stays in the slice exactly like
/// [`PlaneFlow`]. With `plane = None` it samples the world point directly.
///
/// The simulated time is ignored: a bake is only built for
/// [`FieldExpr::is_time_dependent`] `== false`, so there is no time input to
/// lose. [`SceneFlow::Baked`] is selected by
/// [`crate::viewmodel::State::scene_flow`] when the opt-in is on and the bake
/// still matches the live inputs.
#[derive(Debug, Clone, Copy)]
pub struct BakedFlow<'a> {
    pub baked: &'a BakedField,
    pub plane: Option<PlaneFrame>,
}

impl Flow for BakedFlow<'_> {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        match self.plane {
            Some(frame) => {
                let world = frame.to_world(point);
                self.baked
                    .sample(world)
                    .map(|velocity| frame.project(velocity))
            }
            None => self.baked.sample(point),
        }
    }

    fn zero_velocity_is_stationary(&self) -> bool {
        // A bake is a sampled approximation whose exact-zero cells would
        // otherwise respawn, so both the world-volume and plane-slice views
        // keep a zero-velocity particle put. This matches `SceneFlow::Baked`.
        true
    }
}

/// Electric field of committed softened point charges, in world coordinates.
#[derive(Debug, Clone, Copy)]
pub struct PointChargeFlow<'a>(pub(crate) &'a crate::source_scene::SourceScene);

impl Flow for PointChargeFlow<'_> {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        let electric = self
            .0
            .enabled_sources()
            .filter(|source| source.kind.family() == crate::sources::FieldFamily::Electric);
        let vector =
            crate::sources::point_charge_field(electric, point.as_dvec3(), self.0.softening)?
                .as_vec3();
        vector.is_finite().then_some(vector)
    }
}

/// Magnetic field of committed softened infinite straight wires, in world coordinates.
#[derive(Debug, Clone, Copy)]
pub struct StraightWireFlow<'a>(pub(crate) &'a crate::source_scene::SourceScene);

impl Flow for StraightWireFlow<'_> {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        let value = crate::sources::straight_wire_field(
            self.0.enabled_sources(),
            point.as_dvec3(),
            self.0.softening,
        )?
        .as_vec3();
        value.is_finite().then_some(value)
    }
}

/// Adaptive Electric finite-line Sources flow with one bounded evaluator per
/// snapshot. `RefCell` lets the shared RK flow reuse the evaluator's scratch.
#[derive(Debug)]
pub struct FiniteLineFlow {
    evaluator: RefCell<crate::sources::Evaluator>,
    allow_inaccurate: bool,
    work_used: Cell<u64>,
}

const FINITE_LINE_WORK_PER_QUERY: u64 = 2_048;
const FINITE_LINE_SNAPSHOT_WORK_LIMIT: u64 = 2_000_000;

impl FiniteLineFlow {
    pub(crate) fn new(scene: &crate::source_scene::SourceScene) -> Option<Self> {
        use crate::sources::{EvalOptions, Evaluator, SourceSet, WorkLimits};

        let sources: Vec<_> = scene
            .enabled_sources()
            .filter(|source| {
                matches!(
                    source.kind,
                    crate::sources::SourceKind::FiniteLineCharge { .. }
                )
            })
            .copied()
            .collect();
        let limits = WorkLimits {
            work_per_family: FINITE_LINE_WORK_PER_QUERY,
            cells_per_family: 2_048,
            max_queries: 65_536,
            ..WorkLimits::default()
        };
        let set = SourceSet::new(&sources, &limits, &|| false).ok()?;
        let options = EvalOptions {
            softening: scene.softening,
            limits,
            ..EvalOptions::default()
        };
        let evaluator = Evaluator::new(&set, options, &|| false).ok()?;
        Some(Self {
            evaluator: RefCell::new(evaluator),
            allow_inaccurate: scene.allow_inaccurate,
            work_used: Cell::new(0),
        })
    }
}

/// A numerically integrated source kind supported by the bounded
/// Sources streamline adapter.
#[derive(Debug, Clone, Copy)]
enum AdaptiveSource {
    ChargedRing,
    ChargedDisc,
    SolidSphere,
    CurrentLoop,
    Solenoid,
}

impl AdaptiveSource {
    fn accepts(self, source: &crate::sources::Source) -> bool {
        matches!(
            (self, source.kind),
            (
                Self::ChargedRing,
                crate::sources::SourceKind::ChargedRing { .. }
            ) | (
                Self::ChargedDisc,
                crate::sources::SourceKind::ChargedDisc { .. }
            ) | (
                Self::SolidSphere,
                crate::sources::SourceKind::SolidSphere { .. }
            ) | (
                Self::CurrentLoop,
                crate::sources::SourceKind::CurrentLoop { .. }
            ) | (Self::Solenoid, crate::sources::SourceKind::Solenoid { .. })
        )
    }
}

/// Shared bounded Sources evaluator for distributions that require
/// adaptive integration. `RefCell` reuses scratch across RK calls.
#[derive(Debug)]
struct AdaptiveSourceFlow {
    source_kind: AdaptiveSource,
    evaluator: RefCell<crate::sources::Evaluator>,
    allow_inaccurate: bool,
    work_used: Cell<u64>,
    snapshot_work_limit: u64,
    query_work_limit: u64,
}

impl AdaptiveSourceFlow {
    fn with_policy(
        scene: &crate::source_scene::SourceScene,
        source_kind: AdaptiveSource,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        use crate::sources::{EvalOptions, Evaluator, SourceSet, WorkLimits};

        let sources: Vec<_> = scene.enabled_sources().copied().collect();
        if sources.is_empty() || sources.iter().any(|source| !source_kind.accepts(source)) {
            return None;
        }
        let limits = WorkLimits {
            work_per_family: FINITE_LINE_WORK_PER_QUERY,
            cells_per_family: 2_048,
            max_queries,
            ..WorkLimits::default()
        };
        let set = SourceSet::new(&sources, &limits, &|| false).ok()?;
        let options = EvalOptions {
            softening: scene.softening,
            accuracy,
            limits,
        };
        let evaluator = Evaluator::new(&set, options, &|| false).ok()?;
        Some(Self {
            source_kind,
            evaluator: RefCell::new(evaluator),
            allow_inaccurate: scene.allow_inaccurate,
            work_used: Cell::new(0),
            snapshot_work_limit,
            query_work_limit: limits.work_per_family,
        })
    }

    fn eval(&self, point: Vec3) -> Option<Vec3> {
        use crate::sources::FamilyResult;

        let remaining_work = self
            .snapshot_work_limit
            .saturating_sub(self.work_used.get());
        // Current-loop traces reserve a full query to enforce a strict cap.
        if remaining_work == 0
            || matches!(
                self.source_kind,
                AdaptiveSource::CurrentLoop | AdaptiveSource::Solenoid
            ) && remaining_work < self.query_work_limit
        {
            return None;
        }
        let sample = self
            .evaluator
            .borrow_mut()
            .evaluate(point.as_dvec3(), &|| false);
        let result = match self.source_kind {
            AdaptiveSource::CurrentLoop | AdaptiveSource::Solenoid => sample.magnetic,
            _ => sample.electric,
        };
        let estimate = match result {
            FamilyResult::TargetMet(estimate) => {
                self.charge_work(estimate.diagnostics.work_units);
                estimate
            }
            FamilyResult::AccuracyNotMet(estimate, _) => {
                self.charge_work(estimate.diagnostics.work_units);
                if !self.allow_inaccurate {
                    return None;
                }
                estimate
            }
            FamilyResult::Unavailable(_) => {
                self.charge_work(self.query_work_limit);
                return None;
            }
        };
        let value = estimate.value.as_vec3();
        (value.is_finite() && value.abs().max_element() <= f32::MAX).then_some(value)
    }

    fn charge_work(&self, work: u64) {
        debug_assert!(work <= self.query_work_limit);
        self.work_used
            .set(self.work_used.get().saturating_add(work));
    }
}

/// Adaptive Electric charged-ring Sources flow with one bounded evaluator per
/// snapshot.
#[derive(Debug)]
pub struct ChargedRingFlow(AdaptiveSourceFlow);

impl ChargedRingFlow {
    pub(crate) fn new(scene: &crate::source_scene::SourceScene) -> Option<Self> {
        Self::with_policy(
            scene,
            crate::sources::AccuracyRequest::default(),
            65_536,
            FINITE_LINE_SNAPSHOT_WORK_LIMIT,
        )
    }

    /// Configure a bounded snapshot for external regression tests.
    #[doc(hidden)]
    pub fn with_policy_for_tests(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        Self::with_policy(scene, accuracy, max_queries, snapshot_work_limit)
    }

    fn with_policy(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        AdaptiveSourceFlow::with_policy(
            scene,
            AdaptiveSource::ChargedRing,
            accuracy,
            max_queries,
            snapshot_work_limit,
        )
        .map(Self)
    }
}

impl Flow for ChargedRingFlow {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        self.0.eval(point)
    }
}

/// Adaptive Electric charged-disc Sources flow with one bounded evaluator per
/// snapshot.
#[derive(Debug)]
pub struct ChargedDiscFlow(AdaptiveSourceFlow);

impl ChargedDiscFlow {
    pub(crate) fn new(scene: &crate::source_scene::SourceScene) -> Option<Self> {
        Self::with_policy(
            scene,
            crate::sources::AccuracyRequest::default(),
            65_536,
            FINITE_LINE_SNAPSHOT_WORK_LIMIT,
        )
    }

    /// Configure a bounded snapshot for external accuracy/resource regressions.
    #[doc(hidden)]
    pub fn with_policy_for_tests(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        Self::with_policy(scene, accuracy, max_queries, snapshot_work_limit)
    }

    fn with_policy(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        AdaptiveSourceFlow::with_policy(
            scene,
            AdaptiveSource::ChargedDisc,
            accuracy,
            max_queries,
            snapshot_work_limit,
        )
        .map(Self)
    }
}

impl Flow for ChargedDiscFlow {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        self.0.eval(point)
    }
}

/// Adaptive Electric solid-sphere Sources flow with one bounded evaluator per
/// snapshot.
#[derive(Debug)]
pub struct SolidSphereFlow(AdaptiveSourceFlow);

impl SolidSphereFlow {
    pub(crate) fn new(scene: &crate::source_scene::SourceScene) -> Option<Self> {
        Self::with_policy(
            scene,
            crate::sources::AccuracyRequest::default(),
            65_536,
            FINITE_LINE_SNAPSHOT_WORK_LIMIT,
        )
    }

    /// Configure a bounded snapshot for external accuracy/resource regressions.
    #[doc(hidden)]
    pub fn with_policy_for_tests(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        Self::with_policy(scene, accuracy, max_queries, snapshot_work_limit)
    }

    fn with_policy(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        AdaptiveSourceFlow::with_policy(
            scene,
            AdaptiveSource::SolidSphere,
            accuracy,
            max_queries,
            snapshot_work_limit,
        )
        .map(Self)
    }
}

impl Flow for SolidSphereFlow {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        self.0.eval(point)
    }
}

/// Adaptive Magnetic current-loop Sources flow with one bounded evaluator per
/// snapshot.
#[derive(Debug)]
pub struct CurrentLoopFlow(AdaptiveSourceFlow);

impl CurrentLoopFlow {
    pub(crate) fn new(scene: &crate::source_scene::SourceScene) -> Option<Self> {
        Self::with_policy(
            scene,
            crate::sources::AccuracyRequest::default(),
            65_536,
            FINITE_LINE_SNAPSHOT_WORK_LIMIT,
        )
    }

    /// Configure a bounded snapshot for external accuracy/resource regressions.
    #[doc(hidden)]
    pub fn with_policy_for_tests(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        Self::with_policy(scene, accuracy, max_queries, snapshot_work_limit)
    }

    fn with_policy(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        if scene.display != crate::source_scene::SourceDisplay::Magnetic {
            return None;
        }
        AdaptiveSourceFlow::with_policy(
            scene,
            AdaptiveSource::CurrentLoop,
            accuracy,
            max_queries,
            snapshot_work_limit,
        )
        .map(Self)
    }
}

impl Flow for CurrentLoopFlow {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        self.0.eval(point)
    }
}

/// Adaptive Magnetic continuous-solenoid Sources flow with one bounded evaluator per snapshot.
#[derive(Debug)]
pub struct SolenoidFlow(AdaptiveSourceFlow);

impl SolenoidFlow {
    pub(crate) fn new(scene: &crate::source_scene::SourceScene) -> Option<Self> {
        Self::with_policy(
            scene,
            crate::sources::AccuracyRequest::default(),
            65_536,
            FINITE_LINE_SNAPSHOT_WORK_LIMIT,
        )
    }

    #[doc(hidden)]
    pub fn with_policy_for_tests(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        Self::with_policy(scene, accuracy, max_queries, snapshot_work_limit)
    }

    fn with_policy(
        scene: &crate::source_scene::SourceScene,
        accuracy: crate::sources::AccuracyRequest,
        max_queries: u64,
        snapshot_work_limit: u64,
    ) -> Option<Self> {
        if scene.display != crate::source_scene::SourceDisplay::Magnetic {
            return None;
        }
        AdaptiveSourceFlow::with_policy(
            scene,
            AdaptiveSource::Solenoid,
            accuracy,
            max_queries,
            snapshot_work_limit,
        )
        .map(Self)
    }
}

impl Flow for SolenoidFlow {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        self.0.eval(point)
    }
}

impl Flow for FiniteLineFlow {
    fn eval(&self, point: Vec3, _t: f32) -> Option<Vec3> {
        use crate::sources::FamilyResult;

        // One query is permitted to cross the snapshot budget, but a later
        // query cannot. Every active source belongs to Electric, so at most
        // FINITE_LINE_WORK_PER_QUERY units can be charged for that overshoot.
        if self.work_used.get() >= FINITE_LINE_SNAPSHOT_WORK_LIMIT {
            return None;
        }
        let sample = self
            .evaluator
            .borrow_mut()
            .evaluate(point.as_dvec3(), &|| false);
        let estimate = match sample.electric {
            FamilyResult::TargetMet(estimate) => {
                self.charge_work(estimate.diagnostics.work_units);
                estimate
            }
            FamilyResult::AccuracyNotMet(estimate, _) => {
                self.charge_work(estimate.diagnostics.work_units);
                if !self.allow_inaccurate {
                    return None;
                }
                estimate
            }
            FamilyResult::Unavailable(_) => {
                // Unavailable does not expose partial work in Diagnostics. The
                // evaluator's per-query ceiling is therefore the safe charge,
                // including WorkLimit results that consumed the whole budget.
                self.charge_work(FINITE_LINE_WORK_PER_QUERY);
                return None;
            }
        };
        let value = estimate.value.as_vec3();
        value.is_finite().then_some(value)
    }
}

impl FiniteLineFlow {
    fn charge_work(&self, work: u64) {
        debug_assert!(work <= FINITE_LINE_WORK_PER_QUERY);
        self.work_used
            .set(self.work_used.get().saturating_add(work));
    }
}

/// The field the current scene traces: the world field, a projected slice or an
/// opt-in baked lattice.
#[derive(Debug)]
pub enum SceneFlow<'a> {
    World(&'a FieldExpr),
    MaterialApplied(Vec3, Option<PlaneFrame>),
    Sources(PointChargeFlow<'a>, Option<PlaneFrame>),
    FiniteLineSources(Box<FiniteLineFlow>, Option<PlaneFrame>),
    ChargedRingSources(Box<ChargedRingFlow>, Option<PlaneFrame>),
    ChargedDiscSources(Box<ChargedDiscFlow>, Option<PlaneFrame>),
    SolidSphereSources(Box<SolidSphereFlow>, Option<PlaneFrame>),
    CurrentLoopSources(Box<CurrentLoopFlow>, Option<PlaneFrame>),
    SolenoidSources(Box<SolenoidFlow>, Option<PlaneFrame>),
    MagneticSources(StraightWireFlow<'a>, Option<PlaneFrame>),
    Unavailable,
    Plane(PlaneFlow<'a>),
    Baked(BakedFlow<'a>),
}

impl Flow for SceneFlow<'_> {
    fn eval(&self, point: Vec3, t: f32) -> Option<Vec3> {
        match self {
            SceneFlow::World(field) => field.eval(point, t),
            SceneFlow::MaterialApplied(field, Some(frame)) => PlaneFlow {
                field: &UniformVectorFlow(*field),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::MaterialApplied(field, None) => Some(*field),
            SceneFlow::Sources(field, Some(frame)) => PlaneFlow {
                field,
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::Sources(field, None) => field.eval(point, t),
            SceneFlow::FiniteLineSources(field, Some(frame)) => PlaneFlow {
                field: field.as_ref(),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::FiniteLineSources(field, None) => field.eval(point, t),
            SceneFlow::ChargedRingSources(field, Some(frame)) => PlaneFlow {
                field: field.as_ref(),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::ChargedRingSources(field, None) => field.eval(point, t),
            SceneFlow::ChargedDiscSources(field, Some(frame)) => PlaneFlow {
                field: field.as_ref(),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::ChargedDiscSources(field, None) => field.eval(point, t),
            SceneFlow::SolidSphereSources(field, Some(frame)) => PlaneFlow {
                field: field.as_ref(),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::SolidSphereSources(field, None) => field.eval(point, t),
            SceneFlow::CurrentLoopSources(field, Some(frame)) => PlaneFlow {
                field: field.as_ref(),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::CurrentLoopSources(field, None) => field.eval(point, t),
            SceneFlow::SolenoidSources(field, Some(frame)) => PlaneFlow {
                field: field.as_ref(),
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::SolenoidSources(field, None) => field.eval(point, t),
            SceneFlow::MagneticSources(field, Some(frame)) => PlaneFlow {
                field,
                frame: *frame,
            }
            .eval(point, t),
            SceneFlow::MagneticSources(field, None) => field.eval(point, t),
            SceneFlow::Unavailable => None,
            SceneFlow::Plane(flow) => flow.eval(point, t),
            SceneFlow::Baked(flow) => flow.eval(point, t),
        }
    }

    fn zero_velocity_is_stationary(&self) -> bool {
        match self {
            SceneFlow::Sources(_, plane)
            | SceneFlow::FiniteLineSources(_, plane)
            | SceneFlow::ChargedRingSources(_, plane)
            | SceneFlow::ChargedDiscSources(_, plane)
            | SceneFlow::SolidSphereSources(_, plane)
            | SceneFlow::CurrentLoopSources(_, plane)
            | SceneFlow::SolenoidSources(_, plane)
            | SceneFlow::MagneticSources(_, plane) => plane.is_some(),
            SceneFlow::MaterialApplied(_, plane) => plane.is_some(),
            SceneFlow::Unavailable | SceneFlow::World(_) => false,
            SceneFlow::Plane(flow) => flow.zero_velocity_is_stationary(),
            // A baked lattice is a sampled approximation, so an exact zero is
            // treated like a plane slice rather than triggering respawn.
            SceneFlow::Baked(_) => true,
        }
    }
}

#[derive(Debug)]
struct UniformVectorFlow(Vec3);

impl Flow for UniformVectorFlow {
    fn eval(&self, _point: Vec3, _t: f32) -> Option<Vec3> {
        Some(self.0)
    }
}
