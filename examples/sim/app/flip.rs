//! 翻页数字页：五位数从进页面起每秒翻一次。

use kk_ui::{CustomPageHandler, Flip, Frame, InputAction, InputEvent, PageRoute, Runtime, Shared};

use super::handlers::format_u32;
use super::tables::{APP_NOW, PHRASE_FLIP_HINT, PHRASE_TITLE_FLIP};

/// 字模放大倍数。
const SCALE: u8 = 2;
/// 起始数字。
const START: u32 = 12345;
/// 卡片顶边。
const CARDS_Y: i16 = 40;

/// 翻页页的帧间状态。
#[derive(Clone, Copy)]
struct FlipState {
    /// 当前的翻页数字。
    flip: Flip,
    /// 已经翻到的值。
    value: u32,
    /// 进入页面的时刻。
    entered_at: u32,
}

impl FlipState {
    /// 初始状态。
    const fn new() -> Self {
        Self {
            flip: Flip::EMPTY,
            value: START,
            entered_at: 0,
        }
    }
}

/// 翻页数字演示页。
pub(super) struct FlipPage {
    /// 帧间状态；回调只拿 `&self`，所以放在共享单元里。
    state: Shared<FlipState>,
}

impl FlipPage {
    /// 初始状态。
    pub const fn new() -> Self {
        Self {
            state: Shared::new(FlipState::new()),
        }
    }
}

impl Default for FlipPage {
    fn default() -> Self {
        Self::new()
    }
}

/// 把整数值翻到 `flip` 上。
fn show(flip: &mut Flip, value: u32, now: u32) {
    let mut buffer = [0u8; 20];
    flip.set(format_u32(value, "", &mut buffer), now);
}

impl CustomPageHandler for FlipPage {
    fn on_enter(&self, _ui: &mut Runtime, _page: &'static PageRoute) {
        let mut state = FlipState::new();
        state.entered_at = APP_NOW.get();
        show(&mut state.flip, START, state.entered_at);
        self.state.set(state);
    }

    fn on_input(&self, ui: &mut Runtime, _page: &'static PageRoute, event: InputEvent) {
        if matches!(event.action, InputAction::Ok | InputAction::Back) {
            ui.custom_request_close();
        }
    }

    fn on_tick(&self, _ui: &mut Runtime, _page: &'static PageRoute, now: u32) -> bool {
        let mut state = self.state.get();
        let value = START + now.wrapping_sub(state.entered_at) / 1000;
        let mut changed = state.flip.busy(now);
        if value != state.value {
            state.value = value;
            show(&mut state.flip, value, now);
            changed = true;
        }
        self.state.set(state);
        changed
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

        let title = PHRASE_TITLE_FLIP.get();
        let title_x = (width - frame.text_width(title) as i16) / 2;
        frame.draw_text(title_x + x_offset, 1, title);

        let cards = state.flip.width(SCALE);
        state.flip.draw(
            frame,
            (width - cards) / 2 + x_offset,
            CARDS_Y,
            SCALE,
            APP_NOW.get(),
        );

        let hint = PHRASE_FLIP_HINT.get();
        let hint_x = (width - frame.text_width(hint) as i16) / 2;
        frame.draw_text(hint_x + x_offset, height - 20, hint);
        frame.reset_clip();
    }
}
