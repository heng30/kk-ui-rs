//! 翻页数字：卡片几何、翻页过程与「字符数变了直接跳」。
//!
//! 字体是测试自带的假字模：两个字形的墨迹都占第 4..13 行（和真字库里的数字一样偏下），
//! `0` 的实心块在上半、`1` 的实心块在下半，第 7 列在两半都点一个标记点。
//! 这样既能断言翻页落在哪一半，也能断言分割线切在墨迹的腰上。

use std::sync::Mutex;

use kk_ui::{FLIP_MS, Flip, FlipStyle, Frame, Glyphs, set_font};

/// `0`：upper block on rows 4..8, marker column on rows 9..13。
static BITMAPS: [u8; 64] = [
    0x00, 0x00, 0x00, 0x00, //
    0x00, 0x00, 0x00, 0x00, //
    0xFF, 0x00, 0xFF, 0x00, //
    0xFF, 0x00, 0xFF, 0x00, //
    0xFF, 0x00, 0x01, 0x00, //
    0x01, 0x00, 0x01, 0x00, //
    0x01, 0x00, 0x01, 0x00, //
    0x00, 0x00, 0x00, 0x00, //
    0x00, 0x00, 0x00, 0x00, //
    0x00, 0x00, 0x00, 0x00, //
    0x01, 0x00, 0x01, 0x00, //
    0x01, 0x00, 0x01, 0x00, //
    0x01, 0x00, 0xFF, 0x00, //
    0xFF, 0x00, 0xFF, 0x00, //
    0xFF, 0x00, 0xFF, 0x00, //
    0x00, 0x00, 0x00, 0x00, //
];
/// 两个字形都是 8 px 宽。
static WIDTHS: [u8; 2] = [8, 8];
/// 码点 `0`、`1`，u16 小端升序。
static CODEPOINTS: [u8; 4] = [0x30, 0x00, 0x31, 0x00];
/// 假字库。
static GLYPHS: Glyphs = Glyphs {
    bitmaps: &BITMAPS,
    widths: &WIDTHS,
    codepoints: &CODEPOINTS,
};
/// 全局字体是进程级静态值，用例必须串行。
static LOCK: Mutex<()> = Mutex::new(());

/// 画布尺寸。
const WIDTH: i16 = 64;
const HEIGHT: i16 = 48;
/// 放大倍数。
const SCALE: u8 = 2;
/// 卡片高度里的上下内边距（像素）。
const PAD: i16 = 4;
/// 卡片宽度（像素）：字模 8 px × 2 倍 + 两侧内边距 + 额外 2 px。
const CARD_W: i16 = (8 + 2 * 2) * 2 + 2;
/// 字模左边在卡片内的偏移（像素）。
const INNER_X: i16 = (CARD_W - 8 * 2) / 2;
/// 分割线的上边（`y = 0`、`scale = 2` 时）。
const SEAM_Y: i16 = PAD + 8 * 2;
/// 下半页的第一行。
const BOTTOM_Y: i16 = SEAM_Y + 2;
/// 墨迹的上下边（`y = 0`、`scale = 2` 时）。
const INK_TOP: i16 = 10;
const INK_BOTTOM: i16 = 31;

/// 第 `col` 列、第 `row` 行在画布上的坐标。
const fn at(col: i16, row: i16) -> (i16, i16) {
    (INNER_X + col * 2, row)
}

/// 画一帧并返回帧缓冲。
fn render(flip: &Flip, now: u32) -> Frame<'static> {
    let buffer: &'static mut [u8] =
        Box::leak(vec![0u8; Frame::buffer_len(WIDTH, HEIGHT)].into_boxed_slice());
    let mut frame = Frame::new(buffer, WIDTH, HEIGHT);
    flip.draw(&mut frame, 0, 0, SCALE, now);
    frame
}

/// 面板底色（`true`）还是被字模抠掉（`false`）。
fn lit(frame: &Frame<'_>, col: i16, row: i16) -> bool {
    let (x, y) = at(col, row);
    frame.pixel(x, y)
}

#[test]
fn the_seam_cuts_the_digits_waist() {
    let _guard = LOCK.lock().unwrap();
    set_font(&GLYPHS);

    let mut flip = Flip::EMPTY;
    flip.reset("1", 0);
    assert_eq!(flip.width(SCALE), CARD_W);
    assert_eq!(flip.height(SCALE), 2 * PAD + 8 * 2 * 2 + 2);

    let frame = render(&flip, 0);
    // 墨迹上下留白相等：字形的竖直中线就是卡片中线，分割线压在腰上。
    assert!(lit(&frame, 7, INK_TOP - 1), "blank line above the ink");
    assert!(!lit(&frame, 7, INK_TOP), "the ink starts right below it");
    assert!(!lit(&frame, 1, INK_BOTTOM), "and ends just above the seam");
    assert!(lit(&frame, 1, INK_BOTTOM + 2), "blank line below the ink");
    assert!(!lit(&frame, 1, SEAM_Y), "the seam is cut out");
    // 下半页的实心块与上半页的标记列各自落在自己那半边。
    assert!(!lit(&frame, 1, BOTTOM_Y + 2), "the bottom block is filled");
    assert!(!lit(&frame, 7, INK_TOP), "the marker column is filled");
    assert!(lit(&frame, 7, BOTTOM_Y + 12), "below the ink stays bare");
}

#[test]
fn a_flip_starts_on_the_old_digit_and_ends_on_the_new_one() {
    let _guard = LOCK.lock().unwrap();
    set_font(&GLYPHS);

    let mut flip = Flip::EMPTY;
    flip.reset("0", 0);
    flip.set("1", 1000);
    assert!(flip.busy(1000));
    assert!(!flip.busy(1000 + FLIP_MS));

    // 起翻：旧字完整盖着，下半页只有旧字的标记列。
    let start = render(&flip, 1000);
    assert!(!lit(&start, 1, INK_TOP), "the old top block still covers");
    assert!(!lit(&start, 7, BOTTOM_Y + 4), "the old marker column stays");
    assert!(lit(&start, 1, BOTTOM_Y + 4), "the old bottom block is bare");

    // 翻过半：上半页露出新字（只有标记列），下半页还是旧字。
    let half = render(&flip, 1000 + FLIP_MS / 2);
    assert!(lit(&half, 1, INK_TOP), "the new top block is blank");
    assert!(!lit(&half, 7, INK_TOP), "the new marker column is revealed");
    assert!(
        lit(&half, 1, BOTTOM_Y + 4),
        "the old bottom block is still bare"
    );
    assert!(!lit(&half, 7, BOTTOM_Y + 4), "the old marker column stays");

    // 四分之三：翻板背面盖住下半页的上半截。
    let closing = render(&flip, 1000 + FLIP_MS * 3 / 4);
    assert!(lit(&closing, 1, INK_TOP), "the new top half is settled");
    assert!(!lit(&closing, 1, BOTTOM_Y + 1), "the flap is landing");
    assert!(
        lit(&closing, 1, BOTTOM_Y + 12),
        "the last rows are not covered"
    );

    let end = render(&flip, 1000 + FLIP_MS);
    assert!(lit(&end, 1, INK_TOP), "the new top block is blank");
    assert!(
        !lit(&end, 1, BOTTOM_Y + 2),
        "the new bottom block is filled"
    );
    assert!(lit(&end, 1, INK_BOTTOM + 2), "below the new ink stays bare");
}

#[test]
fn a_different_length_jumps_instead_of_flipping() {
    let _guard = LOCK.lock().unwrap();
    set_font(&GLYPHS);

    let mut flip = Flip::EMPTY;
    flip.reset("0", 0);
    flip.set("01", 0);
    assert!(!flip.busy(0), "length changes must not animate");
    assert_eq!(flip.width(SCALE), 2 * CARD_W + 2 * 2);
}

#[test]
fn a_custom_style_sets_the_card_metrics() {
    let _guard = LOCK.lock().unwrap();
    set_font(&GLYPHS);

    let mut flip = Flip::with_style(FlipStyle {
        pad: 1,
        gap: 1,
        extra: 0,
        radius: 0,
    });
    flip.reset("1", 0);
    assert_eq!(flip.height(SCALE), (16 + 2) * 2 + 2);
    assert_eq!(flip.width(SCALE), (8 + 2) * 2);
    flip.reset("11", 0);
    assert_eq!(flip.width(SCALE), 2 * (8 + 2) * 2 + 2);

    // 默认值就是原来的外观。
    let mut plain = Flip::EMPTY;
    plain.reset("1", 0);
    assert_eq!(plain.height(SCALE), 42);
    assert_eq!(plain.width(SCALE), 26);
}
