//! 可复用组件：图元与弹窗。
//!
//! 一个组件一个文件，全部只依赖 [`crate::gfx::Frame`]；复合组件（弹窗）自带子目录，
//! 由子目录的 `mod.rs` 会话状态与分发，具体弹窗按类型分文件。

mod flip;
mod focus;
mod progress_bar;
mod scrollbar;
mod shadow;
mod switch;
mod tab_bar;

pub mod dialog;
pub mod icons;
pub mod pages;

pub(crate) mod chip;
pub(crate) mod marquee;
pub(crate) mod roll;
pub(crate) mod toggle;
pub(crate) mod utils;

pub use flip::{FLIP_MAX, FLIP_MS, Flip, FlipStyle};
pub use focus::draw_focus;
pub use icons::{
    StrokeIcon, draw_battery, draw_caret, draw_chevron, draw_close, draw_spinner, draw_stroke_icon,
    draw_wifi, draw_xbm,
};
pub use progress_bar::draw_progress_bar;
pub use scrollbar::Scrollbar;
pub use shadow::draw_drop_shadow;
pub use switch::draw_switch;
pub use tab_bar::{TAB_INDICATOR_MS, TabBar, draw_tab_bar};

#[cfg(feature = "anim-icons")]
pub mod anim_icons;

#[cfg(feature = "anim-icons")]
pub use anim_icons::{AnimIcon, IconSize, draw_anim_icon, draw_anim_icon_at};
