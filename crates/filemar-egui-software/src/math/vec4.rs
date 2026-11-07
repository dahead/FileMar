// This exists just to avoid bringing in glam or similar since egui doesn't.
// Might be able to use ecolor::rgba::Rgba with some additions.
// Based on emath Vec2

#[repr(C, align(16))]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// `vec4(x, y, z, w) == Vec4::new(x, y, z, w)`
#[inline(always)]
pub const fn vec4(x: f32, y: f32, z: f32, w: f32) -> Vec4 {
    Vec4 { x, y, z, w }
}

// ----------------------------------------------------------------------------
// Compatibility and convenience conversions to and from [f32; 4]:

impl From<[f32; 4]> for Vec4 {
    #[inline(always)]
    fn from(v: [f32; 4]) -> Self {
        Self { x: v[0], y: v[1], z: v[2], w: v[3] }
    }
}

impl From<&[f32; 4]> for Vec4 {
    #[inline(always)]
    fn from(v: &[f32; 4]) -> Self {
        Self { x: v[0], y: v[1], z: v[2], w: v[3] }
    }
}

impl From<Vec4> for [f32; 4] {
    #[inline(always)]
    fn from(v: Vec4) -> Self {
        [v.x, v.y, v.z, v.w]
    }
}

impl From<&Vec4> for [f32; 4] {
    #[inline(always)]
    fn from(v: &Vec4) -> Self {
        [v.x, v.y, v.z, v.w]
    }
}

// ----------------------------------------------------------------------------
// Compatibility and convenience conversions to and from (f32, f32, f32, f32):

impl From<(f32, f32, f32, f32)> for Vec4 {
    #[inline(always)]
    fn from(v: (f32, f32, f32, f32)) -> Self {
        Self { x: v.0, y: v.1, z: v.2, w: v.3 }
    }
}

impl From<&(f32, f32, f32, f32)> for Vec4 {
    #[inline(always)]
    fn from(v: &(f32, f32, f32, f32)) -> Self {
        Self { x: v.0, y: v.1, z: v.2, w: v.3 }
    }
}

impl From<Vec4> for (f32, f32, f32, f32) {
    #[inline(always)]
    fn from(v: Vec4) -> Self {
        (v.x, v.y, v.z, v.w)
    }
}

impl From<&Vec4> for (f32, f32, f32, f32) {
    #[inline(always)]
    fn from(v: &Vec4) -> Self {
        (v.x, v.y, v.z, v.w)
    }
}

// ----------------------------------------------------------------------------

impl Vec4 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };
    pub const ONE: Self = Self { x: 1.0, y: 1.0, z: 1.0, w: 1.0 };
    pub const INFINITY: Self = Self::splat(f32::INFINITY);
    pub const NAN: Self = Self::splat(f32::NAN);

    #[inline(always)]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    /// Set `x`, `y`, `z`, `w` to the same value.
    #[inline(always)]
    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v, z: v, w: v }
    }

    /// Safe normalize: returns zero if input is zero.
    #[must_use]
    #[inline(always)]
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len <= 0.0 { self } else { self / len }
    }

    /// Checks if `self` has length `1.0` up to a precision of `1e-6`.
    #[inline(always)]
    pub fn is_normalized(self) -> bool {
        (self.length_sq() - 1.0).abs() < 2e-6
    }

    #[inline(always)]
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }

    #[inline(always)]
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w
    }

    #[must_use]
    #[inline(always)]
    pub fn floor(self) -> Self {
        vec4(self.x.floor(), self.y.floor(), self.z.floor(), self.w.floor())
    }

    #[must_use]
    #[inline(always)]
    pub fn round(self) -> Self {
        vec4(self.x.round(), self.y.round(), self.z.round(), self.w.round())
    }

    #[must_use]
    #[inline(always)]
    pub fn ceil(self) -> Self {
        vec4(self.x.ceil(), self.y.ceil(), self.z.ceil(), self.w.ceil())
    }

    #[must_use]
    #[inline]
    pub fn abs(self) -> Self {
        vec4(self.x.abs(), self.y.abs(), self.z.abs(), self.w.abs())
    }

    /// True if all members are also finite.
    #[inline(always)]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }

    /// True if any member is NaN.
    #[inline(always)]
    pub fn any_nan(self) -> bool {
        self.x.is_nan() || self.y.is_nan() || self.z.is_nan() || self.w.is_nan()
    }

    #[must_use]
    #[inline]
    pub fn min(self, other: Self) -> Self {
        vec4(self.x.min(other.x), self.y.min(other.y), self.z.min(other.z), self.w.min(other.w))
    }

    #[must_use]
    #[inline]
    pub fn max(self, other: Self) -> Self {
        vec4(self.x.max(other.x), self.y.max(other.y), self.z.max(other.z), self.w.max(other.w))
    }

    /// The dot-product of two vectors.
    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    /// Returns the minimum of all elements.
    #[must_use]
    #[inline(always)]
    pub fn min_elem(self) -> f32 {
        self.x.min(self.y).min(self.z).min(self.w)
    }

    /// Returns the maximum of all elements.
    #[inline(always)]
    #[must_use]
    pub fn max_elem(self) -> f32 {
        self.x.max(self.y).max(self.z).max(self.w)
    }

    #[must_use]
    #[inline]
    pub fn clamp(self, min: Self, max: Self) -> Self {
        Self {
            x: self.x.clamp(min.x, max.x),
            y: self.y.clamp(min.y, max.y),
            z: self.z.clamp(min.z, max.z),
            w: self.w.clamp(min.w, max.w),
        }
    }
}

impl core::ops::Index<usize> for Vec4 {
    type Output = f32;

    #[inline(always)]
    fn index(&self, index: usize) -> &f32 {
        match index {
            0 => &self.x,
            1 => &self.y,
            2 => &self.z,
            3 => &self.w,
            _ => panic!("Vec4 index out of bounds: {index}"),
        }
    }
}

impl core::ops::IndexMut<usize> for Vec4 {
    #[inline(always)]
    fn index_mut(&mut self, index: usize) -> &mut f32 {
        match index {
            0 => &mut self.x,
            1 => &mut self.y,
            2 => &mut self.z,
            3 => &mut self.w,
            _ => panic!("Vec4 index out of bounds: {index}"),
        }
    }
}

impl Eq for Vec4 {}
