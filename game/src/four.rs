//! Four numbers worked on at once, for the thousands of vertices a frame moves: the tablet's processor in WebAssembly,
//! plain numbers elsewhere (tests).
use glam::{Mat4, Vec3};

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod lanes {
    use core::arch::wasm32::{
        f32x4, f32x4_add, f32x4_extract_lane, f32x4_mul, f32x4_pmax, f32x4_pmin, f32x4_splat, f32x4_sub, v128,
    };
    #[derive(Clone, Copy)]
    pub struct Four(v128);
    impl Four {
        pub fn new([a, b, c, d]: [f32; 4]) -> Self {
            Self(f32x4(a, b, c, d))
        }
        pub fn times(self, by: f32) -> Self {
            Self(f32x4_mul(self.0, f32x4_splat(by)))
        }
        pub fn plus(self, with: Self) -> Self {
            Self(f32x4_add(self.0, with.0))
        }
        pub fn less(self, with: Self) -> Self {
            Self(f32x4_sub(self.0, with.0))
        }
        pub fn within(self, low: f32, high: f32) -> Self {
            Self(f32x4_pmin(f32x4_pmax(self.0, f32x4_splat(low)), f32x4_splat(high)))
        }
        pub fn dot(self, with: Self) -> f32 {
            let [a, b, c] = Self(f32x4_mul(self.0, with.0)).three();
            a + b + c
        }
        pub fn three(self) -> [f32; 3] {
            [f32x4_extract_lane::<0>(self.0), f32x4_extract_lane::<1>(self.0), f32x4_extract_lane::<2>(self.0)]
        }
    }
}
#[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
mod lanes {
    #[derive(Clone, Copy)]
    pub struct Four([f32; 4]);
    impl Four {
        pub fn new(all: [f32; 4]) -> Self {
            Self(all)
        }
        pub fn times(self, by: f32) -> Self {
            Self(self.0.map(|x| x * by))
        }
        pub fn plus(self, with: Self) -> Self {
            Self([0, 1, 2, 3].map(|k| self.0[k] + with.0[k]))
        }
        pub fn less(self, with: Self) -> Self {
            Self([0, 1, 2, 3].map(|k| self.0[k] - with.0[k]))
        }
        pub fn within(self, low: f32, high: f32) -> Self {
            Self(self.0.map(|x| x.max(low).min(high)))
        }
        pub fn dot(self, with: Self) -> f32 {
            self.0[0] * with.0[0] + self.0[1] * with.0[1] + self.0[2] * with.0[2]
        }
        pub fn three(self) -> [f32; 3] {
            [self.0[0], self.0[1], self.0[2]]
        }
    }
}
pub use lanes::Four;
impl From<Vec3> for Four {
    fn from(v: Vec3) -> Self {
        Self::new([v.x, v.y, v.z, 0.])
    }
}
impl Four {
    pub fn unit(self) -> Self {
        let long = self.dot(self);
        self.times(if long > 0. && long.is_finite() { 1. / long.sqrt() } else { 0. })
    }
}

/// A matrix, by its columns.
#[derive(Clone, Copy)]
pub struct Columns([Four; 4]);
impl From<&Mat4> for Columns {
    fn from(m: &Mat4) -> Self {
        Self(m.to_cols_array_2d().map(Four::new))
    }
}
impl Columns {
    pub fn times(self, by: f32) -> Self {
        Self(self.0.map(|c| c.times(by)))
    }
    /// This and `by` times `m`.
    pub fn with(self, m: &Self, by: f32) -> Self {
        let [a, b, c, d] = self.0;
        let [e, f, g, h] = m.0;
        Self([a.plus(e.times(by)), b.plus(f.times(by)), c.plus(g.times(by)), d.plus(h.times(by))])
    }
    /// The rows `x`, `y` and `z` of a matrix: `turn` has the dot products with each.
    pub fn rows(x: Vec3, y: Vec3, z: Vec3) -> Self {
        Self::from(&Mat4::from_mat3(glam::Mat3::from_cols(x, y, z).transpose()))
    }
    /// Where this takes a vertex.
    pub fn carry(&self, [x, y, z]: [f32; 3]) -> Four {
        let [a, b, c, d] = self.0;
        a.times(x).plus(b.times(y)).plus(c.times(z).plus(d))
    }
    /// How this turns a direction.
    pub fn turn(&self, [x, y, z]: [f32; 3]) -> Four {
        let [a, b, c, _] = self.0;
        a.times(x).plus(b.times(y)).plus(c.times(z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    #[test]
    fn it_moves_as_matrices_do() {
        let turn = Quat::from_rotation_x(0.7) * Quat::from_rotation_y(-1.9);
        let a = Mat4::from_rotation_translation(turn, Vec3::new(1., -2., 0.5));
        let b = Mat4::from_rotation_translation(turn.inverse(), Vec3::new(-3., 0.25, 9.));
        let (at, normal) = (Vec3::new(0.3, 1.7, -0.9), Vec3::new(0.6, 0., 0.8));
        let both = Columns::from(&a).times(0.25).with(&Columns::from(&b), 0.75);
        let [p, n] = [both.carry(at.into()), both.turn(normal.into())].map(|v| Vec3::from(v.three()));
        assert!(p.distance(a.transform_point3(at) * 0.25 + b.transform_point3(at) * 0.75) < 1e-5);
        assert!(n.distance(a.transform_vector3(normal) * 0.25 + b.transform_vector3(normal) * 0.75) < 1e-5);
        let one = |v: Vec3| Vec3::from(Four::from(v).unit().three());
        assert!(one(n).distance(n.normalize()) < 1e-6 && one(Vec3::ZERO) == Vec3::ZERO);
        let dots = Columns::rows(at, n, p).turn(normal.into()).three();
        assert!(Vec3::from(dots).distance(Vec3::new(at.dot(normal), n.dot(normal), p.dot(normal))) < 1e-5);
    }
}
