//! Sampling: field + domain grid + view options → arrow instance data.
//!
//! An optional [`ColorMapping`] (issue #83) overrides the legacy colormap and
//! magnitude range. When present, the mapping receives stats built from the
//! arrows actually drawn and colours each arrow with its selected quantity.
//! Legacy-equivalent mappings are byte-identical to the old path. Plane
//! sampling uses the projected local vector for direction and components,
//! because that is the vector drawn on the slice.

use glam::UVec3;

use crate::color_mapping::{ColorMapping, ColorSample, ColorStats};
use crate::colormap::Colormap;
use crate::divergence::sampled_divergence;
use crate::domain::Domain;
use crate::field::FieldExpr;
use crate::plane::PlaneFrame;

/// How arrows are painted: either a fixed magnitude range, or auto-fit to
/// the magnitudes actually sampled. `color_mapping` takes precedence when it
/// is `Some`.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewOptions {
    pub colormap: Colormap,
    pub color_range: Option<(f32, f32)>,
    pub color_mapping: Option<ColorMapping>,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            colormap: Colormap::Viridis,
            color_range: None,
            color_mapping: None,
        }
    }
}

/// One sampled arrow: position, unit direction, true magnitude, color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArrowData {
    pub position: glam::Vec3,
    /// Unit direction of the field at `position`.
    pub dir: glam::Vec3,
    /// Field magnitude (unchanged by any later direction normalization).
    pub mag: f32,
    /// Sampled finite-difference divergence at this lattice point, if available.
    pub divergence: Option<f32>,
    pub color: [u8; 3],
}

pub(crate) type SampledArrow = (glam::Vec3, glam::Vec3, f32, Option<f32>);

/// (min, max) magnitude over sampled arrows; empty slice → (0.0, 0.0).
pub fn magnitude_range(arrows: &[ArrowData]) -> (f32, f32) {
    if arrows.is_empty() {
        return (0.0, 0.0);
    }
    let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
    for a in arrows {
        min = min.min(a.mag);
        max = max.max(a.mag);
    }
    (min, max)
}

/// Sample `field` over `domain.grid_points(grid)`, skipping degenerate
/// arrows (non-finite field values, or nearly zero-length directions).
pub fn sample_field_at(
    field: &FieldExpr,
    domain: &Domain,
    grid: UVec3,
    view: &ViewOptions,
    t: f32,
) -> Vec<ArrowData> {
    let vectors = domain
        .grid_points(grid)
        .map(|p| field.eval3_at(p, t))
        .collect::<Vec<_>>();
    let divergence = sampled_divergence(&vectors, grid, grid_spacing(domain.domain_size(), grid));
    let mut sampled: Vec<SampledArrow> = Vec::new();
    for (index, p) in domain.grid_points(grid).enumerate() {
        let Some(v) = vectors[index] else { continue };
        let mag = v.length();
        if mag < 1e-6 || !mag.is_finite() {
            continue;
        }
        sampled.push((p, v / mag, mag, divergence[index]));
    }

    let colors = arrow_colors(&sampled, view);
    sampled
        .into_iter()
        .zip(colors)
        .map(|((position, dir, mag, divergence), color)| ArrowData {
            position,
            dir,
            mag,
            divergence,
            color,
        })
        .collect()
}

/// Colour every kept sample: through the active [`ColorMapping`] when one is
/// present, otherwise the legacy colormap with the explicit or auto range.
pub(crate) fn arrow_colors(sampled: &[SampledArrow], view: &ViewOptions) -> Vec<[u8; 3]> {
    if let Some(mapping) = &view.color_mapping {
        let samples: Vec<ColorSample> = sampled
            .iter()
            .map(|&(_, dir, magnitude, divergence)| ColorSample {
                magnitude,
                dir,
                divergence,
            })
            .collect();
        let stats = ColorStats::from_samples(&samples);
        return samples
            .iter()
            .map(|sample| mapping.sample(sample, &stats).rgb)
            .collect();
    }

    let (cmin, cmax) = view.color_range.unwrap_or_else(|| {
        let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
        for &(_, _, m, _) in sampled {
            min = min.min(m);
            max = max.max(m);
        }
        (min, max)
    });
    sampled
        .iter()
        .map(|&(_, _, mag, _)| view.colormap.colormap(mag, cmin, cmax))
        .collect()
}

/// Sample `field` over the flat local plane of `frame`: positions and
/// directions are local `(u, v, w)` values on the selected slice, and the
/// world field vector is projected onto the frame before normalising. Arrows
/// whose projection is non-finite or nearly zero (the field is purely normal
/// to the slice) are dropped, like any other degenerate sample. Colour
/// auto-ranging uses the projected magnitudes, and an active colour mapping
/// takes both its direction and component values from that same projected
/// local vector — the one actually drawn.
pub fn sample_plane_at(
    field: &FieldExpr,
    frame: &PlaneFrame,
    n: u32,
    view: &ViewOptions,
    t: f32,
) -> Vec<ArrowData> {
    let dims = UVec3::new(n, n, 1);
    let local_domain = frame.local_domain();
    let vectors = local_domain
        .grid_points(dims)
        .map(|local| {
            field
                .eval3_at(frame.to_world(local), t)
                .map(|world| frame.project(world))
        })
        .collect::<Vec<_>>();
    let divergence = sampled_divergence(
        &vectors,
        dims,
        grid_spacing(local_domain.domain_size(), dims),
    );
    let mut sampled: Vec<SampledArrow> = Vec::new();
    for (index, local) in local_domain.grid_points(dims).enumerate() {
        let Some(projected) = vectors[index] else {
            continue;
        };
        let mag = projected.length();
        if mag < 1e-6 || !mag.is_finite() {
            continue;
        }
        sampled.push((local, projected / mag, mag, divergence[index]));
    }

    let colors = arrow_colors(&sampled, view);
    sampled
        .into_iter()
        .zip(colors)
        .map(|((position, dir, mag, divergence), color)| ArrowData {
            position,
            dir,
            mag,
            divergence,
            color,
        })
        .collect()
}

pub(crate) fn grid_spacing(size: glam::Vec3, dims: UVec3) -> glam::Vec3 {
    glam::Vec3::new(
        if dims.x > 1 {
            size.x / (dims.x - 1) as f32
        } else {
            0.0
        },
        if dims.y > 1 {
            size.y / (dims.y - 1) as f32
        } else {
            0.0
        },
        if dims.z > 1 {
            size.z / (dims.z - 1) as f32
        } else {
            0.0
        },
    )
}

/// Delegate to [`sample_field_at`] at `t = 0.0`.
pub fn sample_field(
    field: &FieldExpr,
    domain: &Domain,
    grid: UVec3,
    view: &ViewOptions,
) -> Vec<ArrowData> {
    sample_field_at(field, domain, grid, view, 0.0)
}
