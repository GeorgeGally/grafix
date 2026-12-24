//! Deterministic hashing and value noise shared by the CPU-side deformers,
//! effectors and procedural textures. Seeded, so a project renders the same
//! everywhere.

use bevy::math::Vec3;

pub(crate) fn hash(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb_352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846c_a68b);
    value ^= value >> 16;
    value
}

/// Uniform in 0..1.
pub(crate) fn unit(value: u32) -> f32 {
    hash(value) as f32 / u32::MAX as f32
}

fn lattice(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    unit(
        (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f)
            ^ seed.wrapping_mul(0x9e37_79b9),
    )
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smooth 3D value noise in 0..1.
pub(crate) fn value_noise(p: Vec3, seed: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let u = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (cell.x as i32, cell.y as i32, cell.z as i32);
    let c = |dx: i32, dy: i32, dz: i32| lattice(x + dx, y + dy, z + dz, seed);
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), u.x);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), u.x);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), u.x);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), u.x);
    lerp(lerp(x00, x10, u.y), lerp(x01, x11, u.y), u.z)
}

/// Three decorrelated noise channels in -1..1: a smooth vector field.
pub(crate) fn noise_vector(p: Vec3, seed: u32) -> Vec3 {
    Vec3::new(
        value_noise(p, seed),
        value_noise(p + Vec3::new(31.4, 17.1, 5.9), seed),
        value_noise(p + Vec3::new(-11.7, 43.3, 23.6), seed),
    ) * 2.0
        - Vec3::ONE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_bounded_smooth_and_seeded() {
        let mut previous = value_noise(Vec3::ZERO, 7);
        for i in 1..400 {
            let p = Vec3::new(i as f32 * 0.01, 0.3, -0.2);
            let n = value_noise(p, 7);
            assert!((0.0..=1.0).contains(&n));
            // Continuous: a 0.01 step never jumps.
            assert!((n - previous).abs() < 0.05);
            previous = n;
        }
        let p = Vec3::new(1.37, -2.2, 0.4);
        assert_eq!(value_noise(p, 3), value_noise(p, 3));
        assert_ne!(value_noise(p, 3), value_noise(p, 4));
    }
}
