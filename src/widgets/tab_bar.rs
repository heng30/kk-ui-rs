//! 页签栏：离散的选中序号与连续的指示条位置分开存。
//!
//! 选中项只变序号，指示条自己从旧位置补间到新位置，所以换页签不会重排内容。
//! 单色屏上指示条就是一条 2 px 的实心短横；页签文字居中，选中项不额外反白。

use crate::font::GLYPH_SIZE;
use crate::gfx::Frame;
use crate::ui::{Curve, MarqueeState, Q12_ONE, curve_q12, lerp_q12, round_q8};
use crate::widgets::marquee;

/// 指示条补间时长（毫秒）。
pub const TAB_INDICATOR_MS: u32 = 220;
/// 页签文字底边到指示条的留白（像素）。
const INDICATOR_PADDING: i16 = 2;
/// 指示条顶边相对页签文字顶边的距离（像素）。
const INDICATOR_TOP: i16 = GLYPH_SIZE as i16 + INDICATOR_PADDING;
/// 指示条高度（像素）。
const INDICATOR_HEIGHT: u16 = 2;
/// 指示条相对一格两边各留的空白（像素）。
const INDICATOR_INSET: i32 = 2;
/// 同时可滚的页签数，多出来的复用槽位。
const TAB_MARQUEE_SLOTS: usize = 4;

/// 页签栏的动画状态。
#[derive(Clone, Copy)]
pub struct TabBar {
    /// 选中的页签下标。
    selected: u8,
    /// 补间起点的指示条中心，Q8 页签下标（第 `n` 格中心是 `n * 256 + 128`）。
    from_q8: i32,
    /// 补间终点的指示条中心，Q8 页签下标。
    to_q8: i32,
    /// 补间开始的时刻。
    started: u32,
    /// 是否正在补间。
    active: bool,
    /// 页签文字的跑马灯，按页签下标取槽。
    marquee: [MarqueeState; TAB_MARQUEE_SLOTS],
    /// 上一帧是否有页签因为放不下在滚动。
    scrolling: bool,
}

impl TabBar {
    /// 空状态：选中第一页、指示条停在第一格中心。
    pub const EMPTY: Self = Self {
        selected: 0,
        from_q8: 128,
        to_q8: 128,
        started: 0,
        active: false,
        marquee: [MarqueeState::EMPTY; TAB_MARQUEE_SLOTS],
        scrolling: false,
    };

    /// 当前选中的页签下标。
    pub fn selected(&self) -> u8 {
        self.selected
    }

    /// 选中第 `index` 页；越界或选中同一页时什么都不做。
    pub fn select(&mut self, index: u8, count: u8, now: u32) {
        if count == 0 || index >= count || index == self.selected {
            return;
        }
        let from = self.center_q8(now);
        self.selected = index;
        self.from_q8 = from;
        self.to_q8 = index as i32 * 256 + 128;
        self.started = now;
        self.active = true;
    }

    /// 循环到下一页，供「确定键换页签」这种只有上下键的交互使用。
    pub fn cycle(&mut self, count: u8, now: u32) {
        if count == 0 {
            return;
        }
        self.select((self.selected + 1) % count, count, now);
    }

    /// 指示条是否还在补间，或者有页签文字正在滚动；页面据此决定要不要继续重画。
    pub fn is_animating(&self, now: u32) -> bool {
        (self.active && now.wrapping_sub(self.started) < TAB_INDICATOR_MS) || self.scrolling
    }

    /// 指示条当前中心，Q8 页签下标；补间跑完时顺手收尾。
    fn center_q8(&mut self, now: u32) -> i32 {
        if !self.active {
            return self.to_q8;
        }
        let progress = curve_q12(
            Curve::InOut,
            now.wrapping_sub(self.started),
            TAB_INDICATOR_MS,
        );
        if progress >= Q12_ONE {
            self.active = false;
            return self.to_q8;
        }
        lerp_q12(self.from_q8, self.to_q8, progress)
    }
}

/// 画一条页签栏：`titles` 逐个居中排开，选中项下方画指示条。
///
/// `state` 会因为补间收尾被改写，所以传可变引用。
pub fn draw_tab_bar(
    frame: &mut Frame<'_>,
    x: i16,
    y: i16,
    width: u16,
    titles: &[&str],
    state: &mut TabBar,
    now: u32,
) {
    let count = titles.len().min(u8::MAX as usize) as u8;
    if count == 0 || width == 0 {
        return;
    }
    let slot = width as i32 / count as i32;
    if slot <= 0 {
        return;
    }
    let mut scrolling = false;
    for (index, title) in titles.iter().enumerate() {
        let left = x as i32 + slot * index as i32;
        let slot_state = &mut state.marquee[index % TAB_MARQUEE_SLOTS];
        if marquee::title(frame, slot_state, now, left as i16, slot as i16, y, title) {
            scrolling = true;
        }
    }
    state.scrolling = scrolling;
    let center = state.center_q8(now);
    let center_px_q8 = x as i32 * 256 + slot * center;
    let indicator_width = (slot - 2 * INDICATOR_INSET).max(2);
    let left = round_q8(center_px_q8 - indicator_width * 128);
    frame.draw_box(
        left,
        y + INDICATOR_TOP,
        indicator_width as u16,
        INDICATOR_HEIGHT,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 四个页签的几何：格宽 = 宽度 / 4。
    fn slot_center(x: i16, width: u16, index: i32) -> i16 {
        let slot = width as i32 / 4;
        x + (slot * (2 * index + 1) / 2) as i16
    }

    #[test]
    fn indicator_settles_on_the_selected_slot() {
        let mut state = TabBar::EMPTY;
        let mut buffer = [0u8; 128 * 4];
        state.select(2, 4, 1_000);
        // 转场途中指示条还在路上：中点位置与最终位置之间。
        let mut mid = [0u8; 128 * 4];
        let mut frame = Frame::new(&mut mid, 128, 32);
        draw_tab_bar(
            &mut frame,
            0,
            2,
            128,
            &["a", "b", "c", "d"],
            &mut state,
            1_100,
        );
        assert!(frame.pixel(slot_center(0, 128, 1), 2 + INDICATOR_TOP));
        // 补间结束后指示条落在第三格中心，第一格清空。
        let mut frame = Frame::new(&mut buffer, 128, 32);
        draw_tab_bar(
            &mut frame,
            0,
            2,
            128,
            &["a", "b", "c", "d"],
            &mut state,
            1_300,
        );
        assert!(frame.pixel(slot_center(0, 128, 2), 2 + INDICATOR_TOP));
        assert!(!frame.pixel(slot_center(0, 128, 0), 2 + INDICATOR_TOP));
    }

    #[test]
    fn cycling_wraps_and_ignores_empty_bars() {
        let mut state = TabBar::EMPTY;
        state.cycle(0, 0);
        assert_eq!(state.selected(), 0);
        for _ in 0..4 {
            state.cycle(2, 0);
        }
        assert_eq!(state.selected(), 0, "two tabs: four cycles return home");
        state.cycle(2, 0);
        assert_eq!(state.selected(), 1);
        state.select(9, 2, 0);
        assert_eq!(state.selected(), 1, "out-of-range selection is ignored");
    }
}
