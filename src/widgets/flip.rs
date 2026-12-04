//! 翻页数字：每位一张上下两半的翻页牌，换数字时上半页向下折到下半页。
//!
//! 卡片是实心的（亮底暗字），会盖住底下的内容。翻转位置每次按时间现算，
//! 掉帧也不会越翻越偏；字模按 `scale` 整数倍放大，一屏放几位由调用方决定。

use crate::font::{GLYPH_LEN, GLYPH_SIZE, char_width, current};
use crate::gfx::{DrawMode, Frame};
use crate::ui::{Curve, curve_q12};
use core::ops::Range;

/// 最多同时显示的字符数。
pub const FLIP_MAX: usize = 8;
/// 一位翻完的时长（毫秒）。
pub const FLIP_MS: u32 = 320;
/// 翻转过半的进度：上半页折完、下半页开始展开，Q12。
const HALF: i32 = 2048;
/// 分割线最多偏离字模中线的行数：墨迹再偏也只让上半页少到 6 行。
const MAX_SPLIT: i16 = 2;

/// 翻页牌的尺寸与圆角。
#[derive(Clone, Copy)]
pub struct FlipStyle {
    /// 卡片内边距（未缩放像素），同时决定上下留白。
    pub pad: i16,
    /// 相邻卡片之间的空隙（未缩放像素）。
    pub gap: i16,
    /// 每张卡片在字模两侧之外额外补的宽度（像素，不随放大倍数）。
    pub extra: i16,
    /// 卡片圆角半径（未缩放像素），0 为直角。
    pub radius: u8,
}

impl FlipStyle {
    /// 默认外观。
    pub const DEFAULT: Self = Self {
        pad: 2,
        gap: 2,
        extra: 2,
        radius: 1,
    };
}

/// 一格翻页牌的状态。
#[derive(Clone, Copy)]
struct Cell {
    /// 翻之前的字符。
    from: char,
    /// 翻之后的字符。
    to: char,
    /// 开始翻的时刻，毫秒。
    started: u32,
}

impl Cell {
    /// 空位：内容一致，不参与动画。
    const IDLE: Self = Self {
        from: '\0',
        to: '\0',
        started: 0,
    };

    /// 是否还在翻。
    fn busy(&self, now: u32) -> bool {
        self.from != self.to && now.wrapping_sub(self.started) < FLIP_MS
    }

    /// 翻转进度，Q12；翻完后固定为 4096。
    fn progress(&self, now: u32) -> u16 {
        curve_q12(Curve::InOut, now.wrapping_sub(self.started), FLIP_MS)
    }
}

/// 一行会翻页的数字。
#[derive(Clone, Copy)]
pub struct Flip {
    /// 各位的状态。
    cells: [Cell; FLIP_MAX],
    /// 有效字符数。
    len: u8,
    /// 卡片尺寸与圆角，可直接改字段。
    pub style: FlipStyle,
}

impl Flip {
    /// 空状态。
    pub const EMPTY: Self = Self {
        cells: [Cell::IDLE; FLIP_MAX],
        len: 0,
        style: FlipStyle::DEFAULT,
    };

    /// 用自定义外观起一份空状态。
    pub const fn with_style(style: FlipStyle) -> Self {
        Self {
            style,
            ..Self::EMPTY
        }
    }

    /// 卡片高度（像素）；`scale` 为字模放大倍数，0 按 1 处理。
    pub fn height(&self, scale: u8) -> i16 {
        let scale = scale.max(1) as i16;
        (GLYPH_SIZE as i16 + 2 * self.style.pad) * scale + scale
    }

    /// 直接跳到新文本，不播动画。
    pub fn reset(&mut self, text: &str, now: u32) {
        self.len = 0;
        for c in text.chars().take(FLIP_MAX) {
            self.cells[self.len as usize] = Cell {
                from: c,
                to: c,
                started: now,
            };
            self.len += 1;
        }
        for slot in self.cells.iter_mut().skip(self.len as usize) {
            *slot = Cell::IDLE;
        }
    }

    /// 翻到新文本；字符数变了就直接跳过去。
    pub fn set(&mut self, text: &str, now: u32) {
        let mut chars = ['\0'; FLIP_MAX];
        let mut count = 0usize;
        for c in text.chars() {
            if count == FLIP_MAX {
                break;
            }
            chars[count] = c;
            count += 1;
        }
        if count != self.len as usize {
            self.reset(text, now);
            return;
        }
        for (cell, &c) in self.cells[..count].iter_mut().zip(&chars[..count]) {
            if cell.to == c {
                continue;
            }
            cell.from = cell.to;
            cell.to = c;
            cell.started = now;
        }
    }

    /// 是否还有位在翻。
    pub fn busy(&self, now: u32) -> bool {
        self.cells[..self.len as usize]
            .iter()
            .any(|cell| cell.busy(now))
    }

    /// 整行宽度（像素），含卡片之间的空隙、不含末尾空隙。
    pub fn width(&self, scale: u8) -> i16 {
        let scale = scale.max(1) as i16;
        let mut total = 0i16;
        for (index, cell) in self.cells[..self.len as usize].iter().enumerate() {
            if index > 0 {
                total += self.style.gap * scale;
            }
            total += card_width(cell.to, scale, self.style);
        }
        total
    }

    /// 从左端 `x` 开始画，返回右端（不含末尾空隙）。
    pub fn draw(&self, frame: &mut Frame<'_>, x: i16, y: i16, scale: u8, now: u32) -> i16 {
        let scale = scale.max(1) as i16;
        let mut cx = x;
        for (index, cell) in self.cells[..self.len as usize].iter().enumerate() {
            if index > 0 {
                cx += self.style.gap * scale;
            }
            let width = card_width(cell.to, scale, self.style);
            draw_card(frame, cell, cx, y, scale, self.style, now);
            cx += width;
        }
        frame.set_draw_mode(DrawMode::Set);
        cx
    }
}

/// 一张卡片的宽度（像素）。
fn card_width(c: char, scale: i16, style: FlipStyle) -> i16 {
    (char_width(c) as i16 + 2 * style.pad) * scale + style.extra
}

/// 画一格翻页牌。
///
/// 上半页底下始终是新字符的上半页，旧字符的上半页作为翻板从整页折到零高；
/// 下半页先留着旧字符的下半页，翻过半后由翻板的背面（新字符的下半页）盖下去。
fn draw_card(
    frame: &mut Frame<'_>,
    cell: &Cell,
    x: i16,
    y: i16,
    scale: i16,
    style: FlipStyle,
    now: u32,
) {
    let width = card_width(cell.to, scale, style);
    let pad = style.pad * scale;
    let half = GLYPH_SIZE as i16 / 2 * scale;
    let seam = scale;
    let height = pad * 2 + half * 2 + seam;
    let seam_y = y + pad + half;
    let inner_x = x + (width - char_width(cell.to) as i16 * scale) / 2;
    let glyphs = current();
    let from = glyphs.and_then(|glyphs| glyphs.glyph(cell.from));
    let to = glyphs.and_then(|glyphs| glyphs.glyph(cell.to));
    let from_split = from.map_or(GLYPH_SIZE as i16 / 2, split_row);
    let to_split = to.map_or(GLYPH_SIZE as i16 / 2, split_row);

    frame.set_draw_mode(DrawMode::Set);
    frame.draw_rbox(
        x,
        y,
        width as u16,
        height as u16,
        style.radius as u16 * scale as u16,
    );
    frame.set_draw_mode(DrawMode::Clear);
    frame.draw_box(x, seam_y, width as u16, seam as u16);

    if let Some(glyph) = to {
        let top = to_split * scale;
        // 墨迹偏下时上半页整体上移，让字形的竖直中线落在分割线上。
        band(frame, glyph, inner_x, seam_y - top, scale, 0..to_split, top);
    }
    if let Some(glyph) = from {
        band(
            frame,
            glyph,
            inner_x,
            seam_y + seam,
            scale,
            from_split..GLYPH_SIZE as i16,
            (GLYPH_SIZE as i16 - from_split) * scale,
        );
    }
    if cell.from == cell.to {
        return;
    }

    let progress = cell.progress(now) as i32;
    let (glyph, rows, flap, top) = if progress < HALF {
        (
            from,
            0..from_split,
            from_split as i32 * scale as i32 * (HALF - progress) / HALF,
            true,
        )
    } else {
        (
            to,
            to_split..GLYPH_SIZE as i16,
            (GLYPH_SIZE as i16 - to_split) as i32 * scale as i32 * (progress - HALF) / HALF,
            false,
        )
    };
    let flap = flap as i16;
    if flap <= 0 {
        return;
    }
    let flap_y = if top { seam_y - flap } else { seam_y + seam };
    frame.set_draw_mode(DrawMode::Set);
    frame.draw_box(x, flap_y, width as u16, flap as u16);
    frame.set_draw_mode(DrawMode::Clear);
    if let Some(glyph) = glyph {
        band(frame, glyph, inner_x, flap_y, scale, rows, flap);
    }
}

/// 字形墨迹的竖直中线（字模行），上下两半就从这一行分开。
///
/// 定长字模的中线在 8，但数字这类字形常把墨迹画得偏下；按墨迹取中线，
/// 分割线才会落在数字的腰上。没有墨迹时退回字模中线，偏移限制在 [`MAX_SPLIT`] 行内。
fn split_row(glyph: &[u8; GLYPH_LEN]) -> i16 {
    let mut first = None;
    let mut last = 0i16;
    for row in 0..GLYPH_SIZE {
        if u16::from_be_bytes([glyph[row * 2], glyph[row * 2 + 1]]) != 0 {
            first.get_or_insert(row as i16);
            last = row as i16 + 1;
        }
    }
    let center = first.map_or(GLYPH_SIZE as i16 / 2, |first| (first + last) / 2);
    let middle = GLYPH_SIZE as i16 / 2;
    center.clamp(middle - MAX_SPLIT, middle + MAX_SPLIT)
}

/// 把字模的纵向区段 `rows` 压进 `height` 像素高的带子，横向按 `scale` 放大。
///
/// 调用前须把绘图模式设成清除：字模像素即卡片上抠掉的暗字。
fn band(
    frame: &mut Frame<'_>,
    glyph: &[u8; GLYPH_LEN],
    x: i16,
    y: i16,
    scale: i16,
    rows: Range<i16>,
    height: i16,
) {
    if height <= 0 {
        return;
    }
    let span = rows.end - rows.start;
    for row in 0..height {
        let source = (rows.start + row * span / height) as usize;
        let bits = u16::from_be_bytes([glyph[source * 2], glyph[source * 2 + 1]]);
        for col in 0..GLYPH_SIZE {
            if bits & (0x8000u16 >> col) != 0 {
                let px = x + col as i16 * scale;
                frame.draw_box(px, y + row, scale as u16, 1);
            }
        }
    }
}
