//! 运行时外设：定时器、设置落盘、帧耗时统计与双语切换。
//!
//! 共用一块 `APP` 与一把锁：语言是进程级静态，用例之间必须串行。

use kk_ui::{
    App, CustomPageHandler, EventId, Frame, Input, KkUi, Locale, PageRoute, Phrase, SettingDesc,
    SettingState, Shared, Stage, Status, Text, Texts, TimerMode, WriteOutcome,
};

const WIDTH: i16 = 64;
const HEIGHT: i32 = 32;
const EVENT_TICK: EventId = 1;
const EVENT_HEARTBEAT: EventId = 2;
const EVENT_BUDGET: EventId = 3;

/// 语言与共享值都是进程级静态，用例串行执行。
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn exclusive() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

struct Root;
impl CustomPageHandler for Root {}

static HANDLER: Root = Root;
static ROUTE: PageRoute = PageRoute::Custom(&HANDLER);
static ROUTES: [&PageRoute; 1] = [&ROUTE];
static APP: App = App {
    root_page: &ROUTE,
    routes: &ROUTES,
    int_bindings: &[],
    bool_bindings: &[],
    confirm_descs: &[],
    line_inputs: &[],
    texts: Texts {
        return_text: Phrase::same(""),
        cancel_text: Phrase::same(""),
        confirm_text: Phrase::same(""),
        on_text: Phrase::same(""),
        off_text: Phrase::same(""),
        message_title: Phrase::same(""),
    },
};

/// 一块 `'static` 帧缓冲加一个单调时钟。
struct Rig {
    ui: KkUi<'static>,
    now: u32,
}

impl Rig {
    fn new() -> Self {
        let buffer: &'static mut [u8] =
            Box::leak(vec![0u8; Frame::buffer_len(WIDTH, HEIGHT as i16)].into_boxed_slice());
        let mut ui = KkUi::new(&APP, buffer, WIDTH, HEIGHT as i16);
        assert_eq!(ui.init(), Status::Ok);
        Self { ui, now: 0 }
    }

    /// 把时钟推进 `ms` 毫秒并跑一帧。
    fn advance(&mut self, ms: u32) {
        self.now += ms;
        assert_eq!(
            self.ui.update(
                self.now,
                Input {
                    keys: 0,
                    encoder_delta: 0,
                }
            ),
            Status::Ok
        );
    }

    /// 取走全部排队事件。
    fn drain(&mut self) -> Vec<EventId> {
        let mut events = Vec::new();
        while let Some(event) = self.ui.poll_event() {
            events.push(event);
        }
        events
    }
}

#[test]
fn once_and_every_timers_fire_on_schedule() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    assert_eq!(
        rig.ui
            .set_timer(0, TimerMode::Once, 100, EVENT_TICK, rig.now),
        Status::Ok
    );
    assert!(rig.ui.timer_armed(0));
    rig.advance(50);
    assert_eq!(rig.drain(), Vec::new(), "not due yet");
    rig.advance(60);
    assert_eq!(rig.drain(), vec![EVENT_TICK]);
    assert!(!rig.ui.timer_armed(0), "once disarms itself");
    rig.advance(200);
    assert_eq!(rig.drain(), Vec::new());

    assert_eq!(
        rig.ui
            .set_timer(1, TimerMode::Every, 100, EVENT_HEARTBEAT, rig.now),
        Status::Ok
    );
    for _ in 0..3 {
        rig.advance(100);
        assert_eq!(rig.drain(), vec![EVENT_HEARTBEAT]);
    }
    assert!(rig.ui.timer_armed(1), "every keeps running");
    assert_eq!(rig.ui.cancel_timer(1), Status::Ok);
    assert!(!rig.ui.timer_armed(1));
    rig.advance(300);
    assert_eq!(rig.drain(), Vec::new());
}

#[test]
fn repeat_timers_stop_after_the_requested_count() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    assert_eq!(
        rig.ui
            .set_timer(2, TimerMode::Repeat { times: 2 }, 40, EVENT_TICK, rig.now),
        Status::Ok
    );
    rig.advance(40);
    rig.advance(40);
    assert_eq!(rig.drain(), vec![EVENT_TICK, EVENT_TICK]);
    assert!(!rig.ui.timer_armed(2));
    rig.advance(200);
    assert_eq!(rig.drain(), Vec::new());
    assert_eq!(
        rig.ui
            .set_timer(2, TimerMode::Repeat { times: 0 }, 40, EVENT_TICK, rig.now),
        Status::InvalidArgument
    );
    assert_eq!(
        rig.ui
            .set_timer(9, TimerMode::Once, 40, EVENT_TICK, rig.now),
        Status::InvalidArgument,
        "slot out of range"
    );
}

#[test]
fn paused_timers_do_not_burst_after_resume() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    assert_eq!(
        rig.ui
            .set_timer(0, TimerMode::Every, 100, EVENT_TICK, rig.now),
        Status::Ok
    );
    rig.ui.pause_timers(rig.now);
    rig.advance(500);
    assert_eq!(rig.drain(), Vec::new(), "nothing fires while paused");
    rig.ui.resume_timers(rig.now);
    rig.advance(50);
    assert_eq!(rig.drain(), Vec::new(), "the pause is not made up for");
    rig.advance(60);
    assert_eq!(
        rig.drain(),
        vec![EVENT_TICK],
        "the schedule resumes where it stopped"
    );
}

static LEVEL: Shared<i32> = Shared::new(0);
static LEVEL_DEFAULT: [u8; 4] = 0i32.to_le_bytes();

/// 把当前值序列化成 4 字节。
fn save_level(buffer: &mut [u8]) -> usize {
    buffer[..4].copy_from_slice(&LEVEL.get().to_le_bytes());
    4
}

/// 只接受 4 字节的存档。
fn load_level(bytes: &[u8]) -> bool {
    if bytes.len() != 4 {
        return false;
    }
    LEVEL.set(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    true
}

static SETTINGS: [SettingDesc; 1] = [SettingDesc {
    key: 3,
    save: save_level,
    load: load_level,
    default: &LEVEL_DEFAULT,
}];

#[test]
fn settings_load_save_and_protect() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    LEVEL.set(0);

    // 没有存档：喂默认值并标成待写。
    assert_eq!(rig.ui.load_settings(&SETTINGS, |_, _| None), Status::Ok);
    assert_eq!(LEVEL.get(), 0);
    assert_eq!(rig.ui.setting_state(3), Some(SettingState::Pending));
    assert_eq!(rig.ui.setting_count(), 1);

    // 写一次后变干净；等值写入也算成功。
    let mut writes = 0;
    assert_eq!(
        rig.ui.save_settings(|_, bytes| {
            writes += 1;
            assert_eq!(bytes, &0i32.to_le_bytes());
            WriteOutcome::Unchanged
        }),
        Status::Ok
    );
    assert_eq!(writes, 1);
    assert_eq!(rig.ui.setting_state(3), Some(SettingState::Clean));

    // 干净状态下再保存不会重复写。
    assert_eq!(
        rig.ui.save_settings(|_, _| {
            writes += 1;
            WriteOutcome::Written
        }),
        Status::Ok
    );
    assert_eq!(writes, 1);

    // 有存档就按存档恢复。
    assert_eq!(
        rig.ui.load_settings(&SETTINGS, |_, buffer| {
            buffer[..4].copy_from_slice(&42i32.to_le_bytes());
            Some(4)
        }),
        Status::Ok
    );
    assert_eq!(LEVEL.get(), 42);
    assert_eq!(rig.ui.setting_state(3), Some(SettingState::Clean));

    // 坏存档：回默认值并等重写。
    assert_eq!(rig.ui.load_settings(&SETTINGS, |_, _| Some(2)), Status::Ok);
    assert_eq!(LEVEL.get(), 0);
    assert_eq!(rig.ui.setting_state(3), Some(SettingState::Pending));

    // 写失败：状态标记失败；保护之后连标脏都不再碰它。
    assert_eq!(
        rig.ui.save_settings(|_, _| WriteOutcome::Failed),
        Status::Unsupported
    );
    assert_eq!(
        rig.ui.setting_state(3),
        Some(SettingState::Failed { protected: false })
    );
    assert_eq!(rig.ui.protect_setting(3), Status::Ok);
    rig.ui.mark_settings_dirty();
    assert_eq!(
        rig.ui.setting_state(3),
        Some(SettingState::Failed { protected: true })
    );
    assert_eq!(
        rig.ui.setting_state(9),
        None,
        "unknown keys report no state"
    );
}

#[test]
fn frame_statistics_track_average_worst_and_budget() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    rig.ui.set_frame_budget(1_000, EVENT_BUDGET);
    for micros in [100, 900, 1_200] {
        rig.ui.record_frame(micros);
    }
    assert_eq!(
        rig.drain(),
        vec![EVENT_BUDGET],
        "only the frame over budget reports once"
    );
    let stats = rig.ui.frame_stats();
    assert_eq!(stats.frames, 3);
    assert_eq!(stats.samples, 3);
    assert_eq!(stats.last_us, 1_200);
    assert_eq!(stats.max_us, 1_200);
    assert_eq!(stats.average_us, 733);

    rig.ui.record_stage(Stage::Draw, 500);
    rig.ui.record_stage(Stage::Draw, 700);
    let stage = rig.ui.frame_stats().stages[Stage::Draw.index()];
    assert_eq!(stage.count, 2);
    assert_eq!(stage.max_us, 700);
    assert_eq!(stage.average_us(), 600);

    rig.ui.reset_frame_stats();
    let stats = rig.ui.frame_stats();
    assert_eq!(stats.samples, 0);
    assert_eq!(stats.frames, 0);
    assert_eq!(stats.stages[Stage::Draw.index()].count, 0);
}

static PHRASE: Phrase = Phrase::new("On", "开");
static LABEL: Text = Text::phrase(&PHRASE);
static PLAIN: Text = Text::literal("plain");

#[test]
fn phrases_follow_the_locale() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    rig.ui.set_locale(Locale::En);
    assert_eq!(PHRASE.get(), "On", "a bare phrase picks by locale too");
    assert_eq!(LABEL.with(|text| text.len()), 2, "english is picked first");
    PLAIN.with(|text| assert_eq!(text, "plain"));

    rig.ui.set_locale(Locale::Zh);
    assert_eq!(rig.ui.locale(), Locale::Zh);
    assert_eq!(PHRASE.get(), "开");
    LABEL.with(|text| assert_eq!(text, "开"));
    PLAIN.with(|text| assert_eq!(text, "plain", "literals never translate"));

    // 显式赋值会脱离双语，不再跟着语言走。
    LABEL.set("manual");
    LABEL.with(|text| assert_eq!(text, "manual"));
    rig.ui.set_locale(Locale::En);
    LABEL.with(|text| assert_eq!(text, "manual"));
}
