//! 全局状态：跨线程原子量 + UI 线程独占状态 + 受互斥锁保护的视觉树。

use std::cell::UnsafeCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use windows::Win32::Foundation::HANDLE;

use crate::abi::*;
use crate::ipc::{ShadeBarIpc, ShadeBarIpcExt};

pub struct SyncCell<T>(UnsafeCell<T>);
unsafe impl<T> Sync for SyncCell<T> {}

impl<T> SyncCell<T> {
    pub const fn new(v: T) -> Self {
        Self(UnsafeCell::new(v))
    }
    #[inline]
    pub fn get(&self) -> *mut T {
        self.0.get()
    }
}

// ---------------------------------------------------------------- 跨线程原子状态

pub static DIAG: SyncCell<Option<IXamlDiagnostics>> = SyncCell::new(None);
pub static VTS3: SyncCell<Option<IVisualTreeService3>> = SyncCell::new(None);
pub static VTS2: SyncCell<Option<IVisualTreeService2>> = SyncCell::new(None);
pub static TAP_RAW: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(core::ptr::null_mut());

pub static IPC: AtomicPtr<ShadeBarIpc> = AtomicPtr::new(core::ptr::null_mut());
pub static IPC_EXT: AtomicPtr<ShadeBarIpcExt> = AtomicPtr::new(core::ptr::null_mut());

pub static ADVISED: AtomicBool = AtomicBool::new(false);
pub static DIRTY: AtomicBool = AtomicBool::new(true);
pub static URGENT: AtomicBool = AtomicBool::new(false);
pub static APPLIED: AtomicI32 = AtomicI32::new(0);
pub static TOUCHED: AtomicBool = AtomicBool::new(false);
pub static CLEAR_ON_ADD: AtomicBool = AtomicBool::new(false);
pub static SET_SITE_TID: AtomicU32 = AtomicU32::new(0);
pub static CONN_NO: AtomicI32 = AtomicI32::new(0);
pub static RECONNECTING: AtomicBool = AtomicBool::new(false);
pub static GENERATION: AtomicU32 = AtomicU32::new(0);
pub static PULSE_N: AtomicI32 = AtomicI32::new(0);
pub static HIDE_LABELS: AtomicI32 = AtomicI32::new(0);
pub static ACTIVE_MASK: AtomicU32 = AtomicU32::new(0);
pub static DUMP_ALL: AtomicBool = AtomicBool::new(false);
pub static DUMP_SEEN: AtomicI32 = AtomicI32::new(0);
pub static ADD_TOTAL: AtomicI32 = AtomicI32::new(0);
pub static ADD_IND_TOTAL: AtomicI32 = AtomicI32::new(0);
pub static ADD_TICKER: AtomicI32 = AtomicI32::new(0);
pub static CHEVRON_ADDS: AtomicI32 = AtomicI32::new(0);
pub static CHEVRON_REMOVES: AtomicI32 = AtomicI32::new(0);
pub static CHEVRON_DUMPED: AtomicBool = AtomicBool::new(false);

pub static ADVISED_EVENT: AtomicUsize = AtomicUsize::new(0);
pub static UI_DONE_EVENT: AtomicUsize = AtomicUsize::new(0);

pub unsafe fn diag() -> Option<&'static IXamlDiagnostics> {
    (*DIAG.get()).as_ref()
}

pub unsafe fn vts3() -> Option<&'static IVisualTreeService3> {
    (*VTS3.get()).as_ref()
}

pub unsafe fn vts2() -> Option<&'static IVisualTreeService2> {
    (*VTS2.get()).as_ref()
}

pub unsafe fn vts_base() -> Option<&'static IVisualTreeService> {
    if let Some(v3) = vts3() {
        Some(&**v3)
    } else {
        vts2().map(|v2| &**v2)
    }
}

pub unsafe fn ipc() -> Option<&'static ShadeBarIpc> {
    let p = IPC.load(Ordering::Acquire);
    if p.is_null() {
        None
    } else {
        Some(&*p)
    }
}

pub unsafe fn ipc_ext() -> Option<&'static ShadeBarIpcExt> {
    let p = IPC_EXT.load(Ordering::Acquire);
    if p.is_null() {
        None
    } else {
        Some(&*p)
    }
}

pub fn advised_event() -> Option<HANDLE> {
    let v = ADVISED_EVENT.load(Ordering::Acquire);
    if v == 0 {
        None
    } else {
        Some(HANDLE(v as *mut core::ffi::c_void))
    }
}

pub fn ui_done_event() -> Option<HANDLE> {
    let v = UI_DONE_EVENT.load(Ordering::Acquire);
    if v == 0 {
        None
    } else {
        Some(HANDLE(v as *mut core::ffi::c_void))
    }
}

pub fn ext_ready() -> bool {
    unsafe {
        match (ipc(), ipc_ext()) {
            (Some(ip), Some(ext)) => {
                ext.magic.load(Ordering::Acquire) == crate::ipc::IPC_EXT_MAGIC
                    && ip.reserved_get(crate::ipc::PROTOCOL_INDEX)
                        == crate::ipc::IPC_PROTOCOL_V2
            }
            _ => false,
        }
    }
}

pub struct IpcSnapshot {
    pub seq: i32,
    pub time_color: u32,
    pub date_color: u32,
    pub tray_glyph_color: u32,
    pub indicator_normal_color: u32,
    pub indicator_selected_color: u32,
    pub reserved0: u32,
    pub reserved4: u32,
}

pub fn ipc_snapshot(ip: &ShadeBarIpc) -> IpcSnapshot {
    IpcSnapshot {
        seq: ip.seq.load(Ordering::Acquire),
        time_color: ip.time_color.load(Ordering::Relaxed),
        date_color: ip.date_color.load(Ordering::Relaxed),
        tray_glyph_color: ip.tray_glyph_color.load(Ordering::Relaxed),
        indicator_normal_color: ip.indicator_normal_color.load(Ordering::Relaxed),
        indicator_selected_color: ip.indicator_selected_color.load(Ordering::Relaxed),
        reserved0: ip.reserved_get(0),
        reserved4: ip.reserved_get(crate::ipc::HOVER_COLOR_INDEX),
    }
}

// ---------------------------------------------------------------- 视觉树（带锁）

#[derive(Clone, Debug)]
pub struct VisEntry {
    pub handle: u64,
    pub parent: u64,
    pub type_: String,
    pub name: String,
}

#[derive(Default)]
pub struct TreeState {
    pub tree: Vec<VisEntry>,
    pub type_map: HashMap<u64, String>,
    pub name_map: HashMap<u64, String>,
    pub parent_map: HashMap<u64, u64>,
    pub label_handles: Vec<u64>,
    pub hidden_labels: HashMap<u64, u8>,
    pub chevron_handle: u64,
    pub dump_file: Option<std::fs::File>,
}

static TREE: OnceLock<Mutex<TreeState>> = OnceLock::new();

pub fn tree_lock() -> MutexGuard<'static, TreeState> {
    TREE.get_or_init(|| Mutex::new(TreeState::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn snapshot_tree() -> Vec<VisEntry> {
    tree_lock().tree.clone()
}

pub fn task_button_of(mut h: u64) -> u64 {
    let t = tree_lock();
    for _ in 0..32 {
        if h == 0 {
            return 0;
        }
        if let Some(ty) = t.type_map.get(&h) {
            if ty == "Taskbar.TaskListButton" {
                return h;
            }
        }
        match t.parent_map.get(&h) {
            Some(&p) => h = p,
            None => return 0,
        }
    }
    0
}

pub fn is_task_list_button_descendant(mut h: u64) -> bool {
    let t = tree_lock();
    for _ in 0..32 {
        if h == 0 {
            return false;
        }
        if let Some(ty) = t.type_map.get(&h) {
            if ty == "Taskbar.TaskListButton" {
                return true;
            }
        }
        match t.parent_map.get(&h) {
            Some(&p) => h = p,
            None => return false,
        }
    }
    false
}

pub fn is_app_button(mut btn: u64) -> bool {
    let t = tree_lock();
    for _ in 0..40 {
        if btn == 0 {
            return false;
        }
        if let Some(name) = t.name_map.get(&btn) {
            if name == "TaskbarFrameRepeater" {
                return true;
            }
        }
        match t.parent_map.get(&btn) {
            Some(&p) => btn = p,
            None => return false,
        }
    }
    false
}

// ---------------------------------------------------------------- UI 线程独占状态

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestoreColors {
    pub time: u32,
    pub date: u32,
    pub tray: u32,
    pub ind_normal: u32,
    pub ind_selected: u32,
}

pub struct ButtonWatch {
    pub ui: IUIElement,
    pub enter: i64,
    pub exit: i64,
    pub enter_del: IPointerEventHandler,
    pub exit_del: IPointerEventHandler,
}

pub struct IndicatorWatch {
    pub fe: IFrameworkElement,
    pub token: i64,
    pub handler: ISizeChangedEventHandler,
}

pub struct IconPlate {
    pub parent: u64,
    pub border: IBorder,
    pub ui: IUIElement,
    pub sys_ui: Option<IUIElement>,
    pub bg: Option<ISolidColorBrush>,
    pub stroke: Option<ISolidColorBrush>,
    pub sys_brush: Option<ISolidColorBrush>,
    pub sys_orig: u32,
    pub shown_bg: u32,
    pub shown_stroke: u32,
    pub fade_sb: Option<IStoryboard>,
    pub fade_anim: Option<IDoubleAnimation>,
    pub fade_timeline: Option<ITimeline>,
    pub target_op: f64,
    pub checked_at: u64,
    pub last_dur_ticks: i64,
    pub pulse_start: u64,
    pub geom_logged: bool,
    pub geom_valid: bool,
    pub geom_tries: i32,
    pub geom_sys_x: f64,
    pub geom_sys_y: f64,
    pub geom_sys_w: f64,
    pub geom_sys_h: f64,
    pub geom_parent_w: f64,
    pub geom_parent_h: f64,
    pub geom_sys_margin: [f64; 4],
    pub geom_sys_pad: [f64; 4],
    pub geom_corner: f64,
    pub geom_sys_align_h: i32,
    pub geom_sys_align_v: i32,
    pub base_margin: Thickness,
    pub system_stroke: Thickness,
    pub applied_border_on: i32,
}

pub struct UiState {
    pub restore: RestoreColors,
    pub ind_brush_orig: HashMap<u64, u32>,
    pub last_ind_normal: u32,
    pub last_ind_selected: u32,
    pub ind_sel_state: HashMap<u64, bool>,

    pub hover_brush_orig: HashMap<u64, u32>,
    pub hover_active_cache: HashMap<u64, bool>,
    pub bg_state_cache: HashMap<u64, u32>,
    pub last_hover: u32,
    pub hover_log_budget: i32,

    pub bg_target: HashMap<u64, u32>,
    pub own_bg: HashMap<u64, u64>,
    pub own_border: HashMap<u64, u64>,
    pub border_orig: HashMap<u64, u32>,
    pub own_panel_bg: HashMap<u64, u64>,
    pub hover_brush_set: HashSet<u64>,
    pub attention_brush_set: HashSet<u64>,

    pub hover_buttons: HashMap<u64, bool>,
    pub at_cache: HashMap<u64, bool>,
    pub last_hover_bg: u64,
    pub btn_bg: HashMap<u64, u64>,
    pub app_buttons: HashSet<u64>,
    pub sel_buttons: HashSet<u64>,
    pub pulsing: HashSet<u64>,
    pub attn_seen_tick: HashMap<u64, u64>,

    pub bg_dp: *mut core::ffi::c_void,
    pub bg_watch_obj: HashMap<u64, IDependencyObject2>,
    pub bg_watch_token: HashMap<u64, i64>,
    pub bg_watch_del: HashMap<u64, IDependencyPropertyChangedCallback>,
    pub btn_watch: HashMap<u64, ButtonWatch>,
    pub ind_watch: HashMap<u64, IndicatorWatch>,
    pub plates: HashMap<u64, IconPlate>,

    pub shared_ind_brush: u64,
    pub shared_ind_color: u32,
    pub double_refs: Option<(usize, usize, usize)>,

    pub tray_extra_log_budget: i32,
    pub ind_fail_budget: i32,
    pub add_log_budget: i32,
    pub plate_fail_log: i32,
    pub hover_slow_log: i32,
    pub apply_state_log_budget: i32,
    pub bg_color_log_budget: i32,
    pub bg_alpha_sel_log_budget: i32,
    pub bg_alpha_attn_log_budget: i32,
    pub classify_last_rgb: HashMap<u64, u32>,
    pub classify_last_sel_argb: HashMap<u64, u32>,
    pub classify_attn_max: HashMap<u64, u8>,
    pub apply_last_state: HashMap<u64, u32>,
    pub last_plate_n: usize,
    pub last_hu: i32,
    pub last_shared_b: u64,
    pub last_shared_c: u32,
    pub last_shared_n: i32,
    pub last_labels_known: usize,
    pub last_labels_fail: i32,
    pub last_labels_want: i32,
    pub last_tree_sig: i32,
    pub plate_geom_budget: i32,
    pub box_budget: i32,
    pub chevron_diag_seq: i64,
    pub trace_freeze: bool,
}

impl UiState {
    pub fn new() -> Self {
        Self {
            restore: RestoreColors::default(),
            ind_brush_orig: HashMap::new(),
            last_ind_normal: 0,
            last_ind_selected: 0,
            ind_sel_state: HashMap::new(),
            hover_brush_orig: HashMap::new(),
            hover_active_cache: HashMap::new(),
            bg_state_cache: HashMap::new(),
            last_hover: 0,
            hover_log_budget: 60,
            bg_target: HashMap::new(),
            own_bg: HashMap::new(),
            own_border: HashMap::new(),
            border_orig: HashMap::new(),
            own_panel_bg: HashMap::new(),
            hover_brush_set: HashSet::new(),
            attention_brush_set: HashSet::new(),
            hover_buttons: HashMap::new(),
            at_cache: HashMap::new(),
            last_hover_bg: 0,
            btn_bg: HashMap::new(),
            app_buttons: HashSet::new(),
            sel_buttons: HashSet::new(),
            pulsing: HashSet::new(),
            attn_seen_tick: HashMap::new(),
            bg_dp: core::ptr::null_mut(),
            bg_watch_obj: HashMap::new(),
            bg_watch_token: HashMap::new(),
            bg_watch_del: HashMap::new(),
            btn_watch: HashMap::new(),
            ind_watch: HashMap::new(),
            plates: HashMap::new(),
            shared_ind_brush: 0,
            shared_ind_color: 0,
            double_refs: None,
            tray_extra_log_budget: 60,
            ind_fail_budget: 30,
            add_log_budget: 200,
            plate_fail_log: 16,
            hover_slow_log: 20,
            apply_state_log_budget: 400,
            bg_color_log_budget: 160,
            bg_alpha_sel_log_budget: 40,
            bg_alpha_attn_log_budget: 20,
            classify_last_rgb: HashMap::new(),
            classify_last_sel_argb: HashMap::new(),
            classify_attn_max: HashMap::new(),
            apply_last_state: HashMap::new(),
            last_plate_n: usize::MAX,
            last_hu: -1,
            last_shared_b: 0,
            last_shared_c: 0,
            last_shared_n: -1,
            last_labels_known: usize::MAX,
            last_labels_fail: -1,
            last_labels_want: -1,
            last_tree_sig: -1,
            plate_geom_budget: 24,
            box_budget: 20,
            chevron_diag_seq: 0,
            trace_freeze: false,
        }
    }
}

struct UiSlot(UnsafeCell<Option<UiState>>);
unsafe impl Sync for UiSlot {}
static UI_SLOT: UiSlot = UiSlot(UnsafeCell::new(None));

/// 只在 XAML UI 线程调用。
pub fn ui() -> &'static mut UiState {
    unsafe {
        let slot = &mut *UI_SLOT.0.get();
        if slot.is_none() {
            *slot = Some(UiState::new());
        }
        slot.as_mut().unwrap_unchecked()
    }
}
