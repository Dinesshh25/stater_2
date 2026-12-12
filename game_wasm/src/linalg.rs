use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }

    pub fn scale(self, s: f32) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addition_and_subtraction_preserve_components() {
        let u = Vec2::new(2.0, 3.0);
        let v = Vec2::new(1.0, -4.0);
        let zero = Vec2::new(0.0, 0.0);
        assert_eq!(u.add(v), Vec2::new(3.0, -1.0));
        assert_eq!(u.sub(v), Vec2::new(1.0, 7.0));
        assert_eq!(u.add(zero), u);
        assert_eq!(u.sub(zero), u);
        assert_eq!(u.sub(u), zero);
    }

    #[test]
    fn scaling_handles_positive_negative_and_zero_scalars() {
        let u = Vec2::new(2.0, 3.0);
        assert_eq!(u.scale(2.0), Vec2::new(4.0, 6.0));
        assert_eq!(u.scale(-2.0), Vec2::new(-4.0, -6.0));
        assert_eq!(u.scale(0.0), Vec2::new(0.0, 0.0));
        assert_eq!(Vec2::new(0.0, 0.0).scale(3.0), Vec2::new(0.0, 0.0));
    }

    #[test]
    fn finite_check_requires_both_components_to_be_finite() {
        assert!(Vec2::new(f32::MAX, -f32::MAX).is_finite());
        assert!(Vec2::new(0.0, -0.0).is_finite());
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!Vec2::new(value, 0.0).is_finite());
            assert!(!Vec2::new(0.0, value).is_finite());
        }
    }
}
