//! 宿主 ⇄ 载荷共享内存协议。布局必须与宿主 `wb-recolor` 完全一致（80 / 64 字节）。

use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};

pub const IPC_NAME: &str = "Local\\ShadeBar.Ipc.v1";
pub const IPC_MAGIC: u32 = 0x5342_5231;
pub const IPC_VERSION: u32 = 1;

pub const IPC_EXT_NAME: &str = "Local\\ShadeBar.Ipc.ext.v2";
pub const IPC_EXT_MAGIC: u32 = 0x5342_5832;
pub const IPC_EXT_VERSION: u32 = 1;
pub const IPC_PROTOCOL_V2: u32 = 0x0002_0000;

pub const STATUS_IDLE: i32 = 0;
pub const STATUS_READY: i32 = 1;
pub const STATUS_FAILED: i32 = 2;

pub const MASK_TIME: u32 = 1 << 0;
pub const MASK_DATE: u32 = 1 << 1;
pub const MASK_TRAY: u32 = 1 << 2;
pub const MASK_INDICATOR: u32 = 1 << 3;
pub const MASK_HOVER: u32 = 1 << 4;
pub const MASK_BORDER: u32 = 1 << 5;

pub const PROTOCOL_INDEX: usize = 5;
pub const PROBE_TRIGGER_INDEX: usize = 2;
pub const LABELS_INDEX: usize = 3;
pub const HOVER_COLOR_INDEX: usize = 4;
pub const GENERATION_INDEX: usize = 1;
pub const ACTIVE_INDEX: usize = 6;

#[repr(C)]
pub struct ShadeBarIpc {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    pub seq: AtomicI32,
    pub enabled: AtomicI32,
    pub shutdown: AtomicI32,
    pub heartbeat: AtomicI32,
    pub status: AtomicI32,
    pub tap_seq: AtomicI32,
    pub time_color: AtomicU32,
    pub date_color: AtomicU32,
    pub tray_glyph_color: AtomicU32,
    pub indicator_normal_color: AtomicU32,
    pub indicator_selected_color: AtomicU32,
    pub reserved: [AtomicU32; 7],
}

#[repr(C)]
pub struct ShadeBarIpcExt {
    pub magic: AtomicU32,
    pub version: AtomicU32,
    pub default_bg: AtomicU32,
    pub selected_bg: AtomicU32,
    pub attention_bg: AtomicU32,
    pub border_hover: AtomicU32,
    pub border_selected: AtomicU32,
    pub flags: AtomicU32,
    pub reserved: [AtomicU32; 8],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtColors {
    pub magic: u32,
    pub version: u32,
    pub default_bg: u32,
    pub selected_bg: u32,
    pub attention_bg: u32,
    pub border_hover: u32,
    pub border_selected: u32,
    pub flags: u32,
}

impl ExtColors {
    pub fn from_raw(raw: &ShadeBarIpcExt) -> Self {
        Self {
            magic: raw.magic.load(Ordering::Acquire),
            version: raw.version.load(Ordering::Acquire),
            default_bg: raw.default_bg.load(Ordering::Relaxed),
            selected_bg: raw.selected_bg.load(Ordering::Relaxed),
            attention_bg: raw.attention_bg.load(Ordering::Relaxed),
            border_hover: raw.border_hover.load(Ordering::Relaxed),
            border_selected: raw.border_selected.load(Ordering::Relaxed),
            flags: raw.flags.load(Ordering::Relaxed),
        }
    }

    pub fn border_on(&self) -> bool {
        (self.flags & 1) != 0
    }

    pub fn bg_gate_on(&self) -> bool {
        (self.flags & 2) != 0
    }
}

impl ShadeBarIpc {
    pub fn reserved_get(&self, index: usize) -> u32 {
        self.reserved[index].load(Ordering::SeqCst)
    }

    pub fn reserved_set(&self, index: usize, value: u32) {
        self.reserved[index].store(value, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, size_of};

    #[test]
    fn ipc_layout_matches_host() {
        assert_eq!(size_of::<ShadeBarIpc>(), 80);
        assert_eq!(align_of::<ShadeBarIpc>(), 4);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, magic), 0);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, seq), 8);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, enabled), 12);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, shutdown), 16);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, heartbeat), 20);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, status), 24);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, tap_seq), 28);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, time_color), 32);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, indicator_selected_color), 48);
        assert_eq!(core::mem::offset_of!(ShadeBarIpc, reserved), 52);
    }

    #[test]
    fn ipc_ext_layout_matches_host() {
        assert_eq!(size_of::<ShadeBarIpcExt>(), 64);
        assert_eq!(align_of::<ShadeBarIpcExt>(), 4);
        assert_eq!(core::mem::offset_of!(ShadeBarIpcExt, flags), 28);
        assert_eq!(core::mem::offset_of!(ShadeBarIpcExt, reserved), 32);
    }
}
