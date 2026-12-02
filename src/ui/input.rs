//! 按键消抖、长按重复与编码器归一化。

use super::{KEY_DEBOUNCE_MS, KEY_OK_LONG_MS, KEY_REPEAT_DELAY_MS, KkUi, SPRING_CHIP};
use crate::model::{
    Input, InputAction, InputEvent, InputSource, KEY_ALL, KEY_DOWN, KEY_LEFT, KEY_OK, KEY_RIGHT,
    KEY_UP, PageType,
};
use crate::widgets::dialog;
use crate::widgets::pages;

/// 需要消抖的按键数，下标对应键位。
const KEY_COUNT: usize = 5;
/// 确定键在按键位里的下标。
const OK_INDEX: usize = 2;
/// 编码器连续转动的判定窗口：两次脉冲间隔不超过它就算连转。
const ENCODER_BURST_MS: u32 = 60;
/// 编码器加速的最大倍数。
const ENCODER_MAX_GAIN: u8 = 4;

/// 单个按键的消抖与重复状态。
#[derive(Clone, Copy, Default)]
pub(super) struct KeyState {
    /// 原始电平最近一次变化的时刻。
    pub(super) changed_at: u32,
    /// 本次按下生效的时刻。
    pub(super) pressed_at: u32,
    /// 下一次触发长按重复的时刻。
    pub(super) repeat_at: u32,
    /// 消抖前的原始电平。
    pub(super) candidate: bool,
    /// 消抖后的稳定电平。
    pub(super) stable: bool,
    /// 本次按下是否还未被消费。
    pub(super) armed: bool,
    /// 确定键按下后等松开再判定；其它键不使用。
    pub(super) ok_pending: bool,
}

/// 编码器加速：连转时把一次脉冲当多步，停顿一下退回单步。
#[derive(Clone, Copy)]
pub(super) struct EncoderAccel {
    /// 上一次脉冲的时刻。
    last_at: u32,
    /// 当前加速倍数。
    gain: u8,
    /// 是否已经收到过脉冲；首帧的 `last_at` 是 0，不能当成「刚刚转过」。
    seen: bool,
}

impl EncoderAccel {
    /// 静止状态：单步、还没有脉冲。
    pub(super) const IDLE: Self = Self {
        last_at: 0,
        gain: 1,
        seen: false,
    };

    /// 结算一次脉冲的加速倍数：连转时翻倍，最高 [`ENCODER_MAX_GAIN`] 倍。
    pub(super) fn gain(&mut self, now: u32) -> u8 {
        let burst = self.seen && now.wrapping_sub(self.last_at) <= ENCODER_BURST_MS;
        self.gain = if burst {
            self.gain.saturating_mul(2).min(ENCODER_MAX_GAIN)
        } else {
            1
        };
        self.last_at = now;
        self.seen = true;
        self.gain
    }
}

/// 长按重复的间隔：按已按住时间分三档。
fn repeat_interval(held: u32) -> u32 {
    if held >= 2000 {
        100
    } else if held >= 1000 {
        160
    } else {
        240
    }
}

impl KkUi<'_> {
    /// 消抖、识别长按重复与编码器，并发出一条归一化输入事件。
    #[allow(clippy::needless_range_loop)]
    pub(super) fn process_input(&mut self, now: u32, input: Input) {
        let mut press = 0u8;
        let mut release = 0u8;
        let mut repeat = 0u8;
        let keys = input.keys & KEY_ALL;
        // 任何按键或编码器动作都算「还在用」，自动变暗与息屏由此计时。
        if keys != 0 || input.encoder_delta != 0 || !self.rt.keys_initialized {
            self.rt.last_input = now;
        }
        let transition_active = self.rt.transition.active;
        if !self.rt.keys_initialized {
            for index in 0..KEY_COUNT {
                let down = keys & (1 << index) != 0;
                let key = &mut self.rt.keys[index];
                key.changed_at = now;
                key.pressed_at = now;
                key.repeat_at = now;
                key.candidate = down;
                key.stable = down;
                key.armed = !down;
                key.ok_pending = false;
            }
            self.rt.keys_initialized = true;
        } else {
            for index in 0..KEY_COUNT {
                let key = &mut self.rt.keys[index];
                let down = keys & (1 << index) != 0;
                if down != key.candidate {
                    key.candidate = down;
                    key.changed_at = now;
                }
                if key.candidate != key.stable
                    && now.wrapping_sub(key.changed_at) >= KEY_DEBOUNCE_MS
                {
                    key.stable = key.candidate;
                    if !key.stable {
                        key.armed = true;
                        release |= 1 << index;
                    } else if key.armed {
                        key.pressed_at = now;
                        key.repeat_at = now.wrapping_add(KEY_REPEAT_DELAY_MS);
                        // 确定键等松开时再判定短按还是长按。
                        if index == OK_INDEX {
                            key.ok_pending = !transition_active;
                        } else {
                            press |= 1 << index;
                        }
                    }
                }
                // 除确定键外的方向键都支持长按重复。
                if index != OK_INDEX
                    && key.stable
                    && key.candidate
                    && key.armed
                    && (now.wrapping_sub(key.repeat_at) as i32) >= 0
                {
                    repeat |= 1 << index;
                    key.repeat_at =
                        now.wrapping_add(repeat_interval(now.wrapping_sub(key.pressed_at)));
                }
            }
        }

        let mut stable = 0u8;
        for (index, key) in self.rt.keys.iter().enumerate() {
            if key.stable {
                stable |= 1 << index;
            }
        }
        self.rt.blocked_keys &= stable;

        // 按压下沉：任意键按住就把焦点内容压下去，松开弹回；转场期间也照常反馈。
        if self.rt.press_sink_on {
            self.rt.press.set(if stable != 0 { 256 } else { 0 });
            if self.rt.press.step(self.rt.dt_ms, SPRING_CHIP) {
                self.rt.dirty = true;
            }
        }

        if self.rt.transition.active {
            self.rt.blocked_keys |= stable;
            self.rt.keys[OK_INDEX].ok_pending = false;
            return;
        }
        press &= !self.rt.blocked_keys;
        repeat &= !self.rt.blocked_keys;

        let mut event = InputEvent {
            action: InputAction::Up,
            source: InputSource::Press,
            steps: 1,
        };
        // 确定键在松开时结算：短按确认，按住超过阈值就是返回。
        if release & KEY_OK != 0 {
            let key = &mut self.rt.keys[OK_INDEX];
            let pending = key.ok_pending;
            key.ok_pending = false;
            if pending {
                let held = now.wrapping_sub(key.pressed_at);
                event.action = if held >= KEY_OK_LONG_MS {
                    InputAction::Back
                } else {
                    InputAction::Ok
                };
                self.dispatch_input(event, now);
                return;
            }
        }
        if input.encoder_delta != 0 {
            let delta = input.encoder_delta as i32;
            event.action = if delta < 0 {
                InputAction::Up
            } else {
                InputAction::Down
            };
            event.source = InputSource::Encoder;
            let gain = self.rt.encoder.gain(now) as u32;
            event.steps = delta
                .unsigned_abs()
                .saturating_mul(gain)
                .min(u16::MAX as u32) as u16;
            self.dispatch_input(event, now);
            return;
        }

        // 同轴两个方向同时按住时互相抵消，避免抖动。
        if stable & (KEY_UP | KEY_DOWN) == (KEY_UP | KEY_DOWN)
            || stable & (KEY_LEFT | KEY_RIGHT) == (KEY_LEFT | KEY_RIGHT)
        {
            return;
        }

        for (bit, action) in [
            (KEY_LEFT, InputAction::Left),
            (KEY_RIGHT, InputAction::Right),
            (KEY_UP, InputAction::Up),
            (KEY_DOWN, InputAction::Down),
        ] {
            if (press | repeat) & bit != 0 {
                event.action = action;
                event.source = if repeat & bit != 0 {
                    InputSource::Repeat
                } else {
                    InputSource::Press
                };
                self.dispatch_input(event, now);
                return;
            }
        }
    }

    /// 按当前页面类型把输入分发下去；有覆盖层时优先给弹窗。
    fn dispatch_input(&mut self, event: InputEvent, now: u32) {
        if dialog::dialog_active(&self.rt) {
            dialog::input(&mut self.rt, event, now);
            return;
        }

        // 页面没有左右语义，左右与上下等价。
        let event = event.as_vertical();
        match self.rt.current_page_type() {
            PageType::Home => pages::home_input(&mut self.rt, event, now),
            PageType::Menu => pages::menu_input(&mut self.rt, event, now),
            PageType::Info => pages::info_input(&mut self.rt, event, now),
            PageType::Custom => {
                let Some(page) = self.rt.current.page else {
                    return;
                };
                if let Some(desc) = Self::custom_page(page) {
                    self.rt.in_callback = true;
                    desc.on_input(&mut self.rt, page, event);
                    self.rt.in_callback = false;
                }
            }
        }
    }
}
