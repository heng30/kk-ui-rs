//! 定时器槽位：按毫秒周期把事件推进事件队列。
//!
//! 定时器不持有回调指针，到点只入队一个 [`EventId`]，应用在自己的事件处理里决定做什么，
//! 与静态描述表的风格一致。时间基准是 [`KkUi::update`] 传进来的 `now`。

use super::{EVENT_QUEUE_LENGTH, Runtime, Status};
use crate::model::{EVENT_NONE, EventId};

/// 定时器槽位数量。
pub const TIMER_SLOTS: usize = 4;

/// 定时器的触发模式。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimerMode {
    /// 到点触发一次后停。
    Once,
    /// 每 `period` 毫秒一直触发。
    Every,
    /// 触发 `times` 次后停；`times` 为 0 视为非法参数。
    Repeat {
        /// 总共要触发几次。
        times: u16,
    },
}

/// 一个定时器槽位。
#[derive(Clone, Copy)]
pub(crate) struct Timer {
    /// 下一次到点的时戳（毫秒，按 `wrapping` 比较）。
    pub(crate) next_at: u32,
    /// 周期（毫秒）。
    pub(crate) period_ms: u32,
    /// 触发模式。
    pub(crate) mode: TimerMode,
    /// 还剩几次要触发；`Every` 用不到。
    pub(crate) left: u16,
    /// 到点后入队的事件。
    pub(crate) event: EventId,
    /// 是否在走。
    pub(crate) armed: bool,
    /// 暂停时刻；`Some` 表示暂停中。
    pub(crate) paused_at: Option<u32>,
}

impl Timer {
    /// 空槽位：未武装、无事件。
    pub(crate) const EMPTY: Self = Self {
        next_at: 0,
        period_ms: 0,
        mode: TimerMode::Once,
        left: 0,
        event: EVENT_NONE,
        armed: false,
        paused_at: None,
    };
}

impl Runtime<'_> {
    /// 在 `slot` 上启动一个定时器，第一次触发在 `now + period_ms`。
    ///
    /// 槽位越界、周期为 0 或事件号为 [`EVENT_NONE`] 时返回 [`Status::InvalidArgument`]。
    pub fn set_timer(
        &mut self,
        slot: usize,
        mode: TimerMode,
        period_ms: u32,
        event: EventId,
        now: u32,
    ) -> Status {
        if slot >= TIMER_SLOTS || period_ms == 0 || event == EVENT_NONE {
            return Status::InvalidArgument;
        }
        let left = match mode {
            TimerMode::Repeat { times: 0 } => return Status::InvalidArgument,
            TimerMode::Repeat { times } => times,
            _ => 1,
        };
        self.timers[slot] = Timer {
            next_at: now.wrapping_add(period_ms),
            period_ms,
            mode,
            left,
            event,
            armed: true,
            paused_at: None,
        };
        Status::Ok
    }

    /// 停掉一个定时器；槽位越界时返回 [`Status::InvalidArgument`]。
    pub fn cancel_timer(&mut self, slot: usize) -> Status {
        let Some(timer) = self.timers.get_mut(slot) else {
            return Status::InvalidArgument;
        };
        *timer = Timer::EMPTY;
        Status::Ok
    }

    /// 槽位上的定时器是否还在走（暂停中算在走）。
    pub fn timer_armed(&self, slot: usize) -> bool {
        self.timers
            .get(slot)
            .is_some_and(|timer| timer.armed && timer.event != EVENT_NONE)
    }

    /// 暂停全部定时器，把当前时刻记成暂停点。
    ///
    /// 息屏这类「表停了但墙上的钟没停」的场景必须暂停，否则恢复时会一次补爆所有
    /// 欠下的周期。
    pub fn pause_timers(&mut self, now: u32) {
        for timer in &mut self.timers {
            if timer.armed && timer.paused_at.is_none() {
                timer.paused_at = Some(now);
            }
        }
    }

    /// 恢复全部定时器，把暂停期间过去的时间从到期时刻里扣掉。
    pub fn resume_timers(&mut self, now: u32) {
        for timer in &mut self.timers {
            let Some(paused_at) = timer.paused_at.take() else {
                continue;
            };
            timer.next_at = timer.next_at.wrapping_add(now.wrapping_sub(paused_at));
        }
    }

    /// 推进定时器：到点的入队事件并按模式重排或停表。
    pub(crate) fn advance_timers(&mut self, now: u32) {
        for index in 0..TIMER_SLOTS {
            let timer = &mut self.timers[index];
            if !timer.armed || timer.paused_at.is_some() {
                continue;
            }
            if (now.wrapping_sub(timer.next_at) as i32) < 0 {
                continue;
            }
            let event = timer.event;
            let period = timer.period_ms;
            match timer.mode {
                TimerMode::Once => timer.armed = false,
                TimerMode::Every => {
                    timer.next_at = timer.next_at.wrapping_add(period);
                    // 落后太多（掉帧、刚唤醒）时直接对齐到下一拍，不连发补帧。
                    while (now.wrapping_sub(timer.next_at) as i32) >= 0 {
                        timer.next_at = timer.next_at.wrapping_add(period);
                    }
                }
                TimerMode::Repeat { .. } => {
                    timer.left = timer.left.saturating_sub(1);
                    if timer.left == 0 {
                        timer.armed = false;
                    } else {
                        timer.next_at = timer.next_at.wrapping_add(period);
                    }
                }
            }
            if self.event_count as usize >= EVENT_QUEUE_LENGTH {
                continue;
            }
            self.queue_event(event);
        }
    }
}
