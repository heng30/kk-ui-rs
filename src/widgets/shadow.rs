//! 投影：单色屏上退化成右下方各 1 px 的偏移轮廓。
//!
//! 没有 alpha 通道就没有真正的阴影，1 bit 画布能表达的是「外框之外再压一道线」，
//! 弹窗因此看起来浮在页面之上。

use crate::gfx::Frame;

/// 在矩形右下方各画一道 1 px 的轮廓当投影；先画投影再画外框。
pub fn draw_drop_shadow(frame: &mut Frame<'_>, x: i16, y: i16, width: u16, height: u16) {
    if width < 2 || height < 2 {
        return;
    }
    let right = x + width as i16;
    let bottom = y + height as i16;
    frame.draw_vline(right, y + 2, height - 1);
    frame.draw_hline(x + 2, bottom, width - 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 投影只压右边与下边，不侵占外框左上角。
    #[test]
    fn shadow_hugs_the_bottom_right() {
        let mut buffer = [0u8; 32 * 4];
        let mut frame = Frame::new(&mut buffer, 32, 32);
        draw_drop_shadow(&mut frame, 4, 4, 10, 8);
        assert!(frame.pixel(14, 6), "right edge starts below the top");
        assert!(frame.pixel(14, 11), "right edge reaches the bottom");
        assert!(frame.pixel(6, 12), "bottom edge starts right of the left");
        assert!(frame.pixel(13, 12), "bottom edge reaches the right");
        assert!(!frame.pixel(4, 4), "top-left corner stays empty");
        assert!(!frame.pixel(4, 12), "bottom-left corner stays empty");
    }

    /// 太小的矩形不画投影，避免把 1 px 的边框涂黑。
    #[test]
    fn tiny_rectangles_are_skipped() {
        let mut buffer = [0u8; 16 * 2];
        let mut frame = Frame::new(&mut buffer, 16, 16);
        draw_drop_shadow(&mut frame, 2, 2, 1, 9);
        assert!(buffer.iter().all(|byte| *byte == 0));
    }
}
