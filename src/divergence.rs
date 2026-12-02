//! Finite-difference divergence over a sampled regular vector lattice.

use glam::{UVec3, Vec3};

/// Estimate divergence at each lattice point without evaluating the field.
/// Missing centers and stencils without a usable neighbor on every active axis
/// remain unavailable.
pub(crate) fn sampled_divergence(
    values: &[Option<Vec3>],
    dims: UVec3,
    spacing: Vec3,
) -> Vec<Option<f32>> {
    let expected_len = dims.x as usize * dims.y as usize * dims.z as usize;
    if values.len() != expected_len || dims.min_element() == 0 {
        return vec![None; values.len()];
    }

    let mut result = vec![None; values.len()];
    for z in 0..dims.z {
        for y in 0..dims.y {
            for x in 0..dims.x {
                let center_index = lattice_index(x, y, z, dims);
                let Some(center) = values[center_index] else {
                    continue;
                };
                let mut divergence = 0.0;
                let mut valid = true;
                let two_dimensional = dims.z == 1;
                for (axis, coordinate, count, component, step, active) in [
                    (0, x, dims.x, center.x, spacing.x, true),
                    (1, y, dims.y, center.y, spacing.y, true),
                    (2, z, dims.z, center.z, spacing.z, !two_dimensional),
                ] {
                    if !active {
                        continue;
                    }
                    if count == 1 {
                        valid = false;
                        break;
                    }
                    if !step.is_finite() || step == 0.0 {
                        valid = false;
                        break;
                    }
                    let mut lower = [x, y, z];
                    let mut upper = [x, y, z];
                    let low_value = if coordinate > 0 {
                        lower[axis] -= 1;
                        values[lattice_index(lower[0], lower[1], lower[2], dims)]
                    } else {
                        None
                    };
                    let high_value = if coordinate + 1 < count {
                        upper[axis] += 1;
                        values[lattice_index(upper[0], upper[1], upper[2], dims)]
                    } else {
                        None
                    };
                    let derivative = match (low_value, high_value) {
                        (Some(low), Some(high)) => {
                            (component_of(high, axis) - component_of(low, axis)) / (2.0 * step)
                        }
                        (Some(low), None) => (component - component_of(low, axis)) / step,
                        (None, Some(high)) => (component_of(high, axis) - component) / step,
                        (None, None) => {
                            valid = false;
                            break;
                        }
                    };
                    divergence += derivative;
                }
                if valid && divergence.is_finite() {
                    result[center_index] = Some(divergence);
                }
            }
        }
    }
    result
}

fn lattice_index(x: u32, y: u32, z: u32, dims: UVec3) -> usize {
    x as usize + dims.x as usize * (y as usize + dims.y as usize * z as usize)
}

fn component_of(value: Vec3, axis: usize) -> f32 {
    value[axis]
}
