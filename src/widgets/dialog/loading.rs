//! 加载弹窗：转圈指示器加一行文案，纯展示，只由应用调用 `hide_loading` 关闭。

use super::OverlayType;
use crate::model::EVENT_NONE;
use crate::ui::{Runtime, Status};
use crate::widgets::{draw_spinner, marquee};

/// 指示器在每个点上停留的毫秒数，8 点转一圈约 1 秒。
const STEP_MS: u32 = 120;

/// 打开加载弹窗。
pub(crate) fn open(rt: &mut Runtime, text: &'static str, now: u32) -> Status {
    super::begin(rt, OverlayType::Loading, None, text, EVENT_NONE, now)
}

/// 加载弹窗是否正打开。
pub(crate) fn is_open(rt: &Runtime) -> bool {
    rt.overlay.kind == OverlayType::Loading
}

/// 绘制指示器与文案。
pub(crate) fn draw(rt: &mut Runtime<'_>, layout: &super::Layout) {
    let width = super::dialog_width(rt);
    let cx = layout.dx + width / 2;
    let cy = layout.dy + 17;
    let step = rt
        .last_update
        .wrapping_sub(rt.overlay.phase_started)
        .wrapping_div(STEP_MS)
        % 8;
    draw_spinner(&mut rt.frame, cx, cy, 10, step as u8);
    if marquee::title(
        &mut rt.frame,
        &mut rt.dialog_marquee,
        rt.last_update,
        layout.dx + super::LOADING_PAD,
        width - super::LOADING_PAD * 2,
        layout.dy + 32,
        rt.overlay.text,
    ) {
        rt.dirty = true;
    }
}
