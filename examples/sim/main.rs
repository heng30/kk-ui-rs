//! 用 `kk_ui::sim` 在主机上跑 KK_UI 标准 Demo。
//!
//! 字库由 `Makefile` 先按本目录用到的字符生成（编译期 `include_bytes!`，缺文件直接编译失败）：
//!
//! ```text
//! make            # 生成字库 + 开窗口跑
//! make font       # 只生成字库
//! make snapshot   # 无头截图，SNAPSHOT=/tmp/sim.png STEPS=40
//!
//! 无头模式跑的是自动演示，它会自己走遍每个页面，`--steps` 越大截到越靠后的页面：
//! 约 14 拍是设置页的「设备名称」，20 拍是「取值控件」页的通道弹窗，64 拍是设置页的
//! 「加载弹窗」（它会自己关，错过就看不到了）。拍数会随示例与 autoplay 节奏漂移，
//! 按 40 拍一步往上试即可。
//!
//! 组件演示页末尾的「运行时」页把这次新加的运行时能力摆在一起：页签栏、扫描线多边形、
//! 整数三角与反正切、定时器计数、帧耗时（平均 / P99）与两条设置的落盘状态。
//! ```
//!
//! 界面逻辑全在 `app.rs`（KK_UI 标准 Demo 的副本，图标在 `assets/`）；这里只把字库
//! 和 `KkUi` 接进模拟器闭包：每帧推进一次，再把画布交还给窗口。

mod app;

use kk_ui::sim;
use kk_ui::{Frame, Glyphs, Input, KkUi, Stage, set_font};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// `kkui-tool font` 生成的字模，每 32 字节一个字。
static BITMAPS: &[u8] = include_bytes!("assets/font/font.bin");
/// 与 `BITMAPS` 一一对应的像素宽度。
static WIDTHS: &[u8] = include_bytes!("assets/font/width.bin");
/// 与 `BITMAPS` 一一对应的码点，u16 小端升序。
static CODEPOINTS: &[u8] = include_bytes!("assets/font/cp.bin");
/// 本示例专用的字库：只含 `examples/sim` 里真正用到的字符。
static GLYPHS: Glyphs = Glyphs {
    bitmaps: BITMAPS,
    widths: WIDTHS,
    codepoints: CODEPOINTS,
};

/// 逻辑画布宽度（像素）。
const WIDTH: i16 = 160;
/// 逻辑画布高度（像素）。
const HEIGHT: i16 = 120;
/// 窗口与截图里的放大倍率。
const SCALE: usize = 2;
/// 一次按键的保持时长（毫秒），必须大于 KK_UI 的 20 ms 消抖。
const KEY_HOLD_MS: u32 = 60;
/// 无头模式的仿真节拍（毫秒）。
const TICK_MS: u32 = 5;
/// 无头模式的自动演示间隔（毫秒），与板上 Demo 一致。
const AUTOPLAY_INTERVAL_MS: u32 = 500;
/// 无头模式默认推进的拍数。
const DEFAULT_STEPS: u32 = 40;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mut snapshot = None;
    let mut steps = DEFAULT_STEPS;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--snapshot" => {
                let path = args.next().ok_or("--snapshot needs a path")?;
                snapshot = Some(PathBuf::from(path));
            }
            "--steps" => steps = args.next().ok_or("--steps needs a count")?.parse()?,
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    set_font(&GLYPHS);
    let buffer: &'static mut [u8] =
        Box::leak(vec![0u8; Frame::buffer_len(WIDTH, HEIGHT)].into_boxed_slice());
    let mut ui = KkUi::new(&app::APP, buffer, WIDTH, HEIGHT);
    ui.init();
    app::reset(&mut ui, 0);

    match snapshot {
        Some(path) => headless(&mut ui, steps, &path),
        None => sim::run(
            sim::Options {
                title: "kk-ui demo",
                width: WIDTH,
                height: HEIGHT,
                scale: SCALE,
            },
            move |ctx| {
                // 库不拥有时钟：一帧的耗时由应用测好再喂进统计，「计时」页才有数字看。
                let started = Instant::now();
                ui.update(
                    ctx.now,
                    Input {
                        keys: ctx.keys,
                        encoder_delta: 0,
                    },
                );
                app::update(&mut ui, ctx.now);
                app::process_events(&mut ui);
                if ui.take_frame_ready() {
                    let micros = started.elapsed().as_micros().min(u32::MAX as u128) as u32;
                    ui.record_stage(Stage::Update, micros);
                    ui.record_frame(micros);
                }
                ctx.show(ui.frame());
            },
        ),
    }
}

/// 无头模式：让 Demo 自己按 `Autoplay` 走 `steps` 拍，然后存一张 PNG。
fn headless(ui: &mut KkUi<'_>, steps: u32, path: &Path) -> Result<(), Box<dyn Error>> {
    let mut autoplay = app::Autoplay::new();
    let mut now = 0;
    // 先送一拍空输入，把去抖状态机的初始电平记为松开，首拍按键才不会被吞。
    ui.update(
        now,
        Input {
            keys: 0,
            encoder_delta: 0,
        },
    );
    now += TICK_MS;
    for _ in 0..steps {
        let (keys, encoder) = autoplay.next_key(ui);
        let until = now + KEY_HOLD_MS;
        let mut encoder = encoder;
        for _ in 0..AUTOPLAY_INTERVAL_MS / TICK_MS {
            let held = if keys != 0 && now < until { keys } else { 0 };
            let started = Instant::now();
            ui.update(
                now,
                Input {
                    keys: held,
                    encoder_delta: encoder,
                },
            );
            // 编码器增量是一次性事件，只在这一拍送出去。
            encoder = 0;
            app::update(ui, now);
            app::process_events(ui);
            if ui.take_frame_ready() {
                let micros = started.elapsed().as_micros().min(u32::MAX as u128) as u32;
                ui.record_stage(Stage::Update, micros);
                ui.record_frame(micros);
            }
            now += TICK_MS;
        }
    }
    sim::save_png(ui.frame(), SCALE, path)
}
