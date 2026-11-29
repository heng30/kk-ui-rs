//! 导航栈与页面切换动画。

use super::{PAGE_MS, PageState, Runtime, Status};
use crate::model::{PageRoute, PageType};
use crate::widgets::{dialog, pages};

/// 导航栈深度上限。
pub(super) const NAV_DEPTH: usize = 8;

/// 页面切换与弹窗开合的视觉效果。
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum TransitionKind {
    /// 旧页滑动让位、新页从侧边进；弹窗上下向中间收拢与展开。
    #[default]
    Slide,
    /// 两页用互补抖动交错淡入淡出；弹窗几何不动，整块按抖动掩码显影。
    Fade,
}

/// 转场期间改的导航目标，等这一次转场播完再执行。
#[derive(Clone, Copy, Default)]
pub(super) enum PendingNav {
    /// 没有待办。
    #[default]
    None,
    /// 转场结束后进入这一页。
    Page(&'static PageRoute),
    /// 转场结束后返回上一页。
    Back,
}

/// 页面切换动画。
#[derive(Clone, Copy, Default)]
pub(super) struct PageTransition {
    /// 正在退出页面的状态快照。
    pub(super) outgoing: PageState,
    /// 动画开始的时戳。
    pub(super) started: u32,
    /// 是否正在播放。
    pub(super) active: bool,
    /// 是返回还是进入，决定两页的滑动方向。
    pub(super) reverse: bool,
    /// 视觉效果。
    pub(super) kind: TransitionKind,
}

impl<'a> Runtime<'a> {
    /// 启动页面切换动画，并吞掉切换期间仍按住的按键。
    fn start_transition(&mut self, outgoing: PageState, reverse: bool, now: u32) {
        let mut stable = 0u8;
        for (index, key) in self.keys.iter().enumerate() {
            if key.stable {
                stable |= 1 << index;
            }
        }
        self.blocked_keys |= stable;
        let leave_custom = outgoing.page.map(PageRoute::kind) == Some(PageType::Custom);
        self.transition = PageTransition {
            outgoing,
            started: now,
            active: true,
            reverse,
            kind: self.transition_kind,
        };
        if leave_custom {
            self.leave_custom = outgoing.page;
        }
        self.dirty = true;
    }

    /// 进入页面。
    ///
    /// 转场中调用不会失败：目标是正在退出的那一页时把这次转场原地反向（进度接上，
    /// 不重启动画），其它目标记下来等这次转场结束再走。
    pub fn navigate_to(&mut self, page: &'static PageRoute, now: u32) -> Status {
        if dialog::dialog_active(self) {
            return Status::Busy;
        }
        if self.transition.active {
            if self
                .transition
                .outgoing
                .page
                .is_some_and(|out| core::ptr::eq(out, page))
            {
                return self.reverse_transition(now);
            }
            self.pending = PendingNav::Page(page);
            return Status::Ok;
        }
        if self
            .current
            .page
            .is_some_and(|current| core::ptr::eq(current, page))
        {
            return Status::Ok;
        }
        if self.stack_count as usize >= NAV_DEPTH {
            self.record_error(Status::NavigationFull, self.current.page, 0);
            self.reject_flash = 2;
            self.dirty = true;
            return Status::NavigationFull;
        }
        let outgoing = self.current;
        self.stack[self.stack_count as usize] = outgoing;
        self.stack_count += 1;
        let state = self.reset_page_state(page);
        self.current = state;
        self.home_anim.active = false;
        self.list_anim.active = false;
        self.start_transition(outgoing, false, now);
        if matches!(page, PageRoute::Custom(_)) {
            self.enter_custom = Some(page);
        }
        Status::Ok
    }

    /// 返回上一页。转场中的语义与 [`Runtime::navigate_to`] 相同。
    pub fn navigate_back(&mut self, now: u32) -> Status {
        if dialog::dialog_active(self) {
            return Status::Busy;
        }
        if self.transition.active {
            let target = if self.stack_count == 0 {
                None
            } else {
                self.stack[self.stack_count as usize - 1].page
            };
            if target.is_some_and(|target| {
                self.transition
                    .outgoing
                    .page
                    .is_some_and(|out| core::ptr::eq(out, target))
            }) {
                return self.reverse_transition(now);
            }
            self.pending = PendingNav::Back;
            return Status::Ok;
        }
        if self.stack_count == 0 {
            return Status::NotAllowed;
        }
        let outgoing = self.current;
        self.stack_count -= 1;
        self.current = self.stack[self.stack_count as usize];
        if self.current_page_type() == PageType::Menu {
            let mut current = self.current;
            pages::menu_repair_focus(self, &mut current);
            self.current = current;
        }
        self.home_anim.active = false;
        self.list_anim.active = false;
        self.start_transition(outgoing, true, now);
        if self.current_page_type() == PageType::Custom {
            self.enter_custom = self.current.page;
        }
        Status::Ok
    }

    /// 把当前这次转场反向：进出两页对调，进度按已播时长镜像，不重新开始。
    fn reverse_transition(&mut self, now: u32) -> Status {
        let elapsed = now.wrapping_sub(self.transition.started).min(PAGE_MS);
        let previous = self.current;
        let target = self.transition.outgoing;
        if self.transition.reverse {
            // 原本在返回：把当前页重新压回栈里。
            if self.stack_count as usize >= NAV_DEPTH {
                self.record_error(Status::NavigationFull, target.page, 0);
                self.reject_flash = 2;
                self.dirty = true;
                return Status::NavigationFull;
            }
            self.stack[self.stack_count as usize] = previous;
            self.stack_count += 1;
        } else {
            if self.stack_count == 0 {
                return Status::NotAllowed;
            }
            self.stack_count -= 1;
        }
        self.current = target;
        self.transition.outgoing = previous;
        self.transition.reverse = !self.transition.reverse;
        self.transition.started = now.wrapping_sub(elapsed);
        self.home_anim.active = false;
        self.list_anim.active = false;
        self.leave_custom = None;
        self.enter_custom = None;
        if previous.page.map(PageRoute::kind) == Some(PageType::Custom) {
            self.leave_custom = previous.page;
        }
        if target.page.map(PageRoute::kind) == Some(PageType::Custom) {
            self.enter_custom = target.page;
        }
        self.dirty = true;
        Status::Ok
    }

    /// 转场结束后执行期间记下的导航目标。
    fn apply_pending_nav(&mut self, now: u32) {
        match core::mem::take(&mut self.pending) {
            PendingNav::None => {}
            PendingNav::Page(page) => {
                self.navigate_to(page, now);
            }
            PendingNav::Back => {
                self.navigate_back(now);
            }
        }
    }

    /// 页面切换动画推进。
    pub(crate) fn animate_navigation(&mut self, now: u32) {
        if !self.transition.active {
            return;
        }
        self.dirty = true;
        if now.wrapping_sub(self.transition.started) >= PAGE_MS {
            self.transition.active = false;
            self.apply_pending_nav(now);
        }
    }
}
