//! 开关编辑器弹窗：关/开文字与滑动滑块。

use super::{OverlayType, Row};
use crate::model::{BoolBinding, EVENT_NONE, InputEvent, InputSource};
use crate::ui::{Q12_ONE, Runtime, Status};
use crate::widgets::{self, utils};

/// 取覆盖层里的开关绑定。
fn binding(rt: &Runtime) -> &'static BoolBinding {
    match rt.overlay.row {
        Some(Row::Bool(binding)) => binding,
        _ => panic!("overlay without bool binding"),
    }
}

/// 打开开关编辑器。
pub(crate) fn open(rt: &mut Runtime, entry: &'static BoolBinding, now: u32) -> Status {
    let value = i32::from(entry.value.get());
    let status = super::begin(
        rt,
        OverlayType::Bool,
        Some(Row::Bool(entry)),
        "",
        EVENT_NONE,
        now,
    );
    if status == Status::Ok {
        rt.overlay.draft = value;
        rt.overlay.original = value;
        rt.overlay.previous = value;
        super::snap_focus(rt);
    }
    status
}

/// 改值：开关没有方向语义，任意方向都翻转草稿。
pub(crate) fn change(rt: &mut Runtime, event: InputEvent, now: u32) {
    // 长按重复与偶数步不处理，避免自激振荡。
    if event.source == InputSource::Repeat || event.steps & 1 == 0 {
        return;
    }
    let next = i32::from(rt.overlay.draft == 0);
    let increase = next != 0;
    super::apply_value(rt, next, increase, now);
}

/// 提交编辑器结果。
pub(crate) fn commit(rt: &mut Runtime, now: u32) {
    let entry = binding(rt);
    let draft = rt.overlay.draft;
    if draft != rt.overlay.original {
        if !super::event_or_reject(rt, entry.changed_event) {
            return;
        }
        entry.value.set(draft != 0);
    }
    super::close(rt, now);
}

/// 开关本体的宽度（像素）。
const SWITCH_WIDTH: i16 = 32;
/// 开关与两侧文字之间的空隙（像素）。
const SWITCH_GAP: i16 = 4;
/// 焦点框相对开关组左右各留的空白（像素）。
const GROUP_INSET: i16 = 2;
/// 弹窗内容区的宽度（像素）。
const CONTENT_WIDTH: i16 = 122;

/// 关 / 开关 / 开 三段的横向布局：关的左边、开关的左边、开的左边与整组宽度。
///
/// 三段等空隙，整组在内容区里居中，两边各留一段余量；词长跟着语言变，布局也跟着重算。
fn value_layout(rt: &Runtime) -> (i16, i16, i16, i16) {
    let off = rt.frame.text_width(rt.app.texts.off_text.get()) as i16;
    let on = rt.frame.text_width(rt.app.texts.on_text.get()) as i16;
    let group = off + SWITCH_GAP + SWITCH_WIDTH + SWITCH_GAP + on;
    let left = ((CONTENT_WIDTH - group) / 2).max(2);
    let switch_x = left + off + SWITCH_GAP;
    let on_x = switch_x + SWITCH_WIDTH + SWITCH_GAP;
    (left, switch_x, on_x, group)
}

/// 开关组的横向范围：左边与宽度，供焦点框对齐。
pub(crate) fn value_rect(rt: &Runtime) -> (i16, i16) {
    let (left, _, _, group) = value_layout(rt);
    (left - GROUP_INSET, group + GROUP_INSET * 2)
}

/// 绘制标题、开关与按钮。
pub(crate) fn draw(rt: &mut Runtime<'_>, layout: &super::Layout) {
    super::draw_title(rt, layout, binding(rt).title);
    draw_value(rt, layout);
    super::draw_buttons(rt, layout, true);
}

/// 开关编辑器：关/开文字与滑块。
fn draw_value(rt: &mut Runtime<'_>, layout: &super::Layout) {
    let (left, switch_x, on_x, _) = value_layout(rt);
    let off_text = rt.app.texts.off_text.get();
    let on_text = rt.app.texts.on_text.get();
    let off_width = rt.frame.text_width(off_text);
    let on_width = rt.frame.text_width(on_text);
    let on = rt.overlay.draft != 0;
    let progress = if rt.overlay.value_moving {
        rt.overlay.value_q12
    } else {
        Q12_ONE
    };
    utils::draw_centered(
        &mut rt.frame,
        left + layout.dx,
        21 + layout.dy,
        off_width,
        off_text,
    );
    utils::draw_centered(
        &mut rt.frame,
        on_x + layout.dx,
        21 + layout.dy,
        on_width,
        on_text,
    );
    widgets::draw_switch(
        &mut rt.frame,
        switch_x + layout.dx,
        22 + layout.dy,
        SWITCH_WIDTH as u16,
        14,
        on,
        progress,
    );
}
