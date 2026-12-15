//! UI 线程操作：应用颜色、标签隐藏、还原、轮询与 HitTest 探针。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCondition, TreeScope_Descendants, UIA_NamePropertyId,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClientRect, GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN,
};
use windows_core::VARIANT;

use crate::abi::*;
use crate::ipc::*;
use crate::logw;
use crate::plates::*;
use crate::state::*;
use crate::util;
use crate::xaml::*;

pub unsafe fn apply_labels() {
    if !ADVISED.load(Ordering::SeqCst) {
        return;
    }
    let labels = tree_lock().label_handles.clone();
    let want_hide = HIDE_LABELS.load(Ordering::SeqCst) != 0;
    let mut ok_n = 0i32;
    let mut fail_n = 0i32;
    if want_hide {
        for lh in &labels {
            let ok = set_enum_prop(*lh, "Visibility", "Collapsed");
            tree_lock().hidden_labels.insert(*lh, if ok { 1 } else { 0 });
            if ok {
                ok_n += 1;
            } else {
                fail_n += 1;
            }
        }
    } else {
        let hidden: Vec<(u64, u8)> = tree_lock().hidden_labels.iter().map(|(&k, &v)| (k, v)).collect();
        if !hidden.is_empty() {
            for (h, v) in hidden {
                if v == 0 {
                    continue;
                }
                if set_enum_prop(h, "Visibility", "Visible") {
                    ok_n += 1;
                } else {
                    fail_n += 1;
                }
            }
            tree_lock().hidden_labels.clear();
        } else {
            return;
        }
    }
    let state = ui();
    if labels.len() != state.last_labels_known
        || fail_n != state.last_labels_fail
        || (want_hide as i32) != state.last_labels_want
    {
        state.last_labels_known = labels.len();
        state.last_labels_fail = fail_n;
        state.last_labels_want = want_hide as i32;
        logw!(
            "[Glom] labels want={} ok={} fail={} known={}",
            want_hide as i32,
            ok_n,
            fail_n,
            labels.len()
        );
    }
}

pub unsafe fn apply_colors() {
    let Some(ip) = ipc() else {
        return;
    };
    let cmd = ipc_snapshot(ip);
    let mask = cmd.reserved0;
    let v = snapshot_tree();

    let mut selected_buttons: HashSet<u64> = HashSet::new();
    let mut ind_seen: HashSet<u64> = HashSet::new();
    ui().sel_buttons.clear();
    for e in &v {
        if e.name != "RunningIndicator" {
            continue;
        }
        let w = read_number(e.handle, "ActualWidth");
        let have_w = w.is_some();
        let w = w.unwrap_or(0.0);
        let b = task_button_of(e.handle);
        if b == 0 {
            continue;
        }
        ind_seen.insert(e.handle);
        ensure_indicator_watch(e.handle, b);
        if have_w && w >= 10.0 {
            selected_buttons.insert(b);
            ui().sel_buttons.insert(b);
        }
    }

    let chevron = tree_lock().chevron_handle;
    if chevron != 0 && !CHEVRON_DUMPED.swap(true, Ordering::SeqCst) {
        let idx = index_from_chain(chevron, "Foreground");
        logw!(
            "[Tray+] chevron Foreground {} idx={}",
            if idx.is_some() { "ok" } else { "MISSING" },
            idx.unwrap_or(0)
        );
    }
    if chevron != 0 && cmd.tray_glyph_color != 0 {
        let s = {
            let st = ui();
            st.chevron_diag_seq += 1;
            st.chevron_diag_seq
        };
        if s <= 10 || (s % 30) == 0 {
            let mut now = 0u32;
            let rb = match read_brush_color(chevron, "Foreground") {
                Some(a) => {
                    now = a;
                    true
                }
                None => false,
            };
            logw!(
                "[Diag] chevron RB want={:08X} got={:08X} rb={} adds={} rems={}",
                cmd.tray_glyph_color,
                now,
                rb as i32,
                CHEVRON_ADDS.load(Ordering::Relaxed),
                CHEVRON_REMOVES.load(Ordering::Relaxed)
            );
        }
    }

    let mut n_time = 0i32;
    let mut n_date = 0i32;
    let mut n_tray = 0i32;
    let mut n_ind = 0i32;
    let mut n_undo = 0i32;
    let mut n_shared = 0i32;
    let mut n_hover_undo = 0i32;
    let hover_seen: HashSet<u64> = HashSet::new();
    let mut bg_elems: HashSet<u64> = HashSet::new();
    let mut btn_seen: HashSet<u64> = HashSet::new();
    ui().app_buttons.clear();
    ui().btn_bg.clear();
    ui().bg_target.clear();
    let ext_ok = ext_ready();
    let ext = if ext_ok {
        ipc_ext().map(ExtColors::from_raw).unwrap_or_default()
    } else {
        ExtColors::default()
    };
    let active_mask = ACTIVE_MASK.load(Ordering::SeqCst);
    let mut ind_restored = false;

    {
        let mut c_t = 0;
        let mut c_d = 0;
        let mut c_g = 0;
        let mut c_i = 0;
        let mut c_o = 0;
        for e in &v {
            if e.name == "TimeInnerTextBlock" {
                c_t += 1;
            } else if e.name == "DateInnerTextBlock" {
                c_d += 1;
            } else if e.name == "InnerTextBlock" {
                c_g += 1;
            } else if e.name == "RunningIndicator" {
                c_i += 1;
            } else {
                c_o += 1;
            }
        }
        let sig = ((((c_t * 31 + c_d) * 31 + c_g) * 31 + c_i) * 31 + c_o) as i32;
        if sig != ui().last_tree_sig {
            ui().last_tree_sig = sig;
            logw!(
                "[Tree] n={} time={} date={} tray={} ind={} other={}",
                v.len(),
                c_t,
                c_d,
                c_g,
                c_i,
                c_o
            );
        }
    }

    for e in &v {
        if e.name == "TimeInnerTextBlock" {
            if mask & MASK_TIME != 0 {
                if ui().restore.time == 0 {
                    if let Some(a) = read_brush_color(e.handle, "Foreground") {
                        ui().restore.time = a;
                    }
                }
                if set_color_prop(e.handle, "Foreground", cmd.time_color) {
                    n_time += 1;
                }
            } else if (active_mask & MASK_TIME) != 0 && ui().restore.time != 0 {
                if set_color_prop(e.handle, "Foreground", ui().restore.time) {
                    n_undo += 1;
                }
            }
        } else if e.name == "DateInnerTextBlock" {
            if mask & MASK_DATE != 0 {
                if ui().restore.date == 0 {
                    if let Some(a) = read_brush_color(e.handle, "Foreground") {
                        ui().restore.date = a;
                    }
                }
                if set_color_prop(e.handle, "Foreground", cmd.date_color) {
                    n_date += 1;
                }
            } else if (active_mask & MASK_DATE) != 0 && ui().restore.date != 0 {
                if set_color_prop(e.handle, "Foreground", ui().restore.date) {
                    n_undo += 1;
                }
            }
        } else if e.name == "InnerTextBlock" {
            if mask & MASK_TRAY != 0 {
                if ui().restore.tray == 0 {
                    if let Some(a) = read_brush_color(e.handle, "Foreground") {
                        ui().restore.tray = a;
                    }
                }
                if set_color_prop(e.handle, "Foreground", cmd.tray_glyph_color) {
                    n_tray += 1;
                }
            } else if (active_mask & MASK_TRAY) != 0 && ui().restore.tray != 0 {
                if set_color_prop(e.handle, "Foreground", ui().restore.tray) {
                    n_undo += 1;
                }
            }
        } else if e.name == "RunningIndicator" {
            let w = read_number(e.handle, "ActualWidth");
            let selected = w.map(|x| x >= 10.0).unwrap_or(false);
            let w = w.unwrap_or(0.0);
            ui().ind_sel_state.insert(e.handle, selected);
            if mask & MASK_INDICATOR != 0 {
                record_brush_origins(e.handle, "Fill");
                if selected {
                    if ui().restore.ind_selected == 0 {
                        let bh = brush_handle_of_prop(e.handle, "Fill");
                        if bh != 0 {
                            if let Some(a) = read_color_of_brush(bh) {
                                if ((a >> 24) & 0xFF) != 0 {
                                    ui().restore.ind_selected = a;
                                }
                            }
                        }
                    }
                } else if ui().restore.ind_normal == 0 {
                    if let Some(a) = read_brush_color(e.handle, "Fill") {
                        ui().restore.ind_normal = a;
                    }
                }
                ui().last_ind_normal = cmd.indicator_normal_color;
                ui().last_ind_selected = cmd.indicator_selected_color;

                let want = if selected {
                    cmd.indicator_selected_color
                } else {
                    cmd.indicator_normal_color
                };
                let mut shared = ensure_shared_brush(cmd.indicator_normal_color);
                let mut wrote_elem;
                let mut wrote_brush = false;
                if !selected && shared != 0 {
                    let cur_fill = brush_handle_of_prop(e.handle, "Fill");
                    if cur_fill != 0 && cur_fill == shared {
                        wrote_elem = false;
                    } else {
                        wrote_elem = set_brush_prop(e.handle, "Fill", shared);
                        if !wrote_elem {
                            reset_shared_brush();
                            shared = ensure_shared_brush(cmd.indicator_normal_color);
                            if shared != 0 {
                                wrote_elem = set_brush_prop(e.handle, "Fill", shared);
                            }
                        }
                    }
                    if wrote_elem {
                        n_shared += 1;
                    }
                } else {
                    wrote_elem = set_color_prop(e.handle, "Fill", want);
                    wrote_brush = set_brush_color_of_prop(e.handle, "Fill", want);
                }
                let bh_now = brush_handle_of_prop(e.handle, "Fill");
                let mut now_col = 0u32;
                let mut rb_ok = false;
                if bh_now != 0 {
                    if let Some(c) = read_color_of_brush(bh_now) {
                        now_col = c;
                        rb_ok = true;
                    }
                }
                let mut n_all = 0i32;
                if selected && (!rb_ok || now_col != want) {
                    n_all = set_all_brush_colors_of_prop(e.handle, "Fill", want);
                    rb_ok = false;
                    if bh_now != 0 {
                        if let Some(c) = read_color_of_brush(bh_now) {
                            now_col = c;
                            rb_ok = true;
                        }
                    }
                }
                if wrote_elem || wrote_brush || n_all != 0 {
                    n_ind += 1;
                    logw!(
                        "[Ind] h=0x{:X} w={:.1} {} b=0x{:X} -> {:08X} (elem={} brush={} all={} rb={:08X} ok={})",
                        e.handle,
                        w,
                        if selected { "选中" } else { "正常" },
                        if selected { 0 } else { shared },
                        want,
                        wrote_elem as i32,
                        wrote_brush as i32,
                        n_all,
                        now_col,
                        rb_ok as i32
                    );
                } else if ui().ind_fail_budget > 0 {
                    ui().ind_fail_budget -= 1;
                    let fill_idx = index_from_chain(e.handle, "Fill");
                    let fill_found = fill_idx.is_some();
                    let brush_found = brush_handle_of_prop(e.handle, "Fill") != 0;
                    logw!(
                        "[IndFail] h=0x{:X} w={:.1} fillFound={} idx={} brushFound={}",
                        e.handle,
                        w,
                        fill_found as i32,
                        fill_idx.unwrap_or(0),
                        brush_found as i32
                    );
                }
            } else if (active_mask & MASK_INDICATOR) != 0 {
                if ui().restore.ind_normal != 0
                    && set_color_prop(e.handle, "Fill", ui().restore.ind_normal)
                {
                    n_undo += 1;
                }
                n_undo += restore_tinted_layers_of(
                    e.handle,
                    "Fill",
                    ui().last_ind_normal,
                    ui().last_ind_selected,
                    ui().restore.ind_normal,
                    ui().restore.ind_selected,
                    None,
                );
                if selected {
                    let target = if ui().restore.ind_selected != 0 {
                        ui().restore.ind_selected
                    } else {
                        ui().restore.ind_normal
                    };
                    if target != 0 {
                        n_undo += set_all_brush_colors_of_prop(e.handle, "Fill", target);
                    }
                }
                ind_restored = true;
            }
        } else if e.name == "BackgroundElement" {
            let btn = task_button_of(e.handle);
            let app = btn != 0 && is_app_button(btn);
            if app {
                bg_elems.insert(e.handle);
                btn_seen.insert(btn);
                ui().app_buttons.insert(btn);
                ui().btn_bg.insert(btn, e.handle);
                ensure_button_watch(btn);
                ensure_background_watcher(e.handle);
            } else {
                remove_plate(e.handle);
                sync_pulse(e.handle, false);
                continue;
            }
            let sel = btn != 0 && selected_buttons.contains(&btn);
            let hv = btn != 0 && ui().hover_buttons.contains_key(&btn);
            let (_, at) = classify_icon_bg(e.handle);
            ui().at_cache.insert(e.handle, at);
            let gates = compute_gates(mask, ext_ok, &ext, hv, sel, at);
            if gates.bg_on || gates.border_on {
                let mut want = 0u32;
                let mut stroke_want = 0u32;
                if ext_ok {
                    let t = compute_plate_targets(
                        at,
                        hv,
                        sel,
                        gates.bg_on,
                        gates.border_on,
                        &ext,
                        cmd.reserved4,
                    );
                    want = t.bg;
                    stroke_want = t.stroke;
                } else if gates.bg_on {
                    want = cmd.reserved4;
                }
                ui().bg_target.insert(e.handle, want);
                sync_pulse(e.handle, gates.bg_on && at);
                update_plate(
                    e.handle,
                    want,
                    stroke_want,
                    gates.border_on,
                    gates.bg_on && at,
                    gates.bg_on,
                );
                let stv = (at as u32) * 4 + (sel as u32) * 2 + (hv as u32);
                let prev = ui().apply_last_state.get(&e.handle).copied();
                if prev != Some(stv) {
                    ui().apply_last_state.insert(e.handle, stv);
                    if ui().apply_state_log_budget > 0 {
                        ui().apply_state_log_budget -= 1;
                        logw!(
                            "[BgState] h=0x{:X} btn=0x{:X} at={} sel={} hv={} border={} want={:08X}",
                            e.handle,
                            btn,
                            at as i32,
                            sel as i32,
                            hv as i32,
                            gates.border_on as i32,
                            want
                        );
                    }
                }
            } else {
                remove_plate(e.handle);
                sync_pulse(e.handle, false);
            }
        }
    }

    if mask & (MASK_HOVER | MASK_BORDER) != 0 {
        ui().last_hover = if mask & MASK_HOVER != 0 {
            cmd.reserved4
        } else {
            0
        };
        let stale: Vec<u64> = ui()
            .plates
            .keys()
            .copied()
            .filter(|k| !bg_elems.contains(k))
            .collect();
        let had_stale = !stale.is_empty();
        for h in stale {
            remove_plate(h);
            ui().pulsing.remove(&h);
        }
        if had_stale {
            refresh_pulse_count();
        }
        if mask & MASK_HOVER != 0 {
            let keys: Vec<u64> = ui().hover_brush_orig.keys().copied().collect();
            for k in keys {
                if hover_seen.contains(&k) {
                    continue;
                }
                if let Some(orig) = ui().hover_brush_orig.remove(&k) {
                    if set_brush_color_direct(k, orig) {
                        n_hover_undo += 1;
                    }
                }
            }
        }
    } else if (active_mask & (MASK_HOVER | MASK_BORDER)) != 0 {
        remove_all_plates();
        n_hover_undo += restore_hover_brushes();
        let st = ui();
        st.bg_target.clear();
        st.hover_brush_set.clear();
        st.attention_brush_set.clear();
        st.pulsing.clear();
        PULSE_N.store(0, Ordering::SeqCst);
        st.attn_seen_tick.clear();
        st.app_buttons.clear();
        st.btn_bg.clear();
        st.sel_buttons.clear();
        drop_all_indicator_watches();
    }
    if mask & MASK_HOVER == 0 {
        ui().last_hover = 0;
    }
    n_undo += n_hover_undo;

    {
        let stale_btns: Vec<u64> = ui()
            .btn_watch
            .keys()
            .copied()
            .filter(|k| !btn_seen.contains(k))
            .collect();
        for b in stale_btns {
            drop_button_watch(b);
        }
        let stale_ind: Vec<u64> = ui()
            .ind_watch
            .keys()
            .copied()
            .filter(|k| !ind_seen.contains(k))
            .collect();
        for h in stale_ind {
            drop_indicator_watch(h);
        }
    }

    if mask & (MASK_HOVER | MASK_BORDER) != 0 {
        let st = ui();
        if st.plates.len() != st.last_plate_n || n_hover_undo != st.last_hu {
            st.last_plate_n = st.plates.len();
            st.last_hu = n_hover_undo;
            logw!(
                "[Plate] layers={} restored={} want={:08X}",
                st.plates.len(),
                n_hover_undo,
                st.last_hover
            );
        }
    }
    if ind_restored {
        let (brush, normal) = {
            let st = ui();
            (st.shared_ind_brush, st.restore.ind_normal)
        };
        if brush != 0 && normal != 0 {
            set_brush_color_direct(brush, normal);
        }
        reset_shared_brush();
        logw!("[Shared] 图标区关闭，已丢弃共享画刷缓存");
    }
    if mask & MASK_INDICATOR != 0 {
        let st = ui();
        if st.shared_ind_brush != st.last_shared_b
            || st.shared_ind_color != st.last_shared_c
            || n_shared != st.last_shared_n
        {
            st.last_shared_b = st.shared_ind_brush;
            st.last_shared_c = st.shared_ind_color;
            st.last_shared_n = n_shared;
            logw!(
                "[Shared] b=0x{:X} color={:08X} assigned={}",
                st.shared_ind_brush,
                st.shared_ind_color,
                n_shared
            );
        }
    }

    ACTIVE_MASK.store(mask, Ordering::SeqCst);
    let n_layers = ui().plates.len() as i32;
    if n_time + n_date + n_tray + n_ind + n_layers > 0 {
        TOUCHED.store(true, Ordering::SeqCst);
    }
    logw!(
        "[Apply] seq={} mask={:X} time={} date={} tray={} ind={} layers={} undo={}",
        cmd.seq,
        mask,
        n_time,
        n_date,
        n_tray,
        n_ind,
        n_layers,
        n_undo
    );
    APPLIED.store(cmd.seq, Ordering::SeqCst);
    DIRTY.store(false, Ordering::SeqCst);
}

pub unsafe fn restore_all() {
    ui().last_hover = 0;
    drop_all_background_watchers();
    {
        let st = ui();
        if !TOUCHED.load(Ordering::SeqCst)
            && st.hover_brush_orig.is_empty()
            && st.own_bg.is_empty()
            && st.own_border.is_empty()
            && st.border_orig.is_empty()
        {
            logw!("[Restore] 从未改过色，跳过（避免误清空系统视觉状态）");
            APPLIED.store(0, Ordering::SeqCst);
            return;
        }
    }
    let v = snapshot_tree();
    let mut n = 0i32;
    let mut n_sel_layers = 0i32;
    let mut n_norm_layers = 0i32;
    let mut n_fail = 0i32;
    for e in &v {
        if e.name == "TimeInnerTextBlock" || e.name == "DateInnerTextBlock" {
            let orig = if e.name == "TimeInnerTextBlock" {
                ui().restore.time
            } else {
                ui().restore.date
            };
            if orig != 0 {
                if set_color_prop(e.handle, "Foreground", orig) {
                    n += 1;
                }
            } else if clear_color_prop(e.handle, "Foreground") {
                n += 1;
            }
        } else if e.name == "InnerTextBlock" {
            let orig = ui().restore.tray;
            if orig != 0 {
                if set_color_prop(e.handle, "Foreground", orig) {
                    n += 1;
                }
            } else if clear_color_prop(e.handle, "Foreground") {
                n += 1;
            }
        } else if e.name == "RunningIndicator" {
            let w = read_number(e.handle, "ActualWidth");
            let w_ok = w.is_some();
            let w = w.unwrap_or(-1.0);
            let selected = w_ok && w >= 10.0;
            let mut fail_n = 0i32;
            let tinted = restore_tinted_layers_of(
                e.handle,
                "Fill",
                ui().last_ind_normal,
                ui().last_ind_selected,
                ui().restore.ind_normal,
                ui().restore.ind_selected,
                Some(&mut fail_n),
            );
            let mut all_n = 0i32;
            if selected {
                let target = if ui().restore.ind_selected != 0 {
                    ui().restore.ind_selected
                } else {
                    ui().restore.ind_normal
                };
                if target != 0 {
                    all_n = set_all_brush_colors_of_prop(e.handle, "Fill", target);
                }
            }
            let normal = ui().restore.ind_normal;
            if normal != 0 && set_color_prop(e.handle, "Fill", normal) {
                n += 1;
            }
            logw!(
                "[Restore-Ind] h=0x{:X} w={}{:.1} sel={} tinted={} all={}",
                e.handle,
                if w_ok { "" } else { "?" },
                w,
                selected as i32,
                tinted,
                all_n
            );
            if selected {
                n_sel_layers += tinted + all_n;
            } else {
                n_norm_layers += tinted;
            }
            n_fail += fail_n;
        }
    }
    let ind_items: Vec<(u64, u32)> = ui().ind_brush_orig.iter().map(|(&k, &v)| (k, v)).collect();
    let ind_orig_size = ui().ind_brush_orig.len();
    let mut n_map = 0i32;
    for (h, orig) in ind_items {
        if set_brush_color_direct(h, orig) {
            n_map += 1;
        } else {
            n_fail += 1;
        }
    }
    let n_hover_back = restore_hover_brushes();
    let mut n_own = 0i32;
    let own_bg: Vec<(u64, u64)> = ui().own_bg.drain().collect();
    for (h, _) in own_bg {
        if clear_color_prop(h, "Background") {
            n_own += 1;
        }
    }
    let own_panel: Vec<(u64, u64)> = ui().own_panel_bg.drain().collect();
    for (h, b) in own_panel {
        if clear_prop_by_brush_handle(h, "Background", b) {
            n_own += 1;
        }
    }
    let own_border: Vec<(u64, u64)> = ui().own_border.drain().collect();
    for (h, _) in own_border {
        if clear_color_prop(h, "BorderBrush") {
            n_own += 1;
        }
    }
    let mut n_border_back = 0i32;
    let border_orig: Vec<(u64, u32)> = ui().border_orig.drain().collect();
    for (h, orig) in border_orig {
        if set_brush_color_direct(h, orig) {
            n_border_back += 1;
        }
    }
    ui().bg_target.clear();
    remove_all_plates();
    drop_all_button_watches();
    drop_all_indicator_watches();
    {
        let st = ui();
        st.pulsing.clear();
        PULSE_N.store(0, Ordering::SeqCst);
        st.btn_bg.clear();
        st.app_buttons.clear();
        st.sel_buttons.clear();
        st.attn_seen_tick.clear();
        st.at_cache.clear();
        st.last_hover_bg = 0;
    }
    let r = ui().restore;
    logw!(
        "[Restore] restored={} (cache t={:08X} d={:08X} g={:08X} n={:08X} s={:08X}) 选中层={} 正常层={} 画刷表={}/{} 悬停={} 自建={} 边框={}",
        n,
        r.time,
        r.date,
        r.tray,
        r.ind_normal,
        r.ind_selected,
        n_sel_layers,
        n_norm_layers,
        n_map,
        ind_orig_size,
        n_hover_back,
        n_own,
        n_border_back
    );
    if n_fail != 0 {
        logw!("[Restore] 写回失败 {} 层", n_fail);
    }
    ui().ind_brush_orig.clear();
    reset_shared_brush();
    APPLIED.store(0, Ordering::SeqCst);
}

pub unsafe fn poll_indicator_state() {
    let v = snapshot_tree();
    let mut cur: HashMap<u64, bool> = HashMap::new();
    let mut changed = false;
    for e in &v {
        if e.name != "RunningIndicator" {
            continue;
        }
        let sel = read_number(e.handle, "ActualWidth")
            .map(|w| w >= 10.0)
            .unwrap_or(false);
        cur.insert(e.handle, sel);
        if ui().ind_sel_state.get(&e.handle).copied() != Some(sel) {
            changed = true;
        }
    }
    if cur.len() != ui().ind_sel_state.len() {
        changed = true;
    }
    ui().ind_sel_state = cur;
    if changed {
        mark_urgent();
    }
}

pub unsafe fn poll_hover_state() {
    let v = snapshot_tree();
    let mut sel_buttons: HashSet<u64> = HashSet::new();
    for r in &v {
        if r.name != "RunningIndicator" {
            continue;
        }
        if read_number(r.handle, "ActualWidth").map(|x| x >= 10.0).unwrap_or(false) {
            let b = task_button_of(r.handle);
            if b != 0 {
                sel_buttons.insert(b);
            }
        }
    }
    let mut cur: HashMap<u64, bool> = HashMap::new();
    let mut changed = false;
    for e in &v {
        if e.name != "BackgroundElement" {
            continue;
        }
        if !is_task_list_button_descendant(e.handle) {
            continue;
        }
        let btn = task_button_of(e.handle);
        ensure_button_watch(btn);
        let sel = btn != 0 && sel_buttons.contains(&btn);
        let hv = btn != 0 && ui().hover_buttons.contains_key(&btn);
        let (_, at) = classify_icon_bg(e.handle);
        let st = (at as u32) * 4 + (sel as u32) * 2 + (hv as u32);
        cur.insert(e.handle, true);
        if ui().bg_state_cache.get(&e.handle).copied() != Some(st) {
            ui().bg_state_cache.insert(e.handle, st);
            changed = true;
        }
    }
    if cur.len() != ui().hover_active_cache.len() {
        changed = true;
    }
    ui().hover_active_cache = cur;
    let keys: Vec<u64> = ui().bg_state_cache.keys().copied().collect();
    let active: HashSet<u64> = ui().hover_active_cache.keys().copied().collect();
    for k in keys {
        if !active.contains(&k) {
            ui().bg_state_cache.remove(&k);
        }
    }
    if changed {
        mark_urgent();
    }
}

pub unsafe fn ui_poll_proc() {
    let mask = ipc().map(|ip| ip.reserved_get(0)).unwrap_or(0);
    if mask & MASK_INDICATOR != 0 {
        poll_indicator_state();
    }
    if mask & MASK_HOVER != 0 {
        poll_hover_state();
    }
}

pub unsafe fn ui_apply_proc() {
    apply_colors();
    apply_labels();
    if let Some(ev) = ui_done_event() {
        let _ = windows::Win32::System::Threading::SetEvent(ev);
    }
}

pub unsafe fn ui_labels_proc() {
    apply_labels();
    if let Some(ev) = ui_done_event() {
        let _ = windows::Win32::System::Threading::SetEvent(ev);
    }
}

pub unsafe fn ui_restore_proc() {
    restore_all();
    apply_labels();
    if let Some(ev) = ui_done_event() {
        let _ = windows::Win32::System::Threading::SetEvent(ev);
    }
}

pub unsafe fn ui_unadvise_proc() {
    let mut ok = false;
    let tap = TAP_RAW.load(Ordering::SeqCst);
    if !tap.is_null() {
        if let Some(v3) = vts3() {
            ok = v3.UnadviseVisualTreeChange(tap).is_ok();
        } else if let Some(v2) = vts2() {
            ok = v2.UnadviseVisualTreeChange(tap).is_ok();
        }
    }
    ADVISED.store(false, Ordering::SeqCst);
    logw!(
        "[Tap] 退位副本已退订 ok={} tid={}",
        ok as i32,
        windows::Win32::System::Threading::GetCurrentThreadId()
    );
    if let Some(ev) = ui_done_event() {
        let _ = windows::Win32::System::Threading::SetEvent(ev);
    }
}

// ---------------------------------------------------------------- HitTest 只读探针

unsafe fn probe_read_identity(h: u64) -> (String, String) {
    let mut name = String::new();
    let mut type_name = String::new();
    let Some(chain) = get_chain(h) else {
        return (name, type_name);
    };
    if chain.source_count > 0 && !chain.sources.is_null() {
        let first = &*chain.sources;
        if !first.Name.is_null() {
            name = util::bstr_to_string(first.Name);
        }
        if !first.TargetType.is_null() {
            type_name = util::bstr_to_string(first.TargetType);
        }
    }
    if name.is_empty() {
        for p in chain.props_slice() {
            if !p.PropertyName.is_null()
                && util::bstr_eq(p.PropertyName, "Name")
                && !p.Value.is_null()
            {
                name = util::bstr_to_string(p.Value);
                break;
            }
        }
    }
    (name, type_name)
}

unsafe fn probe_uia_count(tray: HWND) {
    let created: Result<IUIAutomation, _> =
        CoCreateInstance(&CUIAutomation, None::<&windows_core::IUnknown>, CLSCTX_INPROC_SERVER);
    let ui = match created {
        Ok(u) => u,
        Err(e) => {
            logw!("[Probe] UIA hr=0x{:08X} count=-1", e.code().0 as u32);
            return;
        }
    };
    let mut last_hr = 0u32;
    let mut found = -1i32;
    match ui.ElementFromHandle(tray) {
        Ok(root) => {
            let name_val = VARIANT::from("RunningIndicator");
            let cond: Result<IUIAutomationCondition, _> =
                ui.CreatePropertyCondition(UIA_NamePropertyId, &name_val);
            match cond {
                Ok(cond) => match root.FindAll(TreeScope_Descendants, &cond) {
                    Ok(arr) => match arr.Length() {
                        Ok(n) => found = n,
                        Err(e) => last_hr = e.code().0 as u32,
                    },
                    Err(e) => last_hr = e.code().0 as u32,
                },
                Err(e) => last_hr = e.code().0 as u32,
            }
        }
        Err(e) => last_hr = e.code().0 as u32,
    }
    logw!("[Probe] UIA hr=0x{:08X} count={}", last_hr, found);
}

pub unsafe fn ui_probe_proc() {
    let tray_res = {
        let cls = util::wide_null("Shell_TrayWnd");
        FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null())
    };
    let tray = tray_res.unwrap_or_default();
    let probe_tid = windows::Win32::System::Threading::GetCurrentThreadId();
    logw!(
        "[Probe] ==== BEGIN tid={} hwnd=0x{:016X} ====",
        probe_tid,
        tray.0 as usize
    );
    let Some(d) = diag() else {
        logw!("[Probe] P1 hr=0x80004005 count=0 (no diagnostics)");
        logw!("[Probe] ==== END ====");
        return;
    };

    let dpi_sys = GetDpiForSystem();
    let dpi_tray = if !tray.0.is_null() {
        GetDpiForWindow(tray)
    } else {
        0
    };
    logw!(
        "[Probe] ENV tid={} dpiSys={} dpiTray={}",
        probe_tid,
        dpi_sys,
        dpi_tray
    );
    logw!(
        "[Probe] AFFINITY setSiteTid={} probeTid={}",
        SET_SITE_TID.load(Ordering::SeqCst),
        probe_tid
    );
    let mut layer: *mut core::ffi::c_void = core::ptr::null_mut();
    let hr_layer = match d.GetUiLayer(&mut layer) {
        Ok(()) => 0u32,
        Err(e) => e.code().0 as u32,
    };
    logw!(
        "[Probe] GetUiLayer hr=0x{:08X} ptr={:016X}",
        hr_layer,
        layer as usize
    );
    if !layer.is_null() {
        util::release_raw(layer);
    }

    let wr = if !tray.0.is_null() {
        let mut r = RECT::default();
        if GetWindowRect(tray, &mut r).is_ok() {
            r
        } else {
            RECT::default()
        }
    } else {
        RECT::default()
    };
    let mut cr = RECT::default();
    if !tray.0.is_null() && GetClientRect(tray, &mut cr).is_ok() {
        let mut tl = POINT {
            x: cr.left,
            y: cr.top,
        };
        let mut br = POINT {
            x: cr.right,
            y: cr.bottom,
        };
        let _ = ClientToScreen(tray, &mut tl);
        let _ = ClientToScreen(tray, &mut br);
        cr = RECT {
            left: tl.x,
            top: tl.y,
            right: br.x,
            bottom: br.y,
        };
    }
    let mut icons = wr;
    if wr.right > wr.left {
        icons.right = wr.left + (wr.right - wr.left) / 2;
        icons.top += 2;
        icons.bottom -= 2;
    }
    let mut dpi = if dpi_tray != 0 { dpi_tray } else { dpi_sys };
    if dpi == 0 {
        dpi = 96;
    }
    let scale = dpi as f32 / 96.0;
    let to_dip = |r: RECT| -> RECT {
        RECT {
            left: (r.left as f32 / scale) as i32,
            top: (r.top as f32 / scale) as i32,
            right: (r.right as f32 / scale) as i32,
            bottom: (r.bottom as f32 / scale) as i32,
        }
    };
    let cx = GetSystemMetrics(SM_CXSCREEN);
    let cy = GetSystemMetrics(SM_CYSCREEN);
    let rects: [RECT; 7] = [
        wr,
        cr,
        icons,
        RECT {
            left: 0,
            top: 0,
            right: 100,
            bottom: 100,
        },
        RECT {
            left: 0,
            top: 0,
            right: wr.right - wr.left,
            bottom: wr.bottom - wr.top,
        },
        to_dip(wr),
        RECT {
            left: 0,
            top: 0,
            right: cx * 96 / dpi as i32,
            bottom: cy * 96 / dpi as i32,
        },
    ];
    let labels = [
        "window",
        "client",
        "icons",
        "origin",
        "local",
        "dip-window",
        "dip-screen",
    ];
    let mut seen_ind: HashMap<u64, bool> = HashMap::new();
    let mut all_invalid_arg = true;
    for ri in 0..7 {
        let mut count: u32 = 0;
        let mut handles: *mut u64 = core::ptr::null_mut();
        let r = &rects[ri];
        let res = d.HitTest(
            WinRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            &mut count,
            &mut handles,
        );
        let hr = match &res {
            Ok(()) => 0u32,
            Err(e) => e.code().0 as u32,
        };
        if hr != 0x8007_0057 {
            // E_INVALIDARG = 0x80070057
            all_invalid_arg = false;
        }
        logw!(
            "[Probe] P1 rect={} hr=0x{:08X} count={} handles={:016X}",
            ri,
            hr,
            count,
            handles as usize
        );
        logw!(
            "[Probe] P2 rect={} label={} RECT=({},{},{},{}) count={} handles={:016X}",
            ri,
            labels[ri],
            r.left,
            r.top,
            r.right,
            r.bottom,
            count,
            handles as usize
        );
        if res.is_err() || handles.is_null() {
            continue;
        }
        let mut read_ok = 0u32;
        let mut hit_logged = 0u32;
        for i in 0..count as usize {
            let h = *handles.add(i);
            let (name, type_name) = probe_read_identity(h);
            if !name.is_empty() || !type_name.is_empty() {
                read_ok += 1;
            }
            let is_ind = name == "RunningIndicator";
            let is_rect = type_name == "Windows.UI.Xaml.Shapes.Rectangle";
            if is_ind {
                seen_ind.insert(h, true);
            }
            if (is_ind || is_rect) && hit_logged < 20 {
                logw!(
                    "[Probe] HIT h=0x{:X} name={} type={}",
                    h,
                    if name.is_empty() { "-" } else { &name },
                    if type_name.is_empty() { "-" } else { &type_name }
                );
                hit_logged += 1;
            }
        }
        logw!(
            "[Probe] P3 rect={} scanned={} readOk={} hitLogged={}",
            ri,
            count,
            read_ok,
            hit_logged
        );
        windows::Win32::System::Com::CoTaskMemFree(Some(handles as *const core::ffi::c_void));
    }
    if all_invalid_arg {
        let cap: usize = 512;
        let orig = windows::Win32::System::Com::CoTaskMemAlloc(cap * 8) as *mut u64;
        let mut n = cap as u32;
        let mut p = orig;
        let r = &rects[0];
        let res = d.HitTest(
            WinRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            &mut n,
            &mut p,
        );
        let hr_b = match &res {
            Ok(()) => 0u32,
            Err(e) => e.code().0 as u32,
        };
        logw!(
            "[Probe] BUF hr=0x{:08X} count={} p={:016X} orig={:016X}",
            hr_b,
            n,
            p as usize,
            orig as usize
        );
        if !p.is_null() && p != orig {
            windows::Win32::System::Com::CoTaskMemFree(Some(p as *const core::ffi::c_void));
        }
        if !orig.is_null() {
            windows::Win32::System::Com::CoTaskMemFree(Some(orig as *const core::ffi::c_void));
        }
    }
    logw!("[Probe] SUMMARY indCount={}", seen_ind.len());
    if !tray.0.is_null() {
        probe_uia_count(tray);
    } else {
        logw!("[Probe] UIA hr=0x80004005 count=-1");
    }
    logw!("[Probe] ==== END ====");
}
