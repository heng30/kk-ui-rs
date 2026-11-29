//! 确认框弹窗：正文 + 取消/确定，上下键在两个按钮间切换。

use super::{DialogFocus, OverlayType, Row};
use crate::model::{ConfirmDesc, EVENT_NONE, InputAction, InputEvent};
use crate::ui::{Runtime, Status};
use crate::widgets::marquee;

/// 取覆盖层里的确认框描述。
fn desc(rt: &Runtime) -> &'static ConfirmDesc {
    match rt.overlay.row {
        Some(Row::Confirm(desc)) => desc,
        _ => panic!("overlay without confirm"),
    }
}

/// 打开确认框。
pub(crate) fn open(rt: &mut Runtime, entry: &'static ConfirmDesc, now: u32) -> Status {
    super::begin(
        rt,
        OverlayType::Confirm,
        Some(Row::Confirm(entry)),
        entry.text.get(),
        EVENT_NONE,
        now,
    )
}

/// 处理输入：确定执行当前焦点、上下键在两个按钮间切换。
pub(crate) fn input(rt: &mut Runtime, event: InputEvent, now: u32) {
    if event.action == InputAction::Ok {
        action(rt, now);
    } else {
        let focus = if rt.overlay.focus_mode == DialogFocus::Cancel {
            DialogFocus::Confirm
        } else {
            DialogFocus::Cancel
        };
        super::set_focus(rt, focus, now);
    }
}

/// 执行确认框当前焦点对应的动作。
fn action(rt: &mut Runtime, now: u32) {
    let desc = desc(rt);
    let event = if rt.overlay.focus_mode == DialogFocus::Confirm {
        desc.confirmed_event
    } else {
        desc.cancelled_event
    };
    if super::event_or_reject(rt, event) {
        super::close(rt, now);
    }
}

/// 绘制正文与按钮。
pub(crate) fn draw(rt: &mut Runtime<'_>, layout: &super::Layout) {
    draw_body(rt, layout);
    super::draw_buttons(rt, layout, true);
}

/// 正文，按 `\n` 分两行居中；放不下时逐行横向滚动。
fn draw_body(rt: &mut Runtime<'_>, layout: &super::Layout) {
    let (dx, dy) = (layout.dx, layout.dy);
    match rt.overlay.text.split_once('\n') {
        Some((first, second)) => {
            draw_line(rt, 0, 10 + dx, 4 + dy, 108, first);
            draw_line(rt, 1, 10 + dx, 20 + dy, 108, second);
        }
        None => draw_line(rt, 0, 10 + dx, 13 + dy, 108, rt.overlay.text),
    }
}

/// 画正文的一行：放得下居中，放不下就滚。
fn draw_line(rt: &mut Runtime<'_>, index: usize, x: i16, y: i16, width: i16, text: &str) {
    if marquee::title(
        &mut rt.frame,
        &mut rt.dialog_body_marquee[index],
        rt.last_update,
        x,
        width,
        y,
        text,
    ) {
        rt.dirty = true;
    }
}
