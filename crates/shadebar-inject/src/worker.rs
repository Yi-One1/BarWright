//! 工作线程：IPC 主循环、XAML 诊断会话初始化/重连、UI 调度。

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicI32, Ordering};

use windows::core::{GUID, IInspectable, IUnknown, HRESULT, PCSTR, PCWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LoadLibraryW,
};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE,
};
use windows::Win32::System::Threading::{
    CreateThread, GetCurrentProcessId, GetCurrentThreadId, ResetEvent, SetEvent, Sleep,
    WaitForSingleObject, THREAD_CREATION_FLAGS,
};
use windows_core::Interface;

use crate::abi::*;
use crate::ipc::*;
use crate::logw;
use crate::ops::*;
use crate::plates::ui_pulse_settle_proc;
use crate::state::*;
use crate::util::{self, succeeded, HR_E_FAIL};

pub const INFINITE: u32 = 0xFFFF_FFFF;

static NOT_FOUND_LOG: AtomicI32 = AtomicI32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiOp {
    Apply = 0,
    Restore = 1,
    Unadvise = 2,
    Poll = 3,
    Probe = 4,
    Labels = 5,
    PulseSettle = 6,
    AttnTrace = 7,
    AttnStart = 8,
}

#[windows::core::implement(IDispatchedHandler)]
pub struct DispatchedHandler {
    pub op: UiOp,
}

impl IDispatchedHandler_Impl for DispatchedHandler_Impl {
    unsafe fn Invoke(&self) -> windows::core::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| match self.op {
            UiOp::Restore => ui_restore_proc(),
            UiOp::Unadvise => ui_unadvise_proc(),
            UiOp::Poll => ui_poll_proc(),
            UiOp::Probe => ui_probe_proc(),
            UiOp::Labels => ui_labels_proc(),
            UiOp::PulseSettle => ui_pulse_settle_proc(),
            UiOp::AttnTrace | UiOp::AttnStart => {}
            UiOp::Apply => ui_apply_proc(),
        }));
        if result.is_err() {
            return Err(windows::core::Error::from_hresult(HR_E_FAIL));
        }
        Ok(())
    }
}

pub unsafe fn post_to_ui(op: UiOp) -> HRESULT {
    let Some(d) = diag() else {
        return HR_E_FAIL;
    };
    if let Some(ev) = ui_done_event() {
        let _ = ResetEvent(ev);
    }
    let mut disp_insp: *mut core::ffi::c_void = core::ptr::null_mut();
    if let Err(e) = d.GetDispatcher(&mut disp_insp) {
        return e.code();
    }
    if disp_insp.is_null() {
        return HR_E_FAIL;
    }
    let insp = IInspectable::from_raw(disp_insp);
    let cd: ICoreDispatcher = match insp.cast() {
        Ok(c) => c,
        Err(e) => return e.code(),
    };
    let handler: IDispatchedHandler = DispatchedHandler { op }.into();
    let mut act: *mut core::ffi::c_void = core::ptr::null_mut();
    let res = cd.RunAsync(0, handler.as_raw(), &mut act);
    if !act.is_null() {
        util::release_raw(act);
    }
    match res {
        Ok(()) => HRESULT(0),
        Err(e) => e.code(),
    }
}

fn clsid_fixed() -> GUID {
    GUID::from_values(
        0x2c7d5b91,
        0x6e14,
        0x4f83,
        [0xa1, 0x3d, 0x7b, 0x52, 0x9c, 0x0e, 0x64, 0x8f],
    )
}

type PfnInitXamlDiag = unsafe extern "system" fn(
    name: *const u16,
    pid: u32,
    xaml_dll: *const u16,
    tap_dll: *const u16,
    clsid: GUID,
    init_data: *const u16,
) -> HRESULT;

struct InitAttemptCtx {
    func: PfnInitXamlDiag,
    name: Vec<u16>,
    pid: u32,
    xaml_dll: Vec<u16>,
    tap_dll: Vec<u16>,
    empty: Vec<u16>,
    clsid: GUID,
    hr: HRESULT,
}

unsafe extern "system" fn init_attempt_thread(param: *mut core::ffi::c_void) -> u32 {
    let ctx_ptr = param as *mut InitAttemptCtx;
    let result = catch_unwind(AssertUnwindSafe(|| {
        let c = &mut *ctx_ptr;
        c.hr = (c.func)(
            c.name.as_ptr(),
            c.pid,
            c.xaml_dll.as_ptr(),
            c.tap_dll.as_ptr(),
            c.clsid,
            c.empty.as_ptr(),
        );
    }));
    if result.is_err() {
        (*ctx_ptr).hr = HR_E_FAIL;
    }
    0
}

pub unsafe fn init_tap() -> bool {
    let xaml_name = util::wide_null("Windows.UI.Xaml.dll");
    let xaml = match GetModuleHandleW(PCWSTR(xaml_name.as_ptr())) {
        Ok(h) if !h.is_invalid() => h,
        _ => match LoadLibraryW(PCWSTR(xaml_name.as_ptr())) {
            Ok(h) => h,
            Err(_) => {
                logw!("[Init] 无 Windows.UI.Xaml.dll");
                return false;
            }
        },
    };
    if xaml.is_invalid() {
        logw!("[Init] 无 Windows.UI.Xaml.dll");
        return false;
    }
    let proc = match GetProcAddress(xaml, PCSTR(b"InitializeXamlDiagnosticsEx\0".as_ptr())) {
        Some(p) => p,
        None => {
            logw!("[Init] 无 InitializeXamlDiagnosticsEx");
            return false;
        }
    };
    let init: PfnInitXamlDiag = core::mem::transmute(proc as *const () as *const core::ffi::c_void);

    let tap_dll: Vec<u16> = match util::current_module_path() {
        Some(p) => util::path_to_wide(&p),
        None => vec![0],
    };
    let clsid = clsid_fixed();
    if let Some(ev) = advised_event() {
        let _ = ResetEvent(ev);
    }
    let pid = GetCurrentProcessId();
    let mut connected = false;
    for slot in 1..=60 {
        let conn_name = format!("VisualDiagConnection{}", slot);
        let name_wide = util::wide_null(&conn_name);
        let mut ctx = Box::new(InitAttemptCtx {
            func: init,
            name: name_wide,
            pid,
            xaml_dll: util::wide_null("Windows.UI.Xaml.dll"),
            tap_dll: tap_dll.clone(),
            empty: vec![0],
            clsid,
            hr: HR_E_FAIL,
        });
        let ctx_ptr = &mut *ctx as *mut InitAttemptCtx;
        let th = CreateThread(
            None,
            0,
            Some(init_attempt_thread),
            Some(ctx_ptr as *const core::ffi::c_void),
            THREAD_CREATION_FLAGS(0),
            None,
        );
        let th = match th {
            Ok(h) => h,
            Err(e) => {
                logw!(
                    "[Init] 建线程失败 err={}",
                    e.code().0 as u32
                );
                return false;
            }
        };
        let _ = WaitForSingleObject(th, INFINITE);
        let _ = CloseHandle(th);
        let last_hr = ctx.hr;
        if succeeded(last_hr) {
            logw!("[Init] 席位 {} ok", conn_name);
            connected = true;
            break;
        }
        if slot == 1 || slot == 60 {
            logw!(
                "[Init] 端点 {} hr=0x{:08X}",
                conn_name,
                last_hr.0 as u32
            );
        }
        if last_hr == util::HR_E_ACCESSDENIED {
            logw!("[Init] 席位被拒 (E_ACCESSDENIED)");
            return false;
        }
        if last_hr == util::HR_ERROR_NOT_FOUND {
            let c = NOT_FOUND_LOG.fetch_add(1, Ordering::SeqCst) + 1;
            if c <= 3 || (c % 20) == 0 {
                logw!(
                    "[Init] XAML 未就绪（ERROR_NOT_FOUND，第 {} 次），跳过其余槽位",
                    c
                );
            }
            return false;
        }
        Sleep(500);
    }
    if !connected {
        logw!("[Init] 60 次尝试均失败");
        return false;
    }
    if let Some(ev) = advised_event() {
        let _ = WaitForSingleObject(ev, 5000);
    }
    if !ADVISED.load(Ordering::SeqCst) {
        logw!("[Init] 未订阅成功");
        return false;
    }
    let diag_ptr = diag().map(|d| d.as_raw()).unwrap_or(core::ptr::null_mut());
    let vts3_ptr = vts3().map(|v| v.as_raw()).unwrap_or(core::ptr::null_mut());
    logw!(
        "[Init] 就绪 diag={:p} vts3={:p}",
        diag_ptr,
        vts3_ptr
    );
    true
}

unsafe extern "system" fn reconnect_thread(_: *mut core::ffi::c_void) -> u32 {
    let r = catch_unwind(AssertUnwindSafe(|| {
        logw!(
            "[Reconnect] 新线程 tid={} 发起诊断连接",
            GetCurrentThreadId()
        );
        let ok = init_tap();
        logw!(
            "[Reconnect] 结束 ok={} advised={}",
            ok as i32,
            ADVISED.load(Ordering::SeqCst) as i32
        );
    }));
    if r.is_err() {
        logw!("[Reconnect] 线程异常");
    }
    RECONNECTING.store(false, Ordering::SeqCst);
    0
}

pub unsafe fn trigger_reconnect() {
    if RECONNECTING.swap(true, Ordering::SeqCst) {
        logw!("[Reconnect] 已有重连在进行，跳过本次");
        return;
    }
    match CreateThread(
        None,
        0,
        Some(reconnect_thread),
        None,
        THREAD_CREATION_FLAGS(0),
        None,
    ) {
        Ok(h) => {
            let _ = CloseHandle(h);
        }
        Err(e) => {
            RECONNECTING.store(false, Ordering::SeqCst);
            logw!(
                "[Reconnect] CreateThread 失败 err={}",
                e.code().0 as u32
            );
        }
    }
}

pub fn is_stale_shutdown(enabled: i32, shutdown: i32) -> bool {
    enabled != 0 && shutdown != 0
}

pub unsafe fn ensure_dump_file(t: &mut TreeState) {
    if t.dump_file.is_some() {
        return;
    }
    let Some(dir) = crate::logs::local_dir() else {
        return;
    };
    if let Ok(f) = std::fs::File::create(dir.join("payload-dump.log")) {
        t.dump_file = Some(f);
    }
}

pub unsafe extern "system" fn worker_thread_entry(_: *mut core::ffi::c_void) -> u32 {
    let r = catch_unwind(AssertUnwindSafe(|| {
        worker_main();
    }));
    if r.is_err() {
        logw!("[Loop] 工作线程异常退出");
    }
    0
}

unsafe fn worker_main() {
    crate::logs::setup_logging();
    logw!(
        "==== ShadeBar 载荷启动 build=rust-{} pid={} ====",
        env!("CARGO_PKG_VERSION"),
        GetCurrentProcessId()
    );

    if let Some(dir) = crate::logs::local_dir() {
        let flag = dir.join("dump-tree.flag");
        if util::file_exists(&flag) {
            util::delete_file(&flag);
            ensure_dump_file(&mut tree_lock());
            DUMP_ALL.store(true, Ordering::SeqCst);
            logw!("[Dump] 全量 Add 转储已启用（只读，上限 8000 条）");
        }
    }

    let ipc_name = util::wide_null(crate::ipc::IPC_NAME);
    let map = match OpenFileMappingW(
        FILE_MAP_READ.0 | FILE_MAP_WRITE.0,
        BOOL(0),
        PCWSTR(ipc_name.as_ptr()),
    ) {
        Ok(h) => h,
        Err(_) => {
            logw!("[Init] 打不开共享内存，退出");
            return;
        }
    };
    let view = MapViewOfFile(
        map,
        FILE_MAP_READ | FILE_MAP_WRITE,
        0,
        0,
        core::mem::size_of::<ShadeBarIpc>(),
    );
    if view.Value.is_null() {
        logw!("[Init] MapViewOfFile 失败");
        let _ = CloseHandle(map);
        return;
    }
    IPC.store(view.Value as *mut ShadeBarIpc, Ordering::SeqCst);
    let ip = &*(view.Value as *const ShadeBarIpc);
    logw!(
        "[Init] IPC 就绪 magic=0x{:08X} ver={}",
        ip.magic.load(Ordering::Relaxed),
        ip.version.load(Ordering::Relaxed)
    );

    let ext_name = util::wide_null(crate::ipc::IPC_EXT_NAME);
    if let Ok(ext_map) = OpenFileMappingW(
        FILE_MAP_READ.0 | FILE_MAP_WRITE.0,
        BOOL(0),
        PCWSTR(ext_name.as_ptr()),
    ) {
        let ext_view = MapViewOfFile(
            ext_map,
            FILE_MAP_READ | FILE_MAP_WRITE,
            0,
            0,
            core::mem::size_of::<ShadeBarIpcExt>(),
        );
        if !ext_view.Value.is_null() {
            IPC_EXT.store(ext_view.Value as *mut ShadeBarIpcExt, Ordering::SeqCst);
            let ext = &*(ext_view.Value as *const ShadeBarIpcExt);
            logw!(
                "[Init] 扩展 IPC 就绪 magic=0x{:08X} ver={}",
                ext.magic.load(Ordering::Relaxed),
                ext.version.load(Ordering::Relaxed)
            );
        } else {
            logw!(
                "[Init] 扩展 IPC 映射失败 (err={})",
                windows::Win32::Foundation::GetLastError().0
            );
        }
    } else {
        logw!("[Init] 旧宿主：无扩展映射，仅悬停背景可用");
    }

    let generation = ip.reserved[GENERATION_INDEX].fetch_add(1, Ordering::SeqCst) + 1;
    GENERATION.store(generation, Ordering::SeqCst);
    logw!(
        "[Init] 代际={}（更早的副本会自行退位）",
        generation
    );

    let mut ready = false;
    let mut init_attempts = 0i32;
    let mut was_enabled = false;
    let mut standby = false;
    let mut last_beat: i32 = -1;
    let mut stale_loops = 0i32;

    let mut last_reconnect_poll: u64 = 0;
    let mut first_scheduled = false;
    let mut tap_seen = false;
    let mut ttb_seen = false;
    let mut auto_at: u64 = 0;
    let mut last_auto: u64 = 0;
    let mut last_labels_request: i32 = -1;
    let mut last_apply_tick: u64 = 0;
    let mut last_poll_tick: u64 = 0;
    let mut last_pulse_settle: u64 = 0;

    loop {
        ip.reserved[ACTIVE_INDEX].fetch_add(1, Ordering::SeqCst);
        let cur_gen = ip.reserved_get(GENERATION_INDEX);
        if cur_gen != generation {
            logw!(
                "[Loop] 代际 {} 已被 {} 取代，退位",
                generation,
                cur_gen
            );
            if ADVISED.load(Ordering::SeqCst) {
                if succeeded(post_to_ui(UiOp::Unadvise)) {
                    if let Some(ev) = ui_done_event() {
                        let _ = WaitForSingleObject(ev, 3000);
                    }
                }
            }
            return;
        }
        if ip.shutdown.load(Ordering::SeqCst) != 0 {
            let now_beat = ip.heartbeat.load(Ordering::SeqCst);
            let enabled_now = ip.enabled.load(Ordering::SeqCst);
            let shutdown_now = ip.shutdown.load(Ordering::SeqCst);
            if is_stale_shutdown(enabled_now, shutdown_now) {
                ip.shutdown.store(0, Ordering::SeqCst);
                logw!(
                    "[Loop] 忽略陈旧 shutdown（enabled=1 heartbeat={}），继续着色",
                    now_beat
                );
            } else {
                if !standby {
                    logw!("[Loop] 宿主退出，还原后转入待命");
                    if HIDE_LABELS.load(Ordering::SeqCst) != 0 {
                        HIDE_LABELS.store(0, Ordering::SeqCst);
                        if ready && succeeded(post_to_ui(UiOp::Labels)) {
                            if let Some(ev) = ui_done_event() {
                                let _ = WaitForSingleObject(ev, 3000);
                            }
                        }
                    }
                    if ready && TOUCHED.load(Ordering::SeqCst) {
                        if succeeded(post_to_ui(UiOp::Restore)) {
                            if let Some(ev) = ui_done_event() {
                                let _ = WaitForSingleObject(ev, 3000);
                            }
                        }
                        TOUCHED.store(false, Ordering::SeqCst);
                        ui().restore = RestoreColors::default();
                    }
                    ACTIVE_MASK.store(0, Ordering::SeqCst);
                    ip.status.store(STATUS_IDLE, Ordering::SeqCst);
                    standby = true;
                }
                Sleep(200);
                continue;
            }
        }
        standby = false;

        if !ready {
            init_attempts += 1;
            if init_attempts == 150 {
                logw!("[Loop] 初始化连续失败 150 次（约 2 分钟），转为每 10 s 重试（不再永久放弃）");
            }
            ready = init_tap();
            if ready {
                ip.status.store(STATUS_READY, Ordering::SeqCst);
                init_attempts = 0;
            } else {
                ip.status.store(STATUS_FAILED, Ordering::SeqCst);
                let gap = if init_attempts >= 150 {
                    10000
                } else if init_attempts <= 100 {
                    300
                } else {
                    2000
                };
                Sleep(gap);
            }
            continue;
        }

        // 手动重连哨兵
        {
            let rc_now = util::now_ms();
            if rc_now.saturating_sub(last_reconnect_poll) >= 1000 {
                last_reconnect_poll = rc_now;
                if let Some(dir) = crate::logs::local_dir() {
                    let req = dir.join("reconnect.req");
                    if util::file_exists(&req) {
                        util::delete_file(&req);
                        logw!("[Reconnect] 收到哨兵 reconnect.req，发起新连接");
                        trigger_reconnect();
                    }
                }
            }
        }

        // 自动夺回
        {
            let now = util::now_ms();
            macro_rules! schedule {
                ($when:expr, $why:expr) => {{
                    let when = $when;
                    if auto_at == 0 || when < auto_at {
                        auto_at = when;
                    }
                    logw!("[Reconnect] 已安排自动重连：{}", $why);
                }};
            }
            if !first_scheduled {
                first_scheduled = true;
                schedule!(now + 10000, "首连后 10 s 兜底");
            }
            let ttb_running = util::process_running("TranslucentTB.exe");
            if ttb_running && !ttb_seen {
                ttb_seen = true;
                schedule!(now + 8000, "TranslucentTB 启动");
            } else if !ttb_running {
                ttb_seen = false;
            }
            if !tap_seen && !util::module_handle("ExplorerTAP.dll").is_invalid() {
                tap_seen = true;
                schedule!(now + 2000, "ExplorerTAP 模块加载");
            }
            if auto_at != 0 && now >= auto_at {
                if last_auto != 0 && now.saturating_sub(last_auto) < 10000 {
                    auto_at = now + 2000;
                } else {
                    auto_at = 0;
                    last_auto = now;
                    logw!("[Reconnect] 自动触发");
                    trigger_reconnect();
                }
            }
        }

        let seq = ip.seq.load(Ordering::Acquire);
        let enabled = ip.enabled.load(Ordering::SeqCst) != 0;

        // 隐藏标签意愿
        let hide_wanted = ip.reserved_get(LABELS_INDEX) as i32;
        if hide_wanted != last_labels_request || hide_wanted != HIDE_LABELS.load(Ordering::SeqCst) {
            HIDE_LABELS.store(hide_wanted, Ordering::SeqCst);
            if succeeded(post_to_ui(UiOp::Labels)) {
                if let Some(ev) = ui_done_event() {
                    let _ = WaitForSingleObject(ev, 3000);
                }
            }
            if ADVISED.load(Ordering::SeqCst) {
                if hide_wanted != last_labels_request {
                    logw!("[Glom] 隐藏标签意愿 → {}", hide_wanted);
                }
                last_labels_request = hide_wanted;
            }
        }

        // HitTest 探针
        let probe_req = ip.reserved[PROBE_TRIGGER_INDEX].swap(0, Ordering::SeqCst);
        if probe_req != 0 {
            let hr = post_to_ui(UiOp::Probe);
            logw!("[Probe] TRIGGER posted hr=0x{:08X}", hr.0 as u32);
        }

        if enabled {
            let now_tick = util::now_ms();
            if ip.reserved_get(0) & (MASK_INDICATOR | MASK_HOVER) != 0 {
                let poll_gap = if util::user_active_recently() { 250 } else { 1000 };
                if now_tick.saturating_sub(last_poll_tick) >= poll_gap {
                    let _ = post_to_ui(UiOp::Poll);
                    last_poll_tick = now_tick;
                }
            }
            if PULSE_N.load(Ordering::Relaxed) > 0
                && now_tick.saturating_sub(last_pulse_settle) >= 250
            {
                let _ = post_to_ui(UiOp::PulseSettle);
                last_pulse_settle = now_tick;
            }
            let urgent = URGENT.swap(false, Ordering::SeqCst);
            if seq != APPLIED.load(Ordering::SeqCst)
                || urgent
                || (DIRTY.load(Ordering::SeqCst)
                    && now_tick.saturating_sub(last_apply_tick) >= 250)
            {
                if succeeded(post_to_ui(UiOp::Apply)) {
                    if let Some(ev) = ui_done_event() {
                        let _ = WaitForSingleObject(ev, 3000);
                    }
                }
                last_apply_tick = util::now_ms();
            }
            was_enabled = true;
        } else if was_enabled || APPLIED.load(Ordering::SeqCst) != 0 {
            if succeeded(post_to_ui(UiOp::Restore)) {
                if let Some(ev) = ui_done_event() {
                    let _ = WaitForSingleObject(ev, 3000);
                }
            }
            was_enabled = false;
        }

        ip.tap_seq.store(APPLIED.load(Ordering::SeqCst), Ordering::Relaxed);

        // 心跳看门狗
        let beat = ip.heartbeat.load(Ordering::SeqCst);
        if beat != last_beat {
            last_beat = beat;
            stale_loops = 0;
        } else {
            stale_loops += 1;
            if stale_loops > 60 {
                logw!(
                    "[Loop] 宿主心跳超时（{} 轮），还原并转入待命",
                    stale_loops
                );
                if HIDE_LABELS.load(Ordering::SeqCst) != 0 {
                    HIDE_LABELS.store(0, Ordering::SeqCst);
                    if ready && succeeded(post_to_ui(UiOp::Labels)) {
                        if let Some(ev) = ui_done_event() {
                            let _ = WaitForSingleObject(ev, 3000);
                        }
                    }
                }
                if ready && TOUCHED.load(Ordering::SeqCst) {
                    if succeeded(post_to_ui(UiOp::Restore)) {
                        if let Some(ev) = ui_done_event() {
                            let _ = WaitForSingleObject(ev, 3000);
                        }
                    }
                    TOUCHED.store(false, Ordering::SeqCst);
                    ui().restore = RestoreColors::default();
                    was_enabled = false;
                    APPLIED.store(ip.seq.load(Ordering::Acquire), Ordering::SeqCst);
                }
                last_beat = ip.heartbeat.load(Ordering::SeqCst);
                stale_loops = 0;
            }
        }

        Sleep(120);
    }
}

// ---------------------------------------------------------------- SetSite 与订阅

unsafe fn raw_of_diag(o: Option<&IXamlDiagnostics>) -> *mut core::ffi::c_void {
    o.map(|x| x.as_raw()).unwrap_or(core::ptr::null_mut())
}
unsafe fn raw_of_v3(o: Option<&IVisualTreeService3>) -> *mut core::ffi::c_void {
    o.map(|x| x.as_raw()).unwrap_or(core::ptr::null_mut())
}
unsafe fn raw_of_v2(o: Option<&IVisualTreeService2>) -> *mut core::ffi::c_void {
    o.map(|x| x.as_raw()).unwrap_or(core::ptr::null_mut())
}

pub unsafe fn tap_set_site(site: Option<&IUnknown>) -> windows::core::Result<()> {
    let Some(site) = site else {
        return Ok(());
    };
    let tid = GetCurrentThreadId();
    SET_SITE_TID.store(tid, Ordering::SeqCst);
    let conn = CONN_NO.fetch_add(1, Ordering::SeqCst) + 1;
    logw!("[Tap] SetSite #{} tid={}", conn, tid);

    let d = site.cast::<IXamlDiagnostics>().ok();
    let v3 = site.cast::<IVisualTreeService3>().ok();
    let v2 = site.cast::<IVisualTreeService2>().ok();
    if v3.is_none() && v2.is_none() {
        logw!("[Tap] FATAL: site 无 IVisualTreeService");
        return Ok(());
    }

    let same = {
        let existing_d = (*DIAG.get()).as_ref();
        let existing_v3 = (*VTS3.get()).as_ref();
        let existing_v2 = (*VTS2.get()).as_ref();
        raw_of_diag(d.as_ref()) == raw_of_diag(existing_d)
            && raw_of_v3(v3.as_ref()) == raw_of_v3(existing_v3)
            && raw_of_v2(v2.as_ref()) == raw_of_v2(existing_v2)
    };
    if same {
        if !ADVISED.load(Ordering::SeqCst) {
            let res = if let Some(v3) = &v3 {
                v3.AdviseVisualTreeChange(TAP_RAW.load(Ordering::SeqCst))
            } else {
                v2.as_ref()
                    .unwrap()
                    .AdviseVisualTreeChange(TAP_RAW.load(Ordering::SeqCst))
            };
            let hr = match &res {
                Ok(()) => 0u32,
                Err(e) => e.code().0 as u32,
            };
            logw!("[Tap] Advise hr=0x{:08X}", hr);
            if res.is_ok() {
                ADVISED.store(true, Ordering::SeqCst);
                if let Some(ev) = advised_event() {
                    let _ = SetEvent(ev);
                }
            } else {
                logw!("[Tap] 订阅失败，本进程放弃改色");
            }
        } else {
            logw!("[Tap] 同一 site 重复 SetSite，沿用现有订阅");
        }
        return Ok(());
    }

    let prev_clear = CLEAR_ON_ADD.swap(true, Ordering::SeqCst);
    let tap = TAP_RAW.load(Ordering::SeqCst);
    let res = if let Some(v3) = &v3 {
        v3.AdviseVisualTreeChange(tap)
    } else {
        v2.as_ref().unwrap().AdviseVisualTreeChange(tap)
    };
    let hr = match &res {
        Ok(()) => 0u32,
        Err(e) => e.code().0 as u32,
    };
    logw!("[Tap] Advise hr=0x{:08X}", hr);
    if res.is_err() {
        CLEAR_ON_ADD.store(prev_clear, Ordering::SeqCst);
        logw!("[Tap] 新连接 #{} 订阅失败，保留旧连接", conn);
        return Ok(());
    }

    // 旧连接保持订阅不动；旧接口引用也有意不释放（与 C++ 载荷一致）。
    let old_d = core::mem::replace(&mut *DIAG.get(), d);
    core::mem::forget(old_d);
    let old_v3 = core::mem::replace(&mut *VTS3.get(), v3);
    core::mem::forget(old_v3);
    let old_v2 = core::mem::replace(&mut *VTS2.get(), v2);
    core::mem::forget(old_v2);

    ADVISED.store(true, Ordering::SeqCst);
    DIRTY.store(true, Ordering::SeqCst);
    if let Some(ev) = advised_event() {
        let _ = SetEvent(ev);
    }
    logw!("[Tap] 新连接 #{} 已接管（旧连接保持订阅不动）", conn);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_shutdown_truth_table() {
        assert!(!is_stale_shutdown(0, 0));
        assert!(!is_stale_shutdown(0, 1));
        assert!(!is_stale_shutdown(1, 0));
        assert!(is_stale_shutdown(1, 1));
        assert!(!is_stale_shutdown(-1, 0));
        assert!(is_stale_shutdown(-1, -1));
    }
}
