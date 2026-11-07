// Arithmetic, formatting and the tests of `Vec4` (split from vec4.rs).

use super::vec4::{Vec4, vec4};
use core::fmt;
use core::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

impl Neg for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn neg(self) -> Self {
        vec4(-self.x, -self.y, -self.z, -self.w)
    }
}

impl AddAssign for Vec4 {
    #[inline(always)]
    fn add_assign(&mut self, rhs: Self) {
        *self = Self { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z, w: self.w + rhs.w };
    }
}

impl SubAssign for Vec4 {
    #[inline(always)]
    fn sub_assign(&mut self, rhs: Self) {
        *self = Self { x: self.x - rhs.x, y: self.y - rhs.y, z: self.z - rhs.z, w: self.w - rhs.w };
    }
}

impl Add for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn add(self, rhs: Self) -> Self {
        Self { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z, w: self.w + rhs.w }
    }
}

impl Add<Vec4> for &Vec4 {
    type Output = Vec4;

    #[inline(always)]
    fn add(self, rhs: Vec4) -> Vec4 {
        Vec4 { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z, w: self.w + rhs.w }
    }
}

impl Add<&Vec4> for Vec4 {
    type Output = Vec4;

    #[inline(always)]
    fn add(self, rhs: &Vec4) -> Vec4 {
        Vec4 { x: self.x + rhs.x, y: self.y + rhs.y, z: self.z + rhs.z, w: self.w + rhs.w }
    }
}

impl Sub for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn sub(self, rhs: Self) -> Self {
        Self { x: self.x - rhs.x, y: self.y - rhs.y, z: self.z - rhs.z, w: self.w - rhs.w }
    }
}

/// Element-wise multiplication
impl Mul<Self> for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn mul(self, vec: Self) -> Self {
        Self { x: self.x * vec.x, y: self.y * vec.y, z: self.z * vec.z, w: self.w * vec.w }
    }
}

/// Element-wise division
impl Div<Self> for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn div(self, rhs: Self) -> Self {
        Self { x: self.x / rhs.x, y: self.y / rhs.y, z: self.z / rhs.z, w: self.w / rhs.w }
    }
}

impl MulAssign<f32> for Vec4 {
    #[inline(always)]
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
        self.z *= rhs;
        self.w *= rhs;
    }
}

impl DivAssign<f32> for Vec4 {
    #[inline(always)]
    fn div_assign(&mut self, rhs: f32) {
        self.x /= rhs;
        self.y /= rhs;
        self.z /= rhs;
        self.w /= rhs;
    }
}

impl Mul<f32> for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn mul(self, factor: f32) -> Self {
        Self { x: self.x * factor, y: self.y * factor, z: self.z * factor, w: self.w * factor }
    }
}

impl Mul<f32> for &Vec4 {
    type Output = Vec4;

    #[inline(always)]
    fn mul(self, factor: f32) -> Vec4 {
        Vec4 { x: self.x * factor, y: self.y * factor, z: self.z * factor, w: self.w * factor }
    }
}

impl Add<f32> for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn add(self, factor: f32) -> Self {
        Self { x: self.x + factor, y: self.y + factor, z: self.z + factor, w: self.w + factor }
    }
}

impl Add<f32> for &Vec4 {
    type Output = Vec4;

    #[inline(always)]
    fn add(self, factor: f32) -> Vec4 {
        Vec4 { x: self.x + factor, y: self.y + factor, z: self.z + factor, w: self.w + factor }
    }
}

impl Mul<Vec4> for f32 {
    type Output = Vec4;

    #[inline(always)]
    fn mul(self, vec: Vec4) -> Vec4 {
        Vec4 { x: self * vec.x, y: self * vec.y, z: self * vec.z, w: self * vec.w }
    }
}

impl Div<f32> for Vec4 {
    type Output = Self;

    #[inline(always)]
    fn div(self, factor: f32) -> Self {
        Self { x: self.x / factor, y: self.y / factor, z: self.z / factor, w: self.w / factor }
    }
}

impl fmt::Debug for Vec4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(precision) = f.precision() {
            write!(f, "[{1:.0$} {2:.0$} {3:.0$} {4:.0$}]", precision, self.x, self.y, self.z, self.w)
        } else {
            write!(f, "[{:.1} {:.1} {:.1} {:.1}]", self.x, self.y, self.z, self.w)
        }
    }
}

impl fmt::Display for Vec4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        self.x.fmt(f)?;
        f.write_str(" ")?;
        self.y.fmt(f)?;
        f.write_str(" ")?;
        self.z.fmt(f)?;
        f.write_str(" ")?;
        self.w.fmt(f)?;
        f.write_str("]")?;
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    macro_rules! almost_eq {
        ($left: expr, $right: expr) => {
            let left = $left;
            let right = $right;
            assert!((left - right).abs() < 1e-6, "{} != {}", left, right);
        };
    }

    #[test]
    fn test_vec4() {
        let mut assignment = vec4(1.0, 2.0, 3.0, 4.0);
        assignment += vec4(3.0, 4.0, 5.0, 6.0);
        assert_eq!(assignment, vec4(4.0, 6.0, 8.0, 10.0));

        let mut assignment = vec4(4.0, 6.0, 8.0, 10.0);
        assignment -= vec4(1.0, 2.0, 3.0, 4.0);
        assert_eq!(assignment, vec4(3.0, 4.0, 5.0, 6.0));

        let mut assignment = vec4(1.0, 2.0, 3.0, 4.0);
        assignment *= 2.0;
        assert_eq!(assignment, vec4(2.0, 4.0, 6.0, 8.0));

        let mut assignment = vec4(2.0, 4.0, 6.0, 8.0);
        assignment /= 2.0;
        assert_eq!(assignment, vec4(1.0, 2.0, 3.0, 4.0));
    }

    #[test]
    fn test_vec4_normalized() {
        fn generate_spiral(n: usize, start: Vec4, end: Vec4) -> impl Iterator<Item = Vec4> {
            let angle_step = 2.0 * core::f32::consts::PI / n as f32;
            let radius_step = (end.length() - start.length()) / n as f32;

            (0..n).map(move |i| {
                let angle = i as f32 * angle_step;
                let radius = start.length() + i as f32 * radius_step;
                let x = radius * angle.cos();
                let y = radius * angle.sin();
                vec4(x, y, x, y)
            })
        }

        for v in generate_spiral(40, Vec4::splat(0.1), Vec4::splat(2.0)) {
            let vn = v.normalized();
            almost_eq!(vn.length(), 1.0);
            assert!(vn.is_normalized());
        }
    }
}
