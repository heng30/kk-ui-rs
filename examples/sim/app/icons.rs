//! 图标自绘页：电池、无线、箭头与转圈四个绘制助手，转圈随时间转。

use kk_ui::{
    CustomPageHandler, Frame, InputAction, InputEvent, PageRoute, Runtime, Shared, StrokeIcon,
    draw_battery, draw_chevron, draw_spinner, draw_stroke_icon, draw_wifi,
};

use super::tables::{
    APP_NOW, PHRASE_ARROWS, PHRASE_BATTERY, PHRASE_SPINNER, PHRASE_STROKES, PHRASE_TITLE_ICONS,
    PHRASE_WIFI,
};

/// 转圈每格停留的毫秒数。
const SPIN_STEP_MS: u32 = 120;
/// 笔划画满的时长（毫秒）。
const STROKE_DRAW_MS: u32 = 900;
/// 画满后停留的时长（毫秒）。
const STROKE_HOLD_MS: u32 = 500;

/// 图标页的帧间状态。
#[derive(Clone, Copy)]
struct IconsState {
    /// 转圈走到第几格。
    phase: u8,
    /// 笔划进度，0..=4096。
    stroke: u16,
    /// 进入页面的时间戳，毫秒。
    entered_at: u32,
}

impl IconsState {
    /// 初始状态。
    const fn new() -> Self {
        Self {
            phase: 0,
            stroke: 0,
            entered_at: 0,
        }
    }
}

/// 图标自绘页。
pub(super) struct Icons {
    /// 帧间状态；回调只拿 `&self`，所以放在共享单元里。
    state: Shared<IconsState>,
}

impl Icons {
    /// 初始状态。
    pub const fn new() -> Self {
        Self {
            state: Shared::new(IconsState::new()),
        }
    }
}

impl Default for Icons {
    fn default() -> Self {
        Self::new()
    }
}

/// 按进入页面后的毫秒数算笔划进度：先在 [`STROKE_DRAW_MS`] 里画满，再停在 4096 上 [`STROKE_HOLD_MS`]。
fn stroke_progress(elapsed: u32) -> u16 {
    let t = elapsed % (STROKE_DRAW_MS + STROKE_HOLD_MS);
    if t >= STROKE_DRAW_MS {
        return 4096;
    }
    (t * 4096 / STROKE_DRAW_MS) as u16
}

impl CustomPageHandler for Icons {
    fn on_enter(&self, _ui: &mut Runtime, _page: &'static PageRoute) {
        let mut state = IconsState::new();
        state.entered_at = APP_NOW.get();
        self.state.set(state);
    }

    fn on_input(&self, ui: &mut Runtime, _page: &'static PageRoute, event: InputEvent) {
        if matches!(event.action, InputAction::Ok | InputAction::Back) {
            ui.custom_request_close();
        }
    }

    fn on_tick(&self, _ui: &mut Runtime, _page: &'static PageRoute, now: u32) -> bool {
        let mut state = self.state.get();
        let elapsed = now.wrapping_sub(state.entered_at);
        let phase = (elapsed / SPIN_STEP_MS % 8) as u8;
        let stroke = stroke_progress(elapsed);
        if phase == state.phase && stroke == state.stroke {
            return false;
        }
        state.phase = phase;
        state.stroke = stroke;
        self.state.set(state);
        true
    }

    fn on_draw(
        &self,
        ui: &mut Runtime,
        _page: &'static PageRoute,
        x_offset: i16,
        clip_x: i16,
        clip_width: u16,
    ) {
        let state = self.state.get();
        let frame: &mut Frame<'_> = ui.frame_mut();
        let (width, height) = (frame.width(), frame.height());
        frame.set_clip(clip_x, 0, clip_width, height as u16);
        let title = PHRASE_TITLE_ICONS.get();
        let title_x = (width - frame.text_width(title) as i16) / 2;
        frame.draw_text(title_x + x_offset, 1, title);

        // 五行 20 px 行距，160×120 的画布刚好放下。
        frame.draw_text(4 + x_offset, 20, PHRASE_BATTERY.get());
        for (index, level) in [0u16, 2048, 4096].into_iter().enumerate() {
            draw_battery(frame, 50 + index as i16 * 22 + x_offset, 25, level, 6);
        }

        frame.draw_text(4 + x_offset, 40, PHRASE_WIFI.get());
        draw_wifi(frame, 50 + x_offset, 46, true, 8);
        draw_wifi(frame, 78 + x_offset, 46, false, 8);

        frame.draw_text(4 + x_offset, 60, PHRASE_ARROWS.get());
        draw_chevron(frame, 52 + x_offset, 68, false, 5);
        draw_chevron(frame, 72 + x_offset, 68, true, 5);

        frame.draw_text(4 + x_offset, 80, PHRASE_SPINNER.get());
        draw_spinner(frame, width - 24 + x_offset, 88, 8, state.phase);

        // 四个笔划图标共用一条进度：画满后停 500 ms，让最后一笔看得见。
        frame.draw_text(4 + x_offset, 100, PHRASE_STROKES.get());
        let progress = state.stroke;
        for (index, icon) in [
            StrokeIcon::Check,
            StrokeIcon::Cross,
            StrokeIcon::Warn,
            StrokeIcon::Ask,
        ]
        .into_iter()
        .enumerate()
        {
            draw_stroke_icon(
                frame,
                50 + index as i16 * 22 + x_offset,
                104,
                icon,
                progress,
            );
        }
        frame.reset_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_fills_then_holds_500ms() {
        assert_eq!(stroke_progress(0), 0);
        assert_eq!(stroke_progress(STROKE_DRAW_MS - 1), 4091);
        // 画满后整段停留都保持满进度，回到 0 之前不会提前回退。
        assert_eq!(stroke_progress(STROKE_DRAW_MS), 4096);
        assert_eq!(stroke_progress(STROKE_DRAW_MS + STROKE_HOLD_MS - 1), 4096);
        assert_eq!(stroke_progress(STROKE_DRAW_MS + STROKE_HOLD_MS), 0);
    }
}
