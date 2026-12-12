use crate::linalg::Vec2;

// Batas absolut sesuai kontrak jobsheet Sprint 2.
const DETERMINANT_EPSILON: f32 = 1e-6;

/// Matriks 2×2 dengan vektor a dan b sebagai kolom.
pub fn determinant(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - b.x * a.y
}

/// Dua kolom membentang R² jika determinannya tidak mendekati nol.
pub fn spans_plane(a: Vec2, b: Vec2) -> bool {
    let det = determinant(a, b);
    det.is_finite() && det.abs() > DETERMINANT_EPSILON
}

/// Koordinat target dalam basis terurut (a, b).
/// Tolak basis singular, nilai non-finite, dan hasil di luar rentang f32.
pub fn coordinates_in_basis(a: Vec2, b: Vec2, target: Vec2) -> Option<Vec2> {
    let det = determinant(a, b);
    if !det.is_finite() || det.abs() <= DETERMINANT_EPSILON || !target.is_finite() {
        return None;
    }
    // Selesaikan Bc = target menggunakan aturan Cramer.
    let coordinates = Vec2::new(determinant(target, b) / det, determinant(a, target) / det);
    coordinates.is_finite().then_some(coordinates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn determinant_threshold_is_strict_for_both_signs() {
        let a = Vec2::new(1.0, 0.0);
        for y in [0.0, 5e-7, -5e-7, 1e-6, -1e-6] {
            let b = Vec2::new(0.0, y);
            assert_eq!(determinant(a, b), y);
            assert!(!spans_plane(a, b));
            assert_eq!(coordinates_in_basis(a, b, Vec2::new(0.0, 0.0)), None);
        }
        for y in [2e-6, -2e-6] {
            assert!(spans_plane(a, Vec2::new(0.0, y)));
        }
        let zero = Vec2::new(0.0, 0.0);
        assert!(!spans_plane(zero, a));
        assert!(!spans_plane(a, zero));
        assert!(!spans_plane(a, a));
    }

    #[test]
    fn standard_basis_preserves_target_coordinates() {
        let a = Vec2::new(1.0, 0.0);
        let b = Vec2::new(0.0, 1.0);
        for target in [Vec2::new(-2.5, 0.75), Vec2::new(0.0, 0.0)] {
            assert_eq!(coordinates_in_basis(a, b, target), Some(target));
        }
    }

    #[test]
    fn catalog_bases_reconstruct_the_bridge_target_in_both_orders() {
        use crate::vector_items::VECTOR_ITEMS;

        let target = Vec2::new(4.0, 2.0);
        let vector = |id: usize| {
            let (_, x, y) = VECTOR_ITEMS[id];
            Vec2::new(x, y)
        };
        assert_eq!(determinant(vector(0), vector(1)), 0.0);
        assert_eq!(coordinates_in_basis(vector(0), vector(1), target), None);
        assert_eq!(determinant(vector(2), vector(3)), -2.0);
        // Nilai harapan dihitung dari dua persamaan komponen, bukan dari solver.
        for (first, second, expected) in [
            (0, 2, Vec2::new(-2.0, 6.0)),
            (0, 3, Vec2::new(2.0, 2.0)),
            (1, 2, Vec2::new(-1.0, 6.0)),
            (1, 3, Vec2::new(1.0, 2.0)),
            (2, 3, Vec2::new(3.0, 1.0)),
        ] {
            for (a, b, expected) in [
                (vector(first), vector(second), expected),
                (
                    vector(second),
                    vector(first),
                    Vec2::new(expected.y, expected.x),
                ),
            ] {
                let actual = coordinates_in_basis(a, b, target).unwrap();
                assert!((actual.x - expected.x).abs() < 1e-5);
                assert!((actual.y - expected.y).abs() < 1e-5);
                let reconstructed = a.scale(actual.x).add(b.scale(actual.y));
                assert!((reconstructed.x - target.x).abs() < 1e-5);
                assert!((reconstructed.y - target.y).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn non_finite_vectors_are_rejected() {
        let a = Vec2::new(1.0, 0.0);
        let b = Vec2::new(0.0, 1.0);
        let target = Vec2::new(4.0, 2.0);
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for invalid in [Vec2::new(value, 1.0), Vec2::new(1.0, value)] {
                assert!(!spans_plane(invalid, b));
                assert!(!spans_plane(a, invalid));
                assert_eq!(coordinates_in_basis(invalid, b, target), None);
                assert_eq!(coordinates_in_basis(a, invalid, target), None);
                assert_eq!(coordinates_in_basis(a, b, invalid), None);
            }
        }
    }

    #[test]
    fn unrepresentable_determinants_and_coordinates_are_rejected() {
        let a = Vec2::new(f32::MAX, 0.0);
        let b = Vec2::new(0.0, 2.0);
        assert!(!spans_plane(a, b));
        assert_eq!(coordinates_in_basis(a, b, Vec2::new(1.0, 1.0)), None);

        // Determinan valid, tetapi koefisien kedua melampaui rentang f32.
        let a = Vec2::new(1.0, 0.0);
        let b = Vec2::new(0.0, 2e-6);
        assert!(spans_plane(a, b));
        assert_eq!(coordinates_in_basis(a, b, Vec2::new(0.0, f32::MAX)), None);
    }

    #[test]
    fn dependent_vectors_do_not_span_the_plane() {
        let a = Vec2::new(2.0, -1.0);
        let b = Vec2::new(6.0, -3.0);
        assert_eq!(determinant(a, b), 0.0);
        assert!(!spans_plane(a, b));
        assert_eq!(coordinates_in_basis(a, b, Vec2::new(5.0, 1.0)), None);
        assert!(!spans_plane(Vec2::new(1.0, 0.0), Vec2::new(1.0, 5e-7)));
    }

    #[test]
    fn coordinates_follow_the_column_order() {
        let a = Vec2::new(2.0, 1.0);
        let b = Vec2::new(3.0, 2.0);
        let target = Vec2::new(5.0, 1.0);
        assert_eq!(determinant(a, b), 1.0);
        assert!(spans_plane(a, b));
        assert_eq!(
            coordinates_in_basis(a, b, target),
            Some(Vec2::new(7.0, -3.0))
        );
        assert_eq!(
            coordinates_in_basis(b, a, target),
            Some(Vec2::new(-3.0, 7.0))
        );
        assert_eq!(
            coordinates_in_basis(
                Vec2::new(2.0, 0.0),
                Vec2::new(0.0, 4.0),
                Vec2::new(1.0, -3.0)
            ),
            Some(Vec2::new(0.5, -0.75)),
        );
    }
}
