//! 自绘页导航：Custom ↔ Custom 互跳、互跳后返回、跳到当前页、转场期间的改道与反向、弹窗期间的导航。

use kk_ui::{
    App, CustomPageHandler, Frame, Input, KEY_OK, KkUi, PageRoute, Phrase, Runtime, Shared, Status,
    Texts,
};

const WIDTH: i16 = 64;
const HEIGHT: i16 = 32;

/// 事件序列，每 3 bit 一个新事件，低位最新：1/2 是 A 进/出，3/4 是 B 进/出，5/6 是 C 进/出。
static SEQ: Shared<u32> = Shared::new(0);

/// 两个用例共用 `SEQ`，并行跑会互相污染，用锁串起来并清零。
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn exclusive() -> std::sync::MutexGuard<'static, ()> {
    let guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
    SEQ.set(0);
    guard
}

fn push(kind: u32) {
    SEQ.set((SEQ.get() << 3) | kind);
}

/// 当前页面是否就是这条路由。
fn at(ui: &KkUi<'_>, route: &'static PageRoute) -> bool {
    ui.current_page()
        .is_some_and(|current| core::ptr::eq(current, route))
}

/// 把事件编号按发生顺序拼成期望的序列值。
fn seq(events: &[u32]) -> u32 {
    events.iter().fold(0, |acc, &kind| (acc << 3) | kind)
}

struct PageA;
struct PageB;
struct PageC;

impl CustomPageHandler for PageA {
    fn on_enter(&self, _ui: &mut Runtime<'_>, _page: &'static PageRoute) {
        push(1);
    }

    fn on_leave(&self, _ui: &mut Runtime<'_>, _page: &'static PageRoute) {
        push(2);
    }
}

impl CustomPageHandler for PageB {
    fn on_enter(&self, _ui: &mut Runtime<'_>, _page: &'static PageRoute) {
        push(3);
    }

    fn on_leave(&self, _ui: &mut Runtime<'_>, _page: &'static PageRoute) {
        push(4);
    }
}

impl CustomPageHandler for PageC {
    fn on_enter(&self, _ui: &mut Runtime<'_>, _page: &'static PageRoute) {
        push(5);
    }

    fn on_leave(&self, _ui: &mut Runtime<'_>, _page: &'static PageRoute) {
        push(6);
    }
}

static HANDLER_A: PageA = PageA;
static HANDLER_B: PageB = PageB;
static HANDLER_C: PageC = PageC;
static ROUTE_A: PageRoute = PageRoute::Custom(&HANDLER_A);
static ROUTE_B: PageRoute = PageRoute::Custom(&HANDLER_B);
static ROUTE_C: PageRoute = PageRoute::Custom(&HANDLER_C);
static ROUTES: [&PageRoute; 3] = [&ROUTE_A, &ROUTE_B, &ROUTE_C];
static APP: App = App {
    root_page: &ROUTE_A,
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

/// 一块 `'static` 帧缓冲 + 单调时钟，方便连着一串操作。
struct Rig {
    ui: KkUi<'static>,
    now: u32,
}

impl Rig {
    fn new() -> Self {
        let buffer: &'static mut [u8] =
            Box::leak(vec![0u8; Frame::buffer_len(WIDTH, HEIGHT)].into_boxed_slice());
        let mut ui = KkUi::new(&APP, buffer, WIDTH, HEIGHT);
        assert_eq!(ui.init(), Status::Ok);
        Self { ui, now: 0 }
    }

    fn step(&mut self, keys: u8) {
        self.now += 5;
        assert_eq!(
            self.ui.update(
                self.now,
                Input {
                    keys,
                    encoder_delta: 0,
                }
            ),
            Status::Ok
        );
    }

    /// 按下并松开一次按键，再空转到动画跑完。
    fn press(&mut self, keys: u8) {
        for _ in 0..8 {
            self.step(keys);
        }
        for _ in 0..70 {
            self.step(0);
        }
    }

    /// 导航并把转场推到结束；`now` 不变时第二次导航才是 `Busy` 的判据。
    fn navigate_to(&mut self, page: &'static PageRoute) -> Status {
        let status = self.ui.navigate_to(page, self.now);
        for _ in 0..70 {
            self.step(0);
        }
        status
    }

    fn navigate_back(&mut self) -> Status {
        let status = self.ui.navigate_back(self.now);
        for _ in 0..70 {
            self.step(0);
        }
        status
    }
}

#[test]
fn custom_pages_navigate_both_ways() {
    let _guard = exclusive();
    let mut rig = Rig::new();
    assert_eq!(SEQ.get(), seq(&[1]), "root page enters on init");

    // 跳到当前页：不转场、不压栈、不触发回调。
    assert_eq!(rig.navigate_to(&ROUTE_A), Status::Ok);
    assert!(at(&rig.ui, &ROUTE_A));
    assert_eq!(SEQ.get(), seq(&[1]), "same page must not fire callbacks");
    assert_eq!(rig.navigate_back(), Status::NotAllowed, "stack stays empty");

    // A → B：先离开旧页再进入新页。
    assert_eq!(rig.navigate_to(&ROUTE_B), Status::Ok);
    assert!(at(&rig.ui, &ROUTE_B));
    assert_eq!(SEQ.get(), seq(&[1, 2, 3]), "leave A then enter B");

    // 返回 A：B 离开、A 重新进入。
    assert_eq!(rig.navigate_back(), Status::Ok);
    assert!(at(&rig.ui, &ROUTE_A));
    assert_eq!(SEQ.get(), seq(&[1, 2, 3, 4, 1]), "leave B then enter A");
}

#[test]
fn navigation_during_a_transition_waits_for_it_to_end() {
    let _guard = exclusive();
    let mut rig = Rig::new();

    // A → B 的转场还没播完就要去 C：不打断当前转场，等它播完再走。
    assert_eq!(rig.ui.navigate_to(&ROUTE_B, rig.now), Status::Ok);
    assert_eq!(rig.ui.navigate_to(&ROUTE_C, rig.now), Status::Ok);
    assert!(
        at(&rig.ui, &ROUTE_B),
        "the running transition is not abandoned"
    );
    assert_eq!(SEQ.get(), seq(&[1]), "no callback fires before the flush");
    for _ in 0..140 {
        rig.step(0);
    }
    assert!(at(&rig.ui, &ROUTE_C), "the pending target runs afterwards");
    assert_eq!(SEQ.get(), seq(&[1, 2, 3, 4, 5]), "A out, B in/out, C in");
}

#[test]
fn navigating_back_to_the_outgoing_page_reverses_the_transition() {
    let _guard = exclusive();
    let mut rig = Rig::new();

    assert_eq!(rig.ui.navigate_to(&ROUTE_B, rig.now), Status::Ok);
    for _ in 0..4 {
        rig.step(0);
    }
    // 目标是正在退出的 A：原地反向，不重启动画，当前页立刻翻回去。
    assert_eq!(rig.ui.navigate_to(&ROUTE_A, rig.now), Status::Ok);
    assert!(at(&rig.ui, &ROUTE_A));
    for _ in 0..70 {
        rig.step(0);
    }
    assert!(at(&rig.ui, &ROUTE_A), "the reversed transition lands on A");
    assert_eq!(SEQ.get(), seq(&[1, 2, 3, 4, 1]), "B out, A in again");
    assert_eq!(
        rig.ui.navigate_back(rig.now),
        Status::NotAllowed,
        "the reversed push is rolled back off the stack"
    );
}

#[test]
fn dialogs_block_navigation() {
    let _guard = exclusive();
    let mut rig = Rig::new();

    assert_eq!(rig.navigate_to(&ROUTE_B), Status::Ok);
    assert_eq!(SEQ.get(), seq(&[1, 2, 3]));

    // 弹窗打开期间不许导航，也不许把按键漏给自绘页。
    assert_eq!(rig.ui.show_message("hi", 0), Status::Ok);
    assert!(rig.ui.dialog_open());
    assert_eq!(rig.ui.navigate_to(&ROUTE_A, rig.now), Status::Busy);
    assert_eq!(rig.ui.navigate_back(rig.now), Status::Busy);
    assert!(at(&rig.ui, &ROUTE_B));
    rig.press(KEY_OK);
    assert!(!rig.ui.dialog_open(), "OK closes the message box");
    assert_eq!(
        SEQ.get(),
        seq(&[1, 2, 3]),
        "dialog input must not reach the page"
    );

    // 弹窗关掉后互跳照常。
    assert_eq!(rig.navigate_to(&ROUTE_A), Status::Ok);
    assert!(at(&rig.ui, &ROUTE_A));
    assert_eq!(SEQ.get(), seq(&[1, 2, 3, 4, 1]));
}
