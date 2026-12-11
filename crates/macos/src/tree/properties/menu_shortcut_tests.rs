use super::*;

#[test]
fn known_modifiers_accepts_only_the_four_documented_bits() {
    for mask in 0..16 {
        assert_eq!(known_modifiers(mask), Some(mask as u32));
    }
    assert_eq!(known_modifiers(1 << 4), None);
    assert_eq!(known_modifiers(-1), None);
}
