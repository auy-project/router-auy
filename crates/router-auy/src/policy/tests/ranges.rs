//! Parsing e aplicação de ranges.

use super::*;

use proptest::collection::vec as prop_vec;
use proptest::num::u8::ANY;

proptest::proptest! {
    #[test]
    fn suffix_range_is_the_tail(
        data in prop_vec(ANY, 1..64),
        suffix in 1usize..64,
    ) {
        let bytes = bytes::Bytes::from(data.clone());
        let applied = apply_range(&bytes, RangeSpec::Suffix(u64::try_from(suffix).expect("suffix"))).expect("range");
        let expected = &data[data.len().saturating_sub(suffix)..];
        proptest::prop_assert_eq!(&applied[..], expected);
    }
}

#[test]
fn range_rejects_multiple() {
    assert_eq!(parse_range("bytes=0-1,3-4", 10), Some(Err(())));
}

#[test]
fn range_applies_suffix() {
    let bytes = bytes::Bytes::from_static(b"0123456789");
    assert_eq!(
        apply_range(&bytes, RangeSpec::Suffix(3)),
        Some(bytes::Bytes::from_static(b"789"))
    );
}
