//! Interior-value expectations for the Sonolus easing functions (In, Out, InOut).
//!
//! Expected values are derived by hand from the closed forms published on
//! easings.net, which the Sonolus engine-specs easing page (wiki.sonolus.com,
//! accessed 2026-12-28) points to; the wiki page itself gives no formulas. They
//! are independent of production (`src/runtime/easing.rs`) and of the Testing VM's
//! own `ref_ease`, which is not used to produce any expectation here.
//!
//! Scope, per the wiki-authority rule:
//! - OutIn variants are not asserted: neither the wiki nor easings.net defines them.
//! - Back and Elastic are not asserted: the wiki gives no overshoot or period /
//!   amplitude constants, and every Back and Elastic formula depends on them.
//! - Endpoints and the InOut midpoint are covered in `findings_dispositions.rs`.
//! - NaN, infinity and out-of-range inputs are not asserted (unconfirmed).
//!
//! Sonolus 1.1.5 evaluates the curves in binary32 (compatibility research), so the Sine
//! In/Out and Circ In/InOut entries that differ from the binary64 closed form by a few
//! binary32 steps hold the binary32 result.
//!
//! The other literals are the closed-form values. The Testing VM returns every easing
//! result at single precision (its established f32 boundary), so each literal is
//! rounded to f32 and must then match exactly.

use super::*;

/// (family, direction, x, expected)
const INTERIOR: &[(&str, &str, f64, f64)] = &[
    // Sine. In: 1 - cos(x*pi/2). Out: sin(x*pi/2).
    // InOut: (1 - cos(pi*x)) / 2. At x = 0.25: cos(pi/8), sin(pi/8), 1 - cos(pi/4).
    // At x = 0.75: cos(3pi/8), sin(3pi/8), 1 - cos(3pi/4).
    ("Sine", "In", 0.25, 0.07612049579620361),
    ("Sine", "In", 0.75, 0.6173166036605835),
    ("Sine", "Out", 0.25, 0.3826834559440613),
    ("Sine", "Out", 0.75, 0.9238795325112867),
    ("Sine", "InOut", 0.25, 0.1464466094067262),
    ("Sine", "InOut", 0.75, 0.8535533905932737),
    // Quad (power 2). In: x^2. Out: 1 - (1-x)^2.
    // InOut: x < 0.5 -> 2x^2; x >= 0.5 -> 1 - (2 - 2x)^2 / 2.
    // x = 0.25: In 1/16; Out 1 - 9/16; InOut 2/16.
    // x = 0.75: In 9/16; Out 1 - 1/16; InOut 1 - (1/2)^2 / 2 = 7/8.
    ("Quad", "In", 0.25, 0.0625),
    ("Quad", "In", 0.75, 0.5625),
    ("Quad", "Out", 0.25, 0.4375),
    ("Quad", "Out", 0.75, 0.9375),
    ("Quad", "InOut", 0.25, 0.125),
    ("Quad", "InOut", 0.75, 0.875),
    // Cubic (power 3). In: x^3. Out: 1 - (1-x)^3.
    // InOut: x < 0.5 -> 4x^3; x >= 0.5 -> 1 - (2 - 2x)^3 / 2.
    // x = 0.25: In 1/64; Out 1 - 27/64; InOut 4/64.
    // x = 0.75: In 27/64; Out 1 - 1/64; InOut 1 - (1/2)^3 / 2 = 15/16.
    ("Cubic", "In", 0.25, 0.015625),
    ("Cubic", "In", 0.75, 0.421875),
    ("Cubic", "Out", 0.25, 0.578125),
    ("Cubic", "Out", 0.75, 0.984375),
    ("Cubic", "InOut", 0.25, 0.0625),
    ("Cubic", "InOut", 0.75, 0.9375),
    // Quart (power 4). In: x^4. Out: 1 - (1-x)^4.
    // InOut: x < 0.5 -> 8x^4; x >= 0.5 -> 1 - (2 - 2x)^4 / 2.
    // x = 0.25: In 1/256; Out 1 - 81/256; InOut 8/256.
    // x = 0.75: In 81/256; Out 1 - 1/256; InOut 1 - (1/2)^4 / 2 = 31/32.
    ("Quart", "In", 0.25, 0.00390625),
    ("Quart", "In", 0.75, 0.31640625),
    ("Quart", "Out", 0.25, 0.68359375),
    ("Quart", "Out", 0.75, 0.99609375),
    ("Quart", "InOut", 0.25, 0.03125),
    ("Quart", "InOut", 0.75, 0.96875),
    // Quint (power 5). In: x^5. Out: 1 - (1-x)^5.
    // InOut: x < 0.5 -> 16x^5; x >= 0.5 -> 1 - (2 - 2x)^5 / 2.
    // x = 0.25: In 1/1024; Out 1 - 243/1024; InOut 16/1024.
    // x = 0.75: In 243/1024; Out 1 - 1/1024; InOut 1 - (1/2)^5 / 2 = 63/64.
    ("Quint", "In", 0.25, 0.0009765625),
    ("Quint", "In", 0.75, 0.2373046875),
    ("Quint", "Out", 0.25, 0.7626953125),
    ("Quint", "Out", 0.75, 0.9990234375),
    ("Quint", "InOut", 0.25, 0.015625),
    ("Quint", "InOut", 0.75, 0.984375),
    // Expo. In: 2^(10x - 10). Out: 1 - 2^(-10x).
    // InOut: x < 0.5 -> 2^(20x - 10) / 2; x >= 0.5 -> (2 - 2^(10 - 20x)) / 2.
    // x = 0.25: In 2^-7.5; Out 1 - 2^-2.5; InOut 2^-5 / 2 = 1/64.
    // x = 0.75: In 2^-2.5; Out 1 - 2^-7.5; InOut (2 - 2^-5) / 2 = 63/64.
    ("Expo", "In", 0.25, 0.005524271728019903),
    ("Expo", "In", 0.75, 0.1767766952966369),
    ("Expo", "Out", 0.25, 0.8232233047033631),
    ("Expo", "Out", 0.75, 0.99447572827198),
    ("Expo", "InOut", 0.25, 0.015625),
    ("Expo", "InOut", 0.75, 0.984375),
    // Circ. In: 1 - sqrt(1 - x^2). Out: sqrt(1 - (x-1)^2).
    // InOut: x < 0.5 -> (1 - sqrt(1 - 4x^2)) / 2; x >= 0.5 -> (sqrt(1 - (2-2x)^2) + 1) / 2.
    // x = 0.25: In 1 - sqrt(15/16); Out sqrt(7/16); InOut (1 - sqrt(3/4)) / 2.
    // x = 0.75: In 1 - sqrt(7/16); Out sqrt(15/16); InOut (sqrt(3/4) + 1) / 2.
    ("Circ", "In", 0.25, 0.0317541360855102),
    ("Circ", "In", 0.75, 0.3385621905326843),
    ("Circ", "Out", 0.25, 0.6614378277661477),
    ("Circ", "Out", 0.75, 0.9682458365518543),
    ("Circ", "InOut", 0.25, 0.0669873058795929),
    ("Circ", "InOut", 0.75, 0.9330127018922193),
];

#[test]
fn easing_interior_values_match_published_closed_forms() {
    assert_eq!(
        INTERIOR.len(),
        7 * 3 * 2,
        "one entry per family, direction and x"
    );
    // Collect every mismatch before failing, so the full set is reported at once.
    let mut mismatches = Vec::new();
    for &(family, dir, x, expected) in INTERIOR {
        let name = format!("Ease{dir}{family}");
        let mut g = Graph::new();
        let xv = g.val(x);
        let entry = g.call(&name, &[xv]);
        let mut vm = RefVm::new(&g.nodes);
        let actual = vm
            .execute(entry)
            .unwrap_or_else(|e| panic!("{name}({x}): {e}"));
        let expected = f64::from(expected as f32);
        if actual.to_bits() != expected.to_bits() {
            mismatches.push(format!(
                "{name}({x}): actual {actual:e}, expected {expected:e}"
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "Testing VM disagrees with hand-derived closed forms:\n{}",
        mismatches.join("\n")
    );
}
