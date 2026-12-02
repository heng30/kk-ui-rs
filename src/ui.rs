//! KK_UI 运行时与对外接口：页面栈、输入消抖、动画调度、事件队列与延迟请求。
//!
//! [`Runtime`] 的状态在 `runtime`，一项能力一个文件：`status` 结果与错误、`timing`
//! 常量、`anim` 缓动、`state` 页面状态、`input` 按键、`nav` 导航、`deferred` 弹窗入口
//! 与延迟请求、`events` 事件队列、`validate` 描述表校验、`custom` 自绘页回调、`scene`
//! 整屏绘制。弹窗与 Toast 的会话状态在 [`crate::widgets::dialog`]。

mod anim;
mod custom;
mod deferred;
mod events;
mod fixed;
mod i18n;
mod input;
mod nav;
mod perf;
mod power;
mod runtime;
mod scene;
mod settings;
mod spring;
mod state;
mod status;
mod timer;
mod timing;
mod validate;

use crate::gfx::Frame;
use crate::model::{
    App, BitsBinding, BoolBinding, ConfirmDesc, EventId, Input, IntBinding, ItemState,
    LineInputBinding, PageRoute,
};
use crate::widgets::{dialog, pages};

pub use custom::CustomPageHandler;
pub use fixed::{atan2_q8, cos_q12, isqrt, sin_q12};
pub use i18n::{Locale, Phrase, locale, set_locale};
pub use nav::TransitionKind;
pub use perf::{FRAME_SAMPLES, FrameStats, STAGE_COUNT, Stage, StageStat};
pub use power::PowerPhase;
pub use runtime::Runtime;
pub use settings::{SETTING_BUF_LEN, SETTING_SLOTS, SettingDesc, SettingState, WriteOutcome};
pub use status::{ErrorInfo, Status};
pub use timer::{TIMER_SLOTS, TimerMode};

pub(crate) use anim::{Curve, curve_q12, ease_q12, lerp_q12, round_q8};
pub(crate) use deferred::{Deferred, DeferredType};
pub(crate) use events::EVENT_QUEUE_LENGTH;
pub(crate) use spring::{Spring, SpringPreset};
pub(crate) use state::{
    BitsAnimation, ChipAnimation, HomeAnimation, LABEL_MARQUEE_SLOTS, ListAnimation, MarqueeState,
    MenuRoll, PageState,
};
pub(crate) use timing::*;

/// UI 本体：运行时 + 应用描述表。自绘页实现挂在 [`App::routes`] 上。
pub struct KkUi<'a> {
    /// 运行时状态。
    pub(crate) rt: Runtime<'a>,
}

impl<'a> KkUi<'a> {
    /// 绑定应用描述表与一块 `width * ceil(height / 8)` 字节的帧缓冲。
    pub fn new(app: &'static App, buffer: &'a mut [u8], width: i16, height: i16) -> Self {
        Self {
            rt: Runtime::new(app, buffer, width, height),
        }
    }

    /// 校验配置，回到根页面并清空导航栈、覆盖层与动画。
    pub fn init(&mut self) -> Status {
        let status = self.rt.init();
        self.flush_custom();
        status
    }

    /// 推进一帧：动画、输入、延迟请求、重画。
    pub fn update(&mut self, now: u32, input: Input) -> Status {
        if !self.rt.initialized {
            return Status::NotInitialized;
        }
        if !self.rt.keys_initialized {
            self.rt.next_frame = now;
        }
        // 弹簧按真实间隔积分，但一帧最多算 100 ms，掉帧时不能一步飞出屏幕。
        self.rt.dt_ms = now.wrapping_sub(self.rt.last_update).min(100) as i32;
        self.rt.last_update = now;
        self.rt.animate_navigation(now);
        self.rt.advance_timers(now);
        pages::home_animate(&mut self.rt, now);
        pages::menu_animate(&mut self.rt, now);
        pages::info_animate(&mut self.rt, now);
        dialog::animate(&mut self.rt, now);
        self.flush_custom();
        self.process_input(now, input);
        self.rt.apply_deferred(now);
        self.flush_custom();
        self.custom_tick(now);
        self.rt.apply_deferred(now);
        self.flush_custom();

        if self.rt.dirty && (now.wrapping_sub(self.rt.next_frame) as i32) >= 0 {
            let missed = now.wrapping_sub(self.rt.next_frame) / FRAME_INTERVAL_MS;
            self.rt.next_frame = self
                .rt
                .next_frame
                .wrapping_add((missed + 1).wrapping_mul(FRAME_INTERVAL_MS));
            self.rt.dirty = false;
            self.draw_scene();
            self.rt.refresh_page_hashes();
            self.rt.frame_ready = true;
        }
        Status::Ok
    }

    /// 当前画布。
    pub fn frame(&self) -> &Frame<'_> {
        self.rt.frame()
    }

    /// 当前页面句柄；尚未初始化时为 `None`。
    pub fn current_page(&self) -> Option<&'static PageRoute> {
        self.rt.current_page()
    }

    /// 取走「有新帧待提交」的标记。
    pub fn take_frame_ready(&mut self) -> bool {
        let ready = self.rt.frame_ready;
        self.rt.frame_ready = false;
        ready
    }

    /// 取走自上次调用以来变化的页位掩码，`bit n` 对应第 `n` 页（每页 8 行）。
    ///
    /// 首次调用返回全部页；画布高过 [`PAGE_HASH_MAX`] 页时一律返回全 1，交给应用整帧提交。
    pub fn take_dirty_pages(&mut self) -> u32 {
        self.rt.take_dirty_pages()
    }

    /// 取走一个应用事件。
    pub fn poll_event(&mut self) -> Option<EventId> {
        self.rt.poll_event()
    }

    /// 取走最近一次错误。
    pub fn poll_error(&mut self) -> Option<ErrorInfo> {
        self.rt.poll_error()
    }

    /// 设置菜单条目状态。
    pub fn set_menu_item_state(
        &mut self,
        page_route: &'static PageRoute,
        item_index: u16,
        state: ItemState,
    ) -> Status {
        self.rt.set_menu_item_state(page_route, item_index, state)
    }

    /// 读取整数编辑器草稿。
    pub fn get_int_editor_draft(&self, binding: &'static IntBinding) -> Option<i32> {
        self.rt.get_int_editor_draft(binding)
    }

    /// 读取位掩码弹窗草稿。
    pub fn get_bits_editor_draft(&self, binding: &'static BitsBinding) -> Option<u32> {
        self.rt.get_bits_editor_draft(binding)
    }

    /// 文本编辑器是否正打开在给定绑定上。
    pub fn line_input_open(&self, binding: &'static LineInputBinding) -> bool {
        self.rt.line_input_open(binding)
    }

    /// 显示工作是否已经静止。
    pub fn is_display_idle(&self) -> bool {
        self.rt.is_display_idle()
    }

    /// 距最近一次按键或编码器动作过去了多少毫秒。
    pub fn idle_ms(&self) -> u32 {
        self.rt.idle_ms()
    }

    /// 按当前空闲时长判断屏幕应当处于的电源阶段。
    pub fn power_phase(&self) -> PowerPhase {
        self.rt.power_phase()
    }

    /// 设置变暗与息屏的空闲阀值（毫秒）；任一项为 0 表示该阶段不启用。
    pub fn set_power_timeouts(&mut self, dim_after_ms: u32, sleep_after_ms: u32) {
        self.rt.set_power_timeouts(dim_after_ms, sleep_after_ms);
    }

    /// 当前页面的选中条目下标；菜单页等于条目数时表示虚拟返回项。
    pub fn selected_index(&self) -> u16 {
        self.rt.selected_index()
    }

    /// 是否有覆盖层（编辑器、确认框、消息框、加载弹窗）正占用输入。
    pub fn dialog_open(&self) -> bool {
        self.rt.dialog_open()
    }

    /// 标记需要重画。
    pub fn invalidate(&mut self) {
        self.rt.invalidate();
    }

    /// 打开整数编辑器。
    pub fn open_int_editor(&mut self, binding: &'static IntBinding) -> Status {
        self.rt.open_int_editor(binding)
    }

    /// 打开开关编辑器。
    pub fn open_bool_editor(&mut self, binding: &'static BoolBinding) -> Status {
        self.rt.open_bool_editor(binding)
    }

    /// 打开文本编辑器。
    pub fn open_line_input(&mut self, binding: &'static LineInputBinding) -> Status {
        self.rt.open_line_input(binding)
    }

    /// 打开确认框。
    pub fn open_confirm(&mut self, desc: &'static ConfirmDesc) -> Status {
        self.rt.open_confirm(desc)
    }

    /// 打开消息框。
    pub fn show_message(&mut self, text: &'static str, event: EventId) -> Status {
        self.rt.show_message(text, event)
    }

    /// 显示 Toast。
    pub fn show_toast(&mut self, text: &'static str, duration_ms: u32) -> Status {
        self.rt.show_toast(text, duration_ms)
    }

    /// 打开加载弹窗。
    pub fn show_loading(&mut self, text: &'static str) -> Status {
        self.rt.show_loading(text)
    }

    /// 关闭加载弹窗。
    pub fn hide_loading(&mut self) -> Status {
        self.rt.hide_loading()
    }

    /// 跳到指定页面。
    pub fn navigate_to(&mut self, page: &'static PageRoute, now: u32) -> Status {
        self.rt.navigate_to(page, now)
    }

    /// 返回上一页。
    pub fn navigate_back(&mut self, now: u32) -> Status {
        self.rt.navigate_back(now)
    }

    /// 设置之后的页面切换与弹窗开合使用的过渡效果，见 [`TransitionKind`]。
    pub fn set_transition_kind(&mut self, kind: TransitionKind) {
        self.rt.transition_kind = kind;
    }

    /// 开/关按键按下时的焦点下沉反馈；默认关闭，需要时由应用自己打开。
    ///
    /// 关闭后焦点框不再随按键位移；已经压下去的会立刻弹回，不会停在半沉状态。
    pub fn set_press_sink(&mut self, enabled: bool) {
        self.rt.set_press_sink(enabled);
    }

    /// 按压下沉反馈是否开启。
    pub fn press_sink_enabled(&self) -> bool {
        self.rt.press_sink_on
    }

    /// 当前界面语言。
    pub fn locale(&self) -> Locale {
        locale()
    }

    /// 切换界面语言并整屏重画；用 [`Text::phrase`][crate::Text::phrase] 声明的文案会跟着变。
    pub fn set_locale(&mut self, value: Locale) {
        set_locale(value);
        self.rt.invalidate();
    }

    /// 在槽位上启动定时器，到点入队 `event`。
    pub fn set_timer(
        &mut self,
        slot: usize,
        mode: TimerMode,
        period_ms: u32,
        event: EventId,
        now: u32,
    ) -> Status {
        self.rt.set_timer(slot, mode, period_ms, event, now)
    }

    /// 停掉一个定时器。
    pub fn cancel_timer(&mut self, slot: usize) -> Status {
        self.rt.cancel_timer(slot)
    }

    /// 槽位上的定时器是否还在走。
    pub fn timer_armed(&self, slot: usize) -> bool {
        self.rt.timer_armed(slot)
    }

    /// 暂停全部定时器，把当前时刻记成暂停点。
    pub fn pause_timers(&mut self, now: u32) {
        self.rt.pause_timers(now);
    }

    /// 恢复全部定时器，扣掉暂停期间过去的时间。
    pub fn resume_timers(&mut self, now: u32) {
        self.rt.resume_timers(now);
    }

    /// 记一档耗时（微秒）；应用用自己的计时器测量。
    pub fn record_stage(&mut self, stage: Stage, micros: u32) {
        self.rt.record_stage(stage, micros);
    }

    /// 记一帧总耗时（微秒），超过预算时入队预算事件。
    pub fn record_frame(&mut self, micros: u32) {
        self.rt.record_frame(micros);
    }

    /// 设置帧耗时预算与超预算事件；`micros` 为 0 表示不监控。
    pub fn set_frame_budget(&mut self, micros: u32, event: EventId) {
        self.rt.set_frame_budget(micros, event);
    }

    /// 取帧耗时统计快照。
    pub fn frame_stats(&self) -> FrameStats {
        self.rt.frame_stats()
    }

    /// 清空全部耗时统计。
    pub fn reset_frame_stats(&mut self) {
        self.rt.reset_frame_stats();
    }

    /// 登记设置表并从存储里读取；缺数据或校验失败时用默认值并标成待写。
    pub fn load_settings(
        &mut self,
        descs: &'static [SettingDesc],
        read: impl FnMut(u8, &mut [u8]) -> Option<usize>,
    ) -> Status {
        self.rt.load_settings(descs, read)
    }

    /// 登记过的设置条数。
    pub fn setting_count(&self) -> usize {
        self.rt.setting_count()
    }

    /// 一条设置的落盘状态；键没登记时为 `None`。
    pub fn setting_state(&self, key: u8) -> Option<SettingState> {
        self.rt.setting_state(key)
    }

    /// 把全部设置标成待写。
    pub fn mark_settings_dirty(&mut self) {
        self.rt.mark_settings_dirty();
    }

    /// 保护一条设置，自动保存不再碰它。
    pub fn protect_setting(&mut self, key: u8) -> Status {
        self.rt.protect_setting(key)
    }

    /// 把待写的设置写出去；有失败时返回 [`Status::Unsupported`]。
    pub fn save_settings(&mut self, write: impl FnMut(u8, &[u8]) -> WriteOutcome) -> Status {
        self.rt.save_settings(write)
    }
}
