//! 整数三角与开方。
//!
//! 角度统一用「度 × 256」的 Q8 表示，正弦余弦返回 Q12；`no_std` 没有 `libm`，
//! 库本体又不允许浮点，所以全部走定点整数运算。

/// 一整圈的 Q8 角度。
const FULL_TURN_Q8: i32 = 360 * 256;
/// 直角的 Q8 角度。
const QUARTER_TURN_Q8: i32 = 90 * 256;
/// 一整圈的 Q12 弧度，`2π × 4096` 四舍五入。
const TURN_Q12_RAD: i32 = 25736;
/// 直角的 Q12 弧度，`π/2 × 4096` 四舍五入。
const QUARTER_Q12_RAD: i32 = 6434;
/// Q12 的 1.0。
const Q12_ONE: i32 = 4096;

/// 正弦：`deg_q8` 是 Q8 角度，返回值是 Q12 的 `[-4096, 4096]`。
///
/// 任意角度都能用，先折进第一象限再展开，所以误差不会随角度变大。
pub fn sin_q12(deg_q8: i32) -> i32 {
    let deg = deg_q8.rem_euclid(FULL_TURN_Q8);
    let quadrant = deg / QUARTER_TURN_Q8;
    let local = deg - quadrant * QUARTER_TURN_Q8;
    let rising = sin_first_quadrant(local);
    match quadrant {
        0 => rising,
        1 => sin_first_quadrant(QUARTER_TURN_Q8 - local),
        2 => -rising,
        _ => -sin_first_quadrant(QUARTER_TURN_Q8 - local),
    }
}

/// 余弦：参数与返回值和 [`sin_q12`] 相同。
pub fn cos_q12(deg_q8: i32) -> i32 {
    sin_q12(deg_q8.wrapping_add(QUARTER_TURN_Q8))
}

/// 第一象限的正弦：`deg_q8` 落在 `[0, 90°]`。
fn sin_first_quadrant(deg_q8: i32) -> i32 {
    // 换成 Q12 弧度后做七阶泰勒展开，截断误差在一两个 LSB 以内。
    let radians = (deg_q8 as i64) * (QUARTER_Q12_RAD as i64) / (QUARTER_TURN_Q8 as i64);
    let square = (radians * radians) >> 12;
    let mut sum = radians;
    let mut term = radians;
    term = ((term * square) >> 12) / 6;
    sum -= term;
    term = ((term * square) >> 12) / 20;
    sum += term;
    term = ((term * square) >> 12) / 42;
    sum -= term;
    sum.clamp(-Q12_ONE as i64, Q12_ONE as i64) as i32
}

/// 反正切：返回 Q8 角度，落在 `(-180°, 180°]`；两个参数都为 0 时返回 0。
pub fn atan2_q8(y: i32, x: i32) -> i32 {
    if x == 0 && y == 0 {
        return 0;
    }
    let ax = x.unsigned_abs();
    let ay = y.unsigned_abs();
    let (big, small) = if ax >= ay { (ax, ay) } else { (ay, ax) };
    let ratio = (small as u64 * Q12_ONE as u64 / big as u64) as i32;
    let mut radians = atan_first_octant(ratio);
    if ay > ax {
        radians = QUARTER_Q12_RAD - radians;
    }
    let mut deg = (radians as i64 * FULL_TURN_Q8 as i64 / TURN_Q12_RAD as i64) as i32;
    if x < 0 {
        deg = FULL_TURN_Q8 / 2 - deg;
    }
    if y < 0 {
        deg = -deg;
    }
    deg
}

/// 第一八分圆的反正切：`ratio` 是 Q12 的 `[0, 1]`，返回 Q12 弧度。
fn atan_first_octant(ratio: i32) -> i32 {
    // 中间量用 Q20，避免七阶展开里每步的截断误差叠加成半度。
    const HIGH_ONE: i64 = 1 << 20;
    let ratio = (ratio.clamp(0, Q12_ONE) as i64) << 8;
    // 半角公式把参数压到 tan(π/8) ≈ 0.414 以内，七阶之后截断误差落到 1 LSB 以下。
    let squared = ((ratio * ratio) >> 20) + HIGH_ONE;
    let root = isqrt_u64((squared as u64) << 20) as i64;
    let folded = (ratio << 20) / (HIGH_ONE + root);
    let square = (folded * folded) >> 20;
    let mut power = folded;
    let mut sum = power;
    power = (power * square) >> 20;
    sum -= power / 3;
    power = (power * square) >> 20;
    sum += power / 5;
    power = (power * square) >> 20;
    sum -= power / 7;
    ((sum * 2) >> 8) as i32
}

/// 整数开方，向下取整。
pub fn isqrt(value: u32) -> u32 {
    isqrt_u64(value as u64) as u32
}

/// 64 位版本的整数开方，向下取整。
fn isqrt_u64(value: u64) -> u64 {
    let mut rest = value;
    let mut root = 0u64;
    let mut bit = 1u64 << 62;
    while bit > rest {
        bit >>= 2;
    }
    while bit != 0 {
        if rest >= root + bit {
            rest -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Q12 与 Q8 角度的辅助换算是测试里仅有的浮点用法。
    fn deg_q8(degrees: f32) -> i32 {
        (degrees * 256.0) as i32
    }

    fn q12(value: f32) -> i32 {
        (value * 4096.0) as i32
    }

    #[test]
    fn sine_hits_the_known_angles() {
        let cases = [
            (0.0, 0.0),
            (30.0, 0.5),
            (45.0, core::f32::consts::FRAC_1_SQRT_2),
            (90.0, 1.0),
            (120.0, 0.8660),
            (180.0, 0.0),
            (270.0, -1.0),
            (-90.0, -1.0),
            (390.0, 0.5),
        ];
        for (degrees, expected) in cases {
            let got = sin_q12(deg_q8(degrees));
            let want = q12(expected);
            assert!(
                (got - want).abs() <= 8,
                "sin({degrees}) = {got}, want {want}"
            );
        }
    }

    #[test]
    fn cosine_leads_sine_by_a_quarter_turn() {
        for degrees in [-180, -33, 0, 17, 90, 179] {
            assert_eq!(
                cos_q12(deg_q8(degrees as f32)),
                sin_q12(deg_q8(degrees as f32 + 90.0))
            );
        }
        assert!((cos_q12(0) - 4096).abs() <= 8);
    }

    #[test]
    fn arc_tangent_covers_every_quadrant() {
        let cases = [
            (0, 1, 0.0),
            (1, 1, 45.0),
            (1, 0, 90.0),
            (1, -1, 135.0),
            (0, -1, 180.0),
            (-1, -1, -135.0),
            (-1, 0, -90.0),
            (1, 4, 14.036),
            (4, 1, 75.964),
        ];
        for (y, x, expected) in cases {
            let got = atan2_q8(y, x);
            let want = deg_q8(expected);
            assert!(
                (got - want).abs() <= 20,
                "atan2({y}, {x}) = {got}, want {want}"
            );
        }
        assert_eq!(atan2_q8(0, 0), 0);
    }

    #[test]
    fn integer_square_root_rounds_down() {
        assert_eq!(isqrt(0), 0);
        assert_eq!(isqrt(1), 1);
        assert_eq!(isqrt(3), 1);
        assert_eq!(isqrt(4), 2);
        assert_eq!(isqrt(99), 9);
        assert_eq!(isqrt(100), 10);
        assert_eq!(isqrt(u32::MAX), 65535);
        for value in 0..5000u32 {
            let root = isqrt(value);
            assert!(root * root <= value);
            assert!((root + 1) * (root + 1) > value);
        }
    }
}
