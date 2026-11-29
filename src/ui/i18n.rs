//! 双语文案与全局语言。
//!
//! 文案在编译期就成对写死（英文 + 中文），运行时只有一个全局 [`Locale`]。用
//! [`Phrase`] 构造的 [`Text`][crate::Text] 在绘制时才取当前语言，所以切语言不需要
//! 逐个改文案，标脏整屏重画一次就够。

use crate::model::Shared;

/// 当前语言，进程内唯一。
static LOCALE: Shared<Locale> = Shared::new(Locale::En);

/// 界面语言。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Locale {
    /// 英文。
    #[default]
    En,
    /// 中文。
    Zh,
}

impl Locale {
    /// 稳定短名，便于日志输出。
    pub fn as_str(self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Zh => "zh",
        }
    }
}

/// 一条双语文案。
#[derive(Clone, Copy)]
pub struct Phrase {
    /// 英文。
    en: &'static str,
    /// 中文。
    zh: &'static str,
}

impl Phrase {
    /// 由两种语言的字面量构造。
    pub const fn new(en: &'static str, zh: &'static str) -> Self {
        Self { en, zh }
    }

    /// 两种语言用同一条：给不分语言的文案（符号、型号、测试数据）用。
    pub const fn same(text: &'static str) -> Self {
        Self::new(text, text)
    }

    /// 当前语言下的那一条。
    pub fn get(&self) -> &'static str {
        self.pick(locale())
    }

    /// 按语言取文案；目前只有两档，非英文都取中文。
    pub const fn pick(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::En => self.en,
            Locale::Zh => self.zh,
        }
    }

    /// 英文原文。
    pub const fn en(&self) -> &'static str {
        self.en
    }

    /// 中文原文。
    pub const fn zh(&self) -> &'static str {
        self.zh
    }
}

/// 当前语言。
pub fn locale() -> Locale {
    LOCALE.get()
}

/// 直接设置语言；库内部用 [`KkUi::set_locale`][crate::KkUi::set_locale] 顺带标脏重画。
pub fn set_locale(locale: Locale) {
    LOCALE.set(locale);
}
