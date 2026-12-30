//! Tests for the whole-viewport pixel-cap downscale ruling (ported from
//! rword's raster_cap cases).

use super::capped_raster_size;

#[test]
fn under_cap_unchanged() {
    assert_eq!(capped_raster_size(100, 50, 10_000), (100, 50));
    assert_eq!(capped_raster_size(1000, 2000, 8_000_000), (1000, 2000));
    // Exactly at the cap does not count as over.
    assert_eq!(capped_raster_size(2000, 4000, 8_000_000), (2000, 4000));
}

#[test]
fn over_cap_downscales_below_cap() {
    let (w, h) = capped_raster_size(4000, 3000, 1_000_000);
    assert!(u64::from(w) * u64::from(h) <= 1_000_000, "cap holds: {w}x{h}");
    assert!(w >= 1100 && h >= 800, "aspect roughly kept: {w}x{h}");
    // Never collapse to zero, even for a pathological giant viewport.
    let (w, h) = capped_raster_size(65535, 65535, 8_000_000);
    assert!(u64::from(w) * u64::from(h) <= 8_000_000);
    assert!(w >= 1 && h >= 1);
}

#[test]
fn zero_inputs_pass_through() {
    assert_eq!(capped_raster_size(0, 10, 100), (0, 10));
    assert_eq!(capped_raster_size(10, 0, 100), (10, 0));
    // cap == 0: no positive size can satisfy it.
    assert_eq!(capped_raster_size(10, 10, 0), (0, 0));
}
