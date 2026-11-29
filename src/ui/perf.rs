//! 帧耗时统计：应用测量，库聚合。
//!
//! 库不拥有时钟（`update` 的 `now` 只有毫秒），所以耗时由应用用自己的计时器测好再喂进来，
//! 库只做定长环形缓冲、算术平均与 p99，不分配、不排序超过 [`FRAME_SAMPLES`] 个样本。

use super::Runtime;
use crate::model::{EVENT_NONE, EventId};

/// 阶段数量。
pub const STAGE_COUNT: usize = 4;
/// 帧耗时环形缓冲的样本数。
pub const FRAME_SAMPLES: usize = 32;

/// 可分阶段统计的耗时档位。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// 读输入、分发按键。
    Input = 0,
    /// 页面与弹窗状态推进。
    Update = 1,
    /// 整屏重绘。
    Draw = 2,
    /// 应用把帧缓冲送出去。
    Flush = 3,
}

impl Stage {
    /// 全部档位，按 [`Stage`] 的声明顺序排列。
    pub const ALL: [Stage; STAGE_COUNT] = [Stage::Input, Stage::Update, Stage::Draw, Stage::Flush];

    /// 在统计数组里的下标。
    pub fn index(self) -> usize {
        self as usize
    }
}

/// 单个阶段的累计耗时（微秒）。
#[derive(Clone, Copy, Default)]
pub struct StageStat {
    /// 记录了几次。
    pub count: u32,
    /// 累计耗时。
    pub total_us: u32,
    /// 最近一次耗时。
    pub last_us: u32,
    /// 最坏一次耗时。
    pub max_us: u32,
}

impl StageStat {
    /// 算术平均耗时；没有样本时为 0。
    pub fn average_us(&self) -> u32 {
        self.total_us.checked_div(self.count).unwrap_or(0)
    }
}

/// 一次统计快照。
#[derive(Clone, Copy, Default)]
pub struct FrameStats {
    /// 每档的累计值。
    pub stages: [StageStat; STAGE_COUNT],
    /// 环形缓冲里现有样本数。
    pub samples: usize,
    /// 记录过的帧总数（不受环形缓冲长度限制）。
    pub frames: u32,
    /// 最近一帧的耗时。
    pub last_us: u32,
    /// 样本的算术平均。
    pub average_us: u32,
    /// 样本里的最坏值。
    pub max_us: u32,
    /// 样本里 99% 分位的值（样本不足时等于最大值）。
    pub p99_us: u32,
}

impl Runtime<'_> {
    /// 记一档耗时（微秒）。
    pub fn record_stage(&mut self, stage: Stage, micros: u32) {
        let stat = &mut self.stages[stage.index()];
        stat.count = stat.count.saturating_add(1);
        stat.total_us = stat.total_us.saturating_add(micros);
        stat.last_us = micros;
        stat.max_us = stat.max_us.max(micros);
    }

    /// 记一帧总耗时（微秒），超过预算时入队预算事件。
    pub fn record_frame(&mut self, micros: u32) {
        let index = self.frame_head as usize;
        self.frame_samples[index] = micros;
        self.frame_head = ((index + 1) % FRAME_SAMPLES) as u8;
        self.frame_samples_len = (self.frame_samples_len + 1).min(FRAME_SAMPLES as u8);
        self.frames = self.frames.saturating_add(1);
        self.last_frame_us = micros;
        if self.frame_budget_us != 0 && micros > self.frame_budget_us {
            self.queue_event(self.frame_budget_event);
        }
    }

    /// 设置帧耗时预算与超预算时要发的事件；`micros` 为 0 表示不监控。
    pub fn set_frame_budget(&mut self, micros: u32, event: EventId) {
        self.frame_budget_us = micros;
        self.frame_budget_event = if micros == 0 { EVENT_NONE } else { event };
    }

    /// 取统计快照；p99 在栈上的样本副本里算，不动环形缓冲。
    pub fn frame_stats(&self) -> FrameStats {
        let samples = self.frame_samples_len as usize;
        let mut stats = FrameStats {
            stages: self.stages,
            samples,
            frames: self.frames,
            last_us: self.last_frame_us,
            ..FrameStats::default()
        };
        if samples == 0 {
            return stats;
        }
        let mut copy = self.frame_samples;
        copy[..samples].sort_unstable();
        let total: u32 = copy[..samples].iter().sum();
        let last = samples - 1;
        stats.average_us = total / samples as u32;
        stats.max_us = copy[last];
        stats.p99_us = copy[last.saturating_sub(last / 100)];
        stats
    }

    /// 清空全部统计值，预算设置保持不变。
    pub fn reset_frame_stats(&mut self) {
        self.stages = [StageStat::default(); STAGE_COUNT];
        self.frame_samples = [0; FRAME_SAMPLES];
        self.frame_head = 0;
        self.frame_samples_len = 0;
        self.frames = 0;
        self.last_frame_us = 0;
    }
}
