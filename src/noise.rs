//! Small deterministic value-noise implementation.
//!
//! The game deliberately has no external noise dependency: value noise with a
//! quintic fade and fBm is plenty for stylised terrain and keeps world
//! generation reproducible on every platform.

/// Deterministic 32-bit hash used by the noise lattice and decorations.
#[inline]
pub fn hash_u32(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    let mut h = seed ^ 0x9E37_79B9;
    h = h.wrapping_add((x as u32).wrapping_mul(0x85EB_CA6B));
    h = h.wrapping_add((y as u32).wrapping_mul(0xC2B2_AE35));
    h = h.wrapping_add((z as u32).wrapping_mul(0x27D4_EB2F));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}

/// A hash in `[0, 1)` for procedural placement decisions.
#[inline]
pub fn hash01(seed: u32, x: i32, y: i32, z: i32) -> f32 {
    hash_u32(seed, x, y, z) as f32 / (u32::MAX as f32 + 1.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Noise {
    seed: u32,
}

impl Noise {
    pub const fn new(seed: u32) -> Self {
        Self { seed }
    }

    #[inline]
    fn lattice(&self, x: i32, y: i32, z: i32) -> f32 {
        // Map the hash into [-1, 1].
        hash_u32(self.seed, x, y, z) as f32 * (2.0 / u32::MAX as f32) - 1.0
    }

    #[inline]
    fn fade(t: f32) -> f32 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    #[inline]
    fn lerp(a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }

    /// 2D value noise in roughly `[-1, 1]`.
    pub fn value2(&self, x: f32, z: f32) -> f32 {
        let ix = x.floor();
        let iz = z.floor();
        let fx = x - ix;
        let fz = z - iz;
        let u = Self::fade(fx);
        let v = Self::fade(fz);
        let ix = ix as i32;
        let iz = iz as i32;

        let a = self.lattice(ix, 0, iz);
        let b = self.lattice(ix + 1, 0, iz);
        let c = self.lattice(ix, 0, iz + 1);
        let d = self.lattice(ix + 1, 0, iz + 1);
        Self::lerp(Self::lerp(a, b, u), Self::lerp(c, d, u), v)
    }

    /// 3D value noise in roughly `[-1, 1]`.
    pub fn value3(&self, x: f32, y: f32, z: f32) -> f32 {
        let ix = x.floor();
        let iy = y.floor();
        let iz = z.floor();
        let u = Self::fade(x - ix);
        let v = Self::fade(y - iy);
        let w = Self::fade(z - iz);
        let ix = ix as i32;
        let iy = iy as i32;
        let iz = iz as i32;

        let c000 = self.lattice(ix, iy, iz);
        let c100 = self.lattice(ix + 1, iy, iz);
        let c010 = self.lattice(ix, iy + 1, iz);
        let c110 = self.lattice(ix + 1, iy + 1, iz);
        let c001 = self.lattice(ix, iy, iz + 1);
        let c101 = self.lattice(ix + 1, iy, iz + 1);
        let c011 = self.lattice(ix, iy + 1, iz + 1);
        let c111 = self.lattice(ix + 1, iy + 1, iz + 1);

        let x00 = Self::lerp(c000, c100, u);
        let x10 = Self::lerp(c010, c110, u);
        let x01 = Self::lerp(c001, c101, u);
        let x11 = Self::lerp(c011, c111, u);
        let y0 = Self::lerp(x00, x10, v);
        let y1 = Self::lerp(x01, x11, v);
        Self::lerp(y0, y1, w)
    }

    /// Fractal 2D noise. Rotates each octave slightly to hide lattice axes.
    pub fn fbm2(&self, x: f32, z: f32, octaves: u32) -> f32 {
        const ROT_C: f32 = 0.8;
        const ROT_S: f32 = 0.6;
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut sum = 0.0;
        let mut normalizer = 0.0;
        let mut ox = 0.0;
        let mut oz = 0.0;

        for octave in 0..octaves {
            // Rotate and translate each octave so octave lattices do not align.
            let rx = x * ROT_C - z * ROT_S + ox;
            let rz = x * ROT_S + z * ROT_C + oz;
            sum += self.value2(rx * frequency, rz * frequency) * amplitude;
            normalizer += amplitude;
            amplitude *= 0.5;
            frequency *= 2.0;
            ox += 37.1;
            oz -= 17.7;
            let _ = octave;
        }

        if normalizer > 0.0 {
            sum / normalizer
        } else {
            0.0
        }
    }

    /// Fractal 3D noise, used for caves and rock pockets.
    pub fn fbm3(&self, x: f32, y: f32, z: f32, octaves: u32) -> f32 {
        let mut amplitude = 1.0;
        let mut frequency = 1.0;
        let mut sum = 0.0;
        let mut normalizer = 0.0;
        let mut ox = 0.0;
        let mut oy = 0.0;
        let mut oz = 0.0;

        for octave in 0..octaves {
            let rx = x * 0.86 - z * 0.51 + ox;
            let rz = x * 0.51 + z * 0.86 + oz;
            sum += self.value3(rx * frequency, y * frequency + oy, rz * frequency) * amplitude;
            normalizer += amplitude;
            amplitude *= 0.5;
            frequency *= 2.0;
            ox += 19.3;
            oy -= 11.9;
            oz += 7.7;
            let _ = octave;
        }

        if normalizer > 0.0 {
            sum / normalizer
        } else {
            0.0
        }
    }
}

/// Smooth Hermite interpolation between two edges.
#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < f32::EPSILON {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let noise = Noise::new(0xABCD_1234);
        for x in -20..20 {
            for z in -20..20 {
                let a = noise.fbm2(x as f32 * 0.13, z as f32 * 0.13, 4);
                let b = noise.fbm2(x as f32 * 0.13, z as f32 * 0.13, 4);
                assert_eq!(a, b);
                assert!((-1.0..=1.0).contains(&a), "fbm out of range: {a}");
            }
        }
    }

    #[test]
    fn different_seeds_produce_different_worlds() {
        let a = Noise::new(1);
        let b = Noise::new(2);
        let mut differences = 0;
        for x in 0..16 {
            for z in 0..16 {
                if (a.value2(x as f32 * 0.5, z as f32 * 0.5)
                    - b.value2(x as f32 * 0.5, z as f32 * 0.5))
                .abs()
                    > 1e-5
                {
                    differences += 1;
                }
            }
        }
        assert!(differences > 200, "seeds should decorrelate: {differences}");
    }

    #[test]
    fn smoothstep_endpoints_are_exact() {
        assert_eq!(smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 0.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 1.0), 1.0);
        assert_eq!(smoothstep(0.0, 1.0, 2.0), 1.0);
    }
}
