//! 小图标与指示器：尖角、电池、Wi-Fi、转圈，以及 32×32 的静态图标。
//!
//! 绘制助手全部按整数坐标画，尺寸随参数缩放，和 [`Frame`] 的其它图元一样受裁剪窗口约束。
//! 静态图标是 `assets/icons/statics/` 里的 XBM 位图，用 [`draw_xbm`] 按 32×32 画。

use crate::gfx::{DrawMode, Frame};

/// 圆周方向上 16 个等分点的单位偏移，放大 256 倍（Q8）。
const DIRECTIONS: [(i16, i16); 16] = [
    (0, -256),
    (98, -236),
    (181, -181),
    (236, -98),
    (256, 0),
    (236, 98),
    (181, 181),
    (98, 236),
    (0, 256),
    (-98, 236),
    (-181, 181),
    (-236, 98),
    (-256, 0),
    (-236, -98),
    (-181, -181),
    (-98, -236),
];

crate::static_icons! {
    /// 32×32 XBM：设置。
    ICON_SETTINGS = "settings",
    /// 32×32 XBM：数据监测。
    ICON_MONITOR = "monitor",
    /// 32×32 XBM：波形。
    ICON_WAVE = "wave",
    /// 32×32 XBM：关于设备。
    ICON_ABOUT = "about",
}

/// 绘制 XBM（行优先、字节内 LSB 在左）；位图放不下或尺寸超出画布时不画。
pub fn draw_xbm(frame: &mut Frame<'_>, x: i16, y: i16, width: u16, height: u16, bitmap: &[u8]) {
    let extent = frame.width().max(frame.height()) as u16;
    if width == 0 || height == 0 || width > extent || height > extent {
        return;
    }
    let stride = (width as usize).div_ceil(8);
    for row in 0..height as usize {
        for col in 0..width as usize {
            let index = row * stride + (col >> 3);
            let Some(byte) = bitmap.get(index) else {
                return;
            };
            if byte & (1u8 << (col & 7)) != 0 {
                frame.draw_pixel(x + col as i16, y + row as i16);
            }
        }
    }
}

/// 画一个尖角（chevron），`x` 是尖角所在列的左边缘，`cy` 是垂直中心。
///
/// `right` 为真时尖角朝右、尾巴在左；`size` 是半高，1 就退化成两个像素。
pub fn draw_chevron(frame: &mut Frame<'_>, x: i16, cy: i16, right: bool, size: i16) {
    if size <= 0 {
        return;
    }
    for step in 0..=size {
        let dx = if right { step } else { size - step };
        frame.draw_pixel(x + dx, cy - size + step);
        frame.draw_pixel(x + dx, cy + size - step);
    }
}

/// 上下方向的尖角（caret）：`x` 是尖角的左边缘，`cy` 是垂直中心，`up` 为真时朝上。
///
/// 两种朝向都以 `cy` 为中心、上下各伸 `size / 2` 像素；`size` 是半宽。
pub fn draw_caret(frame: &mut Frame<'_>, x: i16, cy: i16, up: bool, size: i16) {
    if size <= 0 {
        return;
    }
    for half in 0..=size {
        let y = if up {
            cy + size / 2 - size + half
        } else {
            cy + size / 2 - half
        };
        frame.draw_pixel(x + size - half, y);
        frame.draw_pixel(x + size + half, y);
    }
}

/// 关闭图标：圆角方框里一个叉，`x` / `y` 是方框左上角，`size` 是方框边长。
///
/// 叉的两端各内缩 `size / 4`；`size` 小于 4 时不画。
pub fn draw_close(frame: &mut Frame<'_>, x: i16, y: i16, size: i16) {
    if size < 4 {
        return;
    }
    let inset = size / 4;
    let far = size - 1 - inset;
    frame.draw_rbox(x, y, size as u16, size as u16, (size / 6) as u16);
    frame.set_draw_mode(DrawMode::Clear);
    frame.draw_line(x + inset, y + inset, x + far, y + far);
    frame.draw_line(x + far, y + inset, x + inset, y + far);
    frame.set_draw_mode(DrawMode::Set);
}

/// 电池图标：`x`/`y` 是左上角，`level_q12` 是 0..4096 的电量，`size` 是电池本体的高度。
///
/// 本体宽 `size * 2 - 1`、高 `size`，右侧正极凸起高 `size / 3`；`size` 小于 4 时不画。
pub fn draw_battery(frame: &mut Frame<'_>, x: i16, y: i16, level_q12: u16, size: i16) {
    if size < 4 {
        return;
    }
    let width = size * 2 - 1;
    let inset = size / 3;
    let cap = inset as u16;
    frame.draw_frame(x, y, width as u16, size as u16);
    frame.draw_vline(x + width, y + (size - inset) / 2, cap);
    let room = width - 2 * inset;
    let filled = (room as i32 * level_q12.min(4096) as i32 / 4096) as u16;
    if filled != 0 {
        frame.draw_box(x + inset, y + inset, filled, (size - 2 * inset) as u16);
    }
}

/// Wi-Fi 图标：`x` 是左边缘，`cy` 是垂直中心，`size` 是最外层弧的半径，`on` 为假时斜切一刀表示断开。
///
/// 三道同心弧加一个圆点，宽 `size * 7 / 5 + 1`、高 `size + 1`；`size` 小于 3 时不画。
pub fn draw_wifi(frame: &mut Frame<'_>, x: i16, cy: i16, on: bool, size: i16) {
    if size < 3 {
        return;
    }
    let cx = x + size * 7 / 10;
    let base = cy + size / 2;
    for ring in 1..=3 {
        draw_arc(frame, cx, base, size * ring / 3);
    }
    frame.draw_disc(cx, base, (size / 12) as u16);
    if !on {
        frame.set_draw_mode(DrawMode::Clear);
        frame.draw_line(x, base - size, cx + size * 7 / 10, base);
        frame.set_draw_mode(DrawMode::Set);
    }
}

/// 以 `(cx, base)` 为圆心、`radius` 为半径画第一八分圆（顶点向两侧各到 45°）。
fn draw_arc(frame: &mut Frame<'_>, cx: i16, base: i16, radius: i16) {
    if radius <= 0 {
        return;
    }
    let (mut dx, mut dy, mut error) = (0i16, radius, 1 - radius);
    while dx <= dy {
        frame.draw_pixel(cx - dx, base - dy);
        frame.draw_pixel(cx + dx, base - dy);
        if error < 0 {
            error += 2 * dx + 3;
        } else {
            error += 2 * (dx - dy) + 5;
            dy -= 1;
        }
        dx += 1;
    }
}

/// 转圈指示器：`phase` 每加一就前进一格，当前格画大一号。
///
/// 共 8 个点分布在半径为 `radius` 的圆周上，单色屏上靠「大点」标出朝向。
pub fn draw_spinner(frame: &mut Frame<'_>, cx: i16, cy: i16, radius: i16, phase: u8) {
    if radius <= 0 {
        return;
    }
    let leader = phase as usize % 8;
    for step in 0..8usize {
        let (sx, sy) = DIRECTIONS[step * 2];
        let px = cx + (sx as i32 * radius as i32 / 256) as i16;
        let py = cy + (sy as i32 * radius as i32 / 256) as i16;
        frame.draw_disc(px, py, if step == leader { 2 } else { 1 });
    }
}

/// 按段表逐段画出的笔划图标。
///
/// 每段是一个矩形，按顺序画；进度从 0 到 4096，画到第几段就停在哪一段。
/// 段表互不重叠，所以用异或模式画也不会互相抵消。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StrokeIcon {
    /// 对勾。
    Check,
    /// 叉。
    Cross,
    /// 警告三角。
    Warn,
    /// 问号。
    Ask,
}

impl StrokeIcon {
    /// 段表：每段 `(x, y, 宽, 高)`，相对图标左上角。
    fn segments(self) -> &'static [(i8, i8, u8, u8)] {
        match self {
            // 左下到右上的一条折线。
            StrokeIcon::Check => &[
                (0, 3, 2, 1),
                (1, 4, 2, 1),
                (2, 5, 2, 1),
                (3, 4, 2, 1),
                (4, 3, 2, 1),
                (5, 2, 2, 1),
                (6, 1, 2, 1),
            ],
            // 两条 2 px 斜臂先左后右，中心拆成上下两段。
            StrokeIcon::Cross => &[
                (0, 0, 2, 1),
                (1, 1, 2, 1),
                (2, 2, 3, 1),
                (4, 4, 2, 1),
                (5, 5, 2, 1),
                (5, 0, 2, 1),
                (4, 1, 2, 1),
                (2, 3, 3, 1),
                (1, 4, 2, 1),
                (0, 5, 2, 1),
            ],
            // 空心三角轮廓一圈，最后是感叹号的竖条与点。
            StrokeIcon::Warn => &[
                (3, 0, 2, 1),
                (2, 1, 1, 1),
                (2, 2, 1, 1),
                (1, 3, 1, 1),
                (1, 4, 1, 1),
                (0, 5, 1, 1),
                (0, 6, 1, 1),
                (0, 7, 2, 1),
                (2, 7, 2, 1),
                (4, 7, 2, 1),
                (6, 7, 2, 1),
                (7, 6, 1, 1),
                (7, 5, 1, 1),
                (6, 4, 1, 1),
                (6, 3, 1, 1),
                (5, 2, 1, 1),
                (5, 1, 1, 1),
                (3, 2, 2, 2),
                (3, 5, 2, 1),
            ],
            // 顶弧、右下钩、斜收，最后一个点。
            StrokeIcon::Ask => &[
                (1, 0, 4, 1),
                (0, 1, 2, 1),
                (4, 1, 2, 1),
                (4, 2, 2, 1),
                (3, 3, 2, 1),
                (2, 4, 2, 1),
                (2, 6, 2, 1),
            ],
        }
    }

    /// 段数，调用方按它算进度。
    pub fn segment_count(self) -> usize {
        self.segments().len()
    }
}

/// 按进度画笔划图标；`x` / `y` 是图标左上角，`progress_q12` 是 0..=4096 的笔划进度。
///
/// 沿用当前的绘制模式，所以画在实心卡片上时调用方要自己切到异或或清零。
pub fn draw_stroke_icon(
    frame: &mut Frame<'_>,
    x: i16,
    y: i16,
    icon: StrokeIcon,
    progress_q12: u16,
) {
    let segments = icon.segments();
    let total = segments.len() as i32;
    let drawn = total * progress_q12.min(4096) as i32 / 4096;
    for &(sx, sy, w, h) in &segments[..drawn as usize] {
        frame.draw_box(x + sx as i16, y + sy as i16, w as u16, h as u16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 画到画布上一块区域里的像素数。
    fn lit(width: i16, height: i16, draw: impl Fn(&mut Frame<'_>)) -> usize {
        let mut buffer = [0u8; 128];
        let mut frame = Frame::new(
            &mut buffer[..Frame::buffer_len(width, height)],
            width,
            height,
        );
        draw(&mut frame);
        frame
            .buffer()
            .iter()
            .map(|byte| byte.count_ones() as usize)
            .sum()
    }

    #[test]
    fn a_close_icon_is_a_box_with_a_cross() {
        let mut buffer = [0u8; 128];
        let mut frame = Frame::new(&mut buffer[..Frame::buffer_len(32, 32)], 32, 32);
        draw_close(&mut frame, 8, 8, 12);
        assert!(frame.pixel(8, 12), "the box is filled along its edge");
        assert!(!frame.pixel(11, 11), "the cross cuts the middle away");
    }

    #[test]
    fn an_xbm_lights_the_bits_it_is_given() {
        // 8×8 位图，只有左上与右下两个像素亮。
        let mut bitmap = [0u8; 8];
        bitmap[0] = 1 << 0;
        bitmap[7] = 1 << 7;
        let mut buffer = [0u8; 128];
        let mut frame = Frame::new(&mut buffer[..Frame::buffer_len(16, 16)], 16, 16);
        draw_xbm(&mut frame, 2, 3, 8, 8, &bitmap);
        let lit =
            |x: i16, y: i16| frame.buffer()[(y as usize / 8) * 16 + x as usize] >> (y % 8) & 1 == 1;
        assert!(lit(2, 3), "top-left bit must be set");
        assert!(lit(9, 10), "bottom-right bit must be set");
        assert!(!lit(3, 3), "the rest must stay clear");
        let total: usize = frame
            .buffer()
            .iter()
            .map(|byte| byte.count_ones() as usize)
            .sum();
        assert_eq!(total, 2);
    }

    #[test]
    fn a_chevron_grows_with_its_size() {
        let small = lit(32, 32, |frame| draw_chevron(frame, 4, 16, true, 3));
        let large = lit(32, 32, |frame| draw_chevron(frame, 4, 16, true, 6));
        assert!(large > small, "{large} > {small}");
    }

    #[test]
    fn a_caret_grows_with_its_size() {
        let small = lit(32, 32, |frame| draw_caret(frame, 4, 16, true, 3));
        let large = lit(32, 32, |frame| draw_caret(frame, 4, 16, true, 6));
        assert!(large > small, "{large} > {small}");
    }

    /// 画出尖角，返回亮像素所在的最上、最下行。
    fn caret_rows(up: bool) -> (i16, i16) {
        let mut buffer = [0u8; 128];
        let mut frame = Frame::new(&mut buffer[..Frame::buffer_len(32, 32)], 32, 32);
        draw_caret(&mut frame, 4, 16, up, 4);
        let lit =
            |x: i16, y: i16| frame.buffer()[(y as usize / 8) * 32 + x as usize] >> (y % 8) & 1 == 1;
        let mut rows = (i16::MAX, i16::MIN);
        for y in 0..32i16 {
            if (0..32i16).any(|x| lit(x, y)) {
                rows.0 = rows.0.min(y);
                rows.1 = rows.1.max(y);
            }
        }
        rows
    }

    #[test]
    fn carets_point_apart_and_stay_centred() {
        // 以 `cy` 为中心上下对称，不偏上也不偏下。
        assert_eq!(caret_rows(true), (14, 18));
        assert_eq!(caret_rows(false), (14, 18));
    }

    #[test]
    fn a_full_battery_fills_more_than_an_empty_one() {
        let empty = lit(32, 16, |frame| draw_battery(frame, 4, 4, 0, 6));
        let full = lit(32, 16, |frame| draw_battery(frame, 4, 4, 4096, 6));
        assert!(full > empty, "full {full} must beat empty {empty}");
    }

    #[test]
    fn a_bigger_wifi_lights_more_pixels() {
        let small = lit(32, 16, |frame| draw_wifi(frame, 4, 8, true, 3));
        let large = lit(32, 16, |frame| draw_wifi(frame, 4, 8, true, 6));
        assert!(large > small, "{large} > {small}");
    }

    #[test]
    fn a_disconnected_wifi_cuts_a_slash_through_its_arcs() {
        let mut on = [0u8; 128];
        let mut off = [0u8; 128];
        for (buffer, connected) in [(on.as_mut_slice(), true), (off.as_mut_slice(), false)] {
            let mut frame = Frame::new(&mut buffer[..Frame::buffer_len(32, 16)], 32, 16);
            draw_wifi(&mut frame, 4, 8, connected, 6);
        }
        let lit = |buffer: &[u8]| {
            buffer
                .iter()
                .map(|b| b.count_ones() as usize)
                .sum::<usize>()
        };
        assert!(lit(&off) < lit(&on), "the slash eats into the arcs");
        assert!(lit(&off) > 0, "the arcs stay visible around the slash");
        assert_ne!(on, off, "the two states must differ");
    }

    #[test]
    fn stroke_icons_draw_more_as_progress_grows() {
        for icon in [
            StrokeIcon::Check,
            StrokeIcon::Cross,
            StrokeIcon::Warn,
            StrokeIcon::Ask,
        ] {
            let empty = lit(16, 16, |frame| draw_stroke_icon(frame, 4, 4, icon, 0));
            let half = lit(16, 16, |frame| draw_stroke_icon(frame, 4, 4, icon, 2048));
            let full = lit(16, 16, |frame| draw_stroke_icon(frame, 4, 4, icon, 4096));
            assert_eq!(empty, 0, "{icon:?} draws nothing at zero progress");
            assert!(half < full, "{icon:?}: {half} < {full}");
            assert!(half > 0, "{icon:?} draws something at half progress");
        }
    }

    #[test]
    fn every_stroke_icon_has_segments() {
        for icon in [
            StrokeIcon::Check,
            StrokeIcon::Cross,
            StrokeIcon::Warn,
            StrokeIcon::Ask,
        ] {
            assert!(icon.segment_count() > 0);
        }
    }

    #[test]
    fn the_spinner_moves_its_leader_around() {
        let mut phases = [[0u8; 128]; 8];
        for (phase, slot) in phases.iter_mut().enumerate() {
            let mut frame = Frame::new(&mut slot[..128], 32, 32);
            draw_spinner(&mut frame, 16, 16, 10, phase as u8);
        }
        for index in 0..8usize {
            assert_ne!(
                phases[index],
                phases[(index + 1) % 8],
                "phase {index} and its successor must differ"
            );
        }
    }
}
