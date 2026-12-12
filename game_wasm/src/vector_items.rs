// Indeks menjadi ID yang disimpan di SQLite. Pertahankan urutan katalog.
pub const VECTOR_ITEMS: [(&str, f32, f32); 4] = [
    ("A", 1.0, 2.0),
    ("B", 2.0, 4.0),
    ("C", 1.0, 1.0),
    ("D", 1.0, -1.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_preserves_saved_item_ids_and_jobsheet_vectors() {
        assert_eq!(
            VECTOR_ITEMS,
            [
                ("A", 1.0, 2.0),
                ("B", 2.0, 4.0),
                ("C", 1.0, 1.0),
                ("D", 1.0, -1.0),
            ]
        );
    }
}
