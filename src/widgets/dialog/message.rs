//! 消息框弹窗：正文 + 单个确定键。

use super::OverlayType;
use crate::model::{EventId, InputAction, InputEvent};
use crate::ui::{Runtime, Status};
use crate::widgets::marquee;

/// 打开消息框。
pub(crate) fn open(rt: &mut Runtime, text: &'static str, event: EventId, now: u32) -> Status {
    super::begin(rt, OverlayType::Message, None, text, event, now)
}

/// 处理输入：确定时入队事件并关闭。
pub(crate) fn input(rt: &mut Runtime, event: InputEvent, now: u32) {
    if event.action == InputAction::Ok && super::event_or_reject(rt, rt.overlay.event) {
        super::close(rt, now);
    }
}

/// 绘制标题、正文与确定键。
pub(crate) fn draw(rt: &mut Runtime<'_>, layout: &super::Layout) {
    super::draw_title(rt, layout, rt.app.texts.message_title);
    if marquee::title(
        &mut rt.frame,
        &mut rt.dialog_body_marquee[0],
        rt.last_update,
        8 + layout.dx,
        112,
        23 + layout.dy,
        rt.overlay.text,
    ) {
        rt.dirty = true;
    }
    super::draw_buttons(rt, layout, false);
}
