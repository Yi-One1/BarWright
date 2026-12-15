//! COM 导出：TapObject / TapFactory / DllMain / DllGetClassObject / DllCanUnloadNow。

use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use windows::core::{GUID, HRESULT, Result as WinResult};
use windows::Win32::Foundation::{BOOL, CloseHandle, HMODULE};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows::Win32::System::Threading::{
    CreateEventW, CreateThread, THREAD_CREATION_FLAGS,
};
use windows_core::{Interface, IUnknown, IUnknown_Vtbl};

use crate::abi::*;
use crate::logw;
use crate::state::*;
use crate::util;
use crate::worker;

const DLL_PROCESS_ATTACH: u32 = 1;
const HR_E_NOTIMPL: HRESULT = HRESULT(0x8000_4001u32 as i32);

fn guard<T>(f: impl FnOnce() -> WinResult<T>) -> WinResult<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => Err(windows::core::Error::from_hresult(util::HR_E_FAIL)),
    }
}

fn log_panic(what: &str) {
    logw!("[Panic] {} 内部异常已拦截", what);
}

#[windows::core::implement(IObjectWithSite, IVisualTreeServiceCallback2)]
pub struct TapObject;

impl IObjectWithSite_Impl for TapObject_Impl {
    fn SetSite(&self, site: Option<&IUnknown>) -> WinResult<()> {
        match catch_unwind(AssertUnwindSafe(|| unsafe { worker::tap_set_site(site) })) {
            Ok(r) => r,
            Err(_) => {
                log_panic("SetSite");
                Ok(())
            }
        }
    }

    fn GetSite(&self, _riid: *const GUID, ppvsite: *mut *mut core::ffi::c_void) -> WinResult<()> {
        if !ppvsite.is_null() {
            unsafe {
                *ppvsite = core::ptr::null_mut();
            }
        }
        Err(windows::core::Error::from_hresult(HR_E_NOTIMPL))
    }
}

unsafe fn on_visual_tree_change(
    relation: ParentChildRelation,
    element: VisualElement,
    mutation: i32,
) -> WinResult<()> {
    let mut removed = 0u64;
    let mut cleared = false;
    {
        let mut t = tree_lock();
        if mutation == MUT_ADD {
            if CLEAR_ON_ADD.swap(false, Ordering::SeqCst) {
                t.tree.clear();
                t.type_map.clear();
                t.name_map.clear();
                t.parent_map.clear();
                t.label_handles.clear();
                t.hidden_labels.clear();
                t.chevron_handle = 0;
                cleared = true;
                logw!("[Tap] 全量快照重建开始（新连接首个 Add）");
            }
            let handle = element.Handle;
            let type_ = util::bstr_to_string(element.Type);
            let mut name = util::bstr_to_string(element.Name);
            t.type_map.insert(handle, type_.clone());
            t.name_map.insert(handle, name.clone());
            t.parent_map.insert(handle, relation.Parent);

            if DUMP_ALL.load(Ordering::SeqCst) {
                let seen = DUMP_SEEN.fetch_add(1, Ordering::SeqCst) + 1;
                if t.dump_file.is_none() {
                    worker::ensure_dump_file(&mut t);
                }
                let mut hit_limit = false;
                if let Some(file) = t.dump_file.as_mut() {
                    if seen <= 8000 {
                        let _ = writeln!(
                            file,
                            "[Dump] h=0x{:X} parent=0x{:X} children={} type=\"{}\" name=\"{}\"",
                            element.Handle, relation.Parent, element.NumChildren, type_, name
                        );
                        if (seen % 256) == 0 {
                            let _ = file.flush();
                        }
                        if seen == 8000 {
                            let _ = file.flush();
                            hit_limit = true;
                        }
                    }
                }
                if hit_limit {
                    t.dump_file = None;
                    logw!("[Dump] 上限 8000 条已到，停止");
                }
            }

            if name == "LabelControl" {
                if !t.label_handles.contains(&handle) {
                    t.label_handles.push(handle);
                }
                if HIDE_LABELS.load(Ordering::SeqCst) != 0 {
                    DIRTY.store(true, Ordering::SeqCst);
                }
            }

            let add_n = ADD_TOTAL.fetch_add(1, Ordering::SeqCst) + 1;
            let is_ind = name == "RunningIndicator";
            if is_ind {
                ADD_IND_TOTAL.fetch_add(1, Ordering::SeqCst);
            }
            let budget = ui().add_log_budget;
            if is_ind || budget > 0 {
                if !is_ind {
                    ui().add_log_budget -= 1;
                }
                logw!(
                    "[Add] name=\"{}\" type=\"{}\" parent=0x{:X}{}",
                    name,
                    type_,
                    relation.Parent,
                    if is_ind { " <<IND>>" } else { "" }
                );
            }
            let tick = ADD_TICKER.fetch_add(1, Ordering::SeqCst) + 1;
            if (tick % 100) == 0 {
                let in_tree_ind = t
                    .tree
                    .iter()
                    .filter(|it| it.name == "RunningIndicator")
                    .count();
                logw!(
                    "[Diag] ADD total={} ind={}(inTree={})",
                    add_n,
                    ADD_IND_TOTAL.load(Ordering::SeqCst),
                    in_tree_ind
                );
            }

            let mut want = name == "TimeInnerTextBlock"
                || name == "DateInnerTextBlock"
                || name == "RunningIndicator"
                || name == "BackgroundElement";
            if !want && name == "InnerTextBlock" {
                if let Some(pn) = t.name_map.get(&relation.Parent) {
                    want = pn == "Base";
                }
            }
            if !want && type_ == "SystemTray.ChevronIconView" {
                want = true;
                name = "InnerTextBlock".to_string();
                t.chevron_handle = handle;
                let adds = CHEVRON_ADDS.fetch_add(1, Ordering::SeqCst) + 1;
                logw!(
                    "[Diag] chevron ADD #{} h=0x{:X} parent=0x{:X}",
                    adds,
                    handle,
                    relation.Parent
                );
                if ui().tray_extra_log_budget > 0 {
                    ui().tray_extra_log_budget -= 1;
                    logw!(
                        "[Tray+] chevron handle=0x{:X} parent=0x{:X}",
                        handle,
                        relation.Parent
                    );
                }
            }
            if want {
                let entry = VisEntry {
                    handle,
                    parent: relation.Parent,
                    type_: type_.clone(),
                    name: name.clone(),
                };
                if let Some(it) = t.tree.iter_mut().find(|it| it.handle == handle) {
                    *it = entry;
                } else {
                    t.tree.push(entry);
                }
                DIRTY.store(true, Ordering::SeqCst);
            }
        } else {
            removed = element.Handle;
            t.type_map.remove(&removed);
            t.name_map.remove(&removed);
            t.parent_map.remove(&removed);
            if removed == t.chevron_handle {
                let rems = CHEVRON_REMOVES.fetch_add(1, Ordering::SeqCst) + 1;
                logw!(
                    "[Diag] chevron REMOVE #{} h=0x{:X}",
                    rems,
                    removed
                );
                t.chevron_handle = 0;
            }
            if let Some(pos) = t.tree.iter().position(|it| it.handle == removed) {
                t.tree.remove(pos);
            }
            if let Some(pos) = t.label_handles.iter().position(|&h| h == removed) {
                t.label_handles.remove(pos);
            }
            t.hidden_labels.remove(&removed);
        }
    }
    if cleared {
        crate::plates::reset_tree_handles();
        crate::plates::drop_all_background_watchers();
    } else if removed != 0 {
        crate::plates::drop_background_watcher(removed);
    }
    Ok(())
}

impl IVisualTreeServiceCallback_Impl for TapObject_Impl {
    unsafe fn OnVisualTreeChange(
        &self,
        relation: ParentChildRelation,
        element: VisualElement,
        mutation: i32,
    ) -> WinResult<()> {
        match catch_unwind(AssertUnwindSafe(|| {
            on_visual_tree_change(relation, element, mutation)
        })) {
            Ok(r) => r,
            Err(_) => {
                log_panic("OnVisualTreeChange");
                Ok(())
            }
        }
    }
}

impl IVisualTreeServiceCallback2_Impl for TapObject_Impl {
    unsafe fn OnElementStateChanged(
        &self,
        _element: u64,
        _state: i32,
        _context: *const u16,
    ) -> WinResult<()> {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            DIRTY.store(true, Ordering::SeqCst);
        }));
        Ok(())
    }
}

static TAP_INIT_LOCK: Mutex<()> = Mutex::new(());

unsafe fn ensure_tap_raw() -> *mut core::ffi::c_void {
    let mut raw = TAP_RAW.load(Ordering::SeqCst);
    if !raw.is_null() {
        return raw;
    }
    let _g = TAP_INIT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    raw = TAP_RAW.load(Ordering::SeqCst);
    if raw.is_null() {
        let obj: IVisualTreeServiceCallback2 = TapObject.into();
        raw = obj.into_raw();
        TAP_RAW.store(raw, Ordering::SeqCst);
    }
    raw
}

#[windows::core::implement(IClassFactory)]
pub struct TapFactory;

impl IClassFactory_Impl for TapFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Option<&IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut core::ffi::c_void,
    ) -> WinResult<()> {
        guard(|| unsafe {
            if ppvobject.is_null() {
                return Err(windows::core::Error::from_hresult(util::HR_E_POINTER));
            }
            *ppvobject = core::ptr::null_mut();
            if punkouter.is_some() {
                return Err(windows::core::Error::from_hresult(
                    util::HR_CLASS_E_NOAGGREGATION,
                ));
            }
            let raw = ensure_tap_raw();
            if raw.is_null() {
                return Err(windows::core::Error::from_hresult(util::HR_E_OUTOFMEMORY));
            }
            let vtbl = *(raw as *const *const IUnknown_Vtbl);
            let hr = ((*vtbl).QueryInterface)(raw, riid, ppvobject);
            if hr.0 >= 0 {
                Ok(())
            } else {
                Err(windows::core::Error::from_hresult(hr))
            }
        })
    }

    fn LockServer(&self, _flock: BOOL) -> WinResult<()> {
        Ok(())
    }
}

unsafe fn dll_get_class_object(riid: *const GUID, ppv: *mut *mut core::ffi::c_void) -> HRESULT {
    if ppv.is_null() {
        return util::HR_E_POINTER;
    }
    *ppv = core::ptr::null_mut();
    let factory: IClassFactory = TapFactory.into();
    let raw = factory.into_raw();
    let vtbl = *(raw as *const *const IUnknown_Vtbl);
    let hr = ((*vtbl).QueryInterface)(raw, riid, ppv);
    util::release_raw(raw);
    hr
}

#[no_mangle]
pub extern "system" fn DllMain(hmodule: HMODULE, reason: u32, _reserved: *mut core::ffi::c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        unsafe {
            let _ = DisableThreadLibraryCalls(hmodule);
            if let Ok(ev) = CreateEventW(None, BOOL(1), BOOL(0), windows::core::PCWSTR::null()) {
                ADVISED_EVENT.store(ev.0 as usize, Ordering::SeqCst);
            }
            if let Ok(ev) = CreateEventW(None, BOOL(1), BOOL(0), windows::core::PCWSTR::null()) {
                UI_DONE_EVENT.store(ev.0 as usize, Ordering::SeqCst);
            }
            if let Ok(th) = CreateThread(
                None,
                0,
                Some(worker::worker_thread_entry),
                None,
                THREAD_CREATION_FLAGS(0),
                None,
            ) {
                let _ = CloseHandle(th);
            }
        }
    }
    BOOL(1)
}

#[no_mangle]
pub extern "system" fn DllGetClassObject(
    _rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut core::ffi::c_void,
) -> HRESULT {
    match catch_unwind(AssertUnwindSafe(|| unsafe {
        dll_get_class_object(riid, ppv)
    })) {
        Ok(hr) => hr,
        Err(_) => util::HR_E_FAIL,
    }
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    HRESULT(1)
}
