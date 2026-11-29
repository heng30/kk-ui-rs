//! 设置项落盘：库只出字节，flash / NVS 由应用负责。
//!
//! 一条设置由 [`SettingDesc`] 描述：怎么序列化、怎么校验并应用、缺数据时用什么。库记住
//! 每条的状态（干净 / 待写 / 写坏了），`save_settings` 只写待写的那些，应用返回
//! [`WriteOutcome::Unchanged`] 时库直接当成功——等值写入不碰 flash 寿命。

use super::{Runtime, Status};

/// 一条设置序列化后的字节上限。
pub const SETTING_BUF_LEN: usize = 32;
/// 能登记的设置条数上限。
pub const SETTING_SLOTS: usize = 8;

/// 一条设置的落盘描述，放在应用的常量表里。
pub struct SettingDesc {
    /// 落盘键，由应用自己解释（NVS 名字、flash 偏移都可以）。
    pub key: u8,
    /// 把当前值写进缓冲，返回写入的字节数；超过缓冲长度的部分由库丢弃。
    pub save: fn(&mut [u8]) -> usize,
    /// 校验并应用一段字节，返回是否接受。返回 `false` 时库会改喂 [`SettingDesc::default`]。
    pub load: fn(&[u8]) -> bool,
    /// 没有存档或存档无效时使用的默认字节。
    pub default: &'static [u8],
}

/// 应用写一条设置的结果。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WriteOutcome {
    /// 已写进存储。
    Written,
    /// 内容和存储里的一样，没有真写。
    Unchanged,
    /// 写失败（驱动报错、空间不足等）。
    Failed,
}

/// 一条设置的落盘状态。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SettingState {
    /// 内存与存储一致。
    #[default]
    Clean,
    /// 内存改过、还没落盘。
    Pending,
    /// 上次写入失败；`protected` 为真时连自动保存也会跳过它。
    Failed {
        /// 是否正在保护这份数据不被覆盖。
        protected: bool,
    },
}

impl Runtime<'_> {
    /// 登记设置表并逐条读取；缺数据或校验失败时改用默认值并标成待写。
    ///
    /// `read` 拿到键与一块可写缓冲，返回实际字节数；没有存档就返回 `None`。
    pub fn load_settings(
        &mut self,
        descs: &'static [SettingDesc],
        mut read: impl FnMut(u8, &mut [u8]) -> Option<usize>,
    ) -> Status {
        if descs.len() > SETTING_SLOTS {
            return Status::InvalidArgument;
        }
        self.settings = descs;
        self.setting_count = descs.len() as u8;
        self.setting_states = [SettingState::Clean; SETTING_SLOTS];
        let mut buffer = [0u8; SETTING_BUF_LEN];
        for (index, desc) in descs.iter().enumerate() {
            let accepted = match read(desc.key, &mut buffer) {
                Some(len) if len <= SETTING_BUF_LEN => (desc.load)(&buffer[..len]),
                _ => false,
            };
            if !accepted {
                (desc.load)(desc.default);
                self.setting_states[index] = SettingState::Pending;
            }
        }
        Status::Ok
    }

    /// 登记过的设置条数。
    pub fn setting_count(&self) -> usize {
        self.setting_count as usize
    }

    /// 一条设置当前的状态；键不存在时为 `None`。
    pub fn setting_state(&self, key: u8) -> Option<SettingState> {
        let index = self.setting_index(key)?;
        Some(self.setting_states[index])
    }

    /// 把全部设置标成待写，下次 [`Runtime::save_settings`] 会重新落盘。
    pub fn mark_settings_dirty(&mut self) {
        for index in 0..self.setting_count as usize {
            if matches!(
                self.setting_states[index],
                SettingState::Failed { protected: true }
            ) {
                continue;
            }
            self.setting_states[index] = SettingState::Pending;
        }
    }

    /// 保护一条设置：之后即使 [`Runtime::mark_settings_dirty`] 也不会写它。
    ///
    /// 存档版本不认识、需要人工迁移时用它，避免自动保存把旧数据盖掉。
    pub fn protect_setting(&mut self, key: u8) -> Status {
        let Some(index) = self.setting_index(key) else {
            return Status::InvalidArgument;
        };
        self.setting_states[index] = SettingState::Failed { protected: true };
        Status::Ok
    }

    /// 把待写的设置依次写出去；任一条失败时返回 [`Status::Unsupported`]。
    pub fn save_settings(&mut self, mut write: impl FnMut(u8, &[u8]) -> WriteOutcome) -> Status {
        let mut buffer = [0u8; SETTING_BUF_LEN];
        let mut status = Status::Ok;
        let count = self.setting_count as usize;
        for index in 0..count {
            if self.setting_states[index] != SettingState::Pending {
                continue;
            }
            let desc = &self.settings[index];
            let len = (desc.save)(&mut buffer).min(SETTING_BUF_LEN);
            self.setting_states[index] = match write(desc.key, &buffer[..len]) {
                WriteOutcome::Written | WriteOutcome::Unchanged => SettingState::Clean,
                WriteOutcome::Failed => {
                    status = Status::Unsupported;
                    SettingState::Failed { protected: false }
                }
            };
        }
        status
    }

    /// 键对应的表项下标。
    fn setting_index(&self, key: u8) -> Option<usize> {
        self.settings[..self.setting_count as usize]
            .iter()
            .position(|desc| desc.key == key)
    }
}
