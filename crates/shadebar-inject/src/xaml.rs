//! XAML 诊断属性链读写：画刷原色缓存、颜色/枚举写入、还原辅助。

use std::sync::atomic::Ordering;

use windows::core::{IInspectable, Result as WinResult};
use windows_core::Interface;

use crate::abi::*;
use crate::ipc::{ExtColors, MASK_BORDER, MASK_HOVER};
use crate::logw;
use crate::state::*;
use crate::util::{self, bstr_alloc, bstr_eq, bstr_free, bstr_to_string};

pub struct ChainData {
    pub source_count: u32,
    pub sources: *mut PropertyChainSource,
    pub prop_count: u32,
    pub props: *mut PropertyChainValue,
}

impl Drop for ChainData {
    fn drop(&mut self) {
        unsafe {
            if !self.props.is_null() {
                let n = self.prop_count as usize;
                let arr = core::slice::from_raw_parts_mut(self.props, n);
                for p in arr.iter_mut() {
                    bstr_free(p.Type);
                    bstr_free(p.DeclaringType);
                    bstr_free(p.ValueType);
                    bstr_free(p.ItemType);
                    bstr_free(p.Value);
                    bstr_free(p.PropertyName);
                }
                windows::Win32::System::Com::CoTaskMemFree(Some(
                    self.props as *const core::ffi::c_void,
                ));
            }
            if !self.sources.is_null() {
                let n = self.source_count as usize;
                let arr = core::slice::from_raw_parts_mut(self.sources, n);
                for s in arr.iter_mut() {
                    bstr_free(s.TargetType);
                    bstr_free(s.Name);
                }
                windows::Win32::System::Com::CoTaskMemFree(Some(
                    self.sources as *const core::ffi::c_void,
                ));
            }
        }
    }
}

impl ChainData {
    pub fn props_slice(&self) -> &[PropertyChainValue] {
        if self.props.is_null() || self.prop_count == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(self.props, self.prop_count as usize) }
        }
    }
}

pub unsafe fn get_chain(handle: u64) -> Option<ChainData> {
    let svc = vts_base()?;
    let mut source_count = 0u32;
    let mut prop_count = 0u32;
    let mut sources: *mut PropertyChainSource = core::ptr::null_mut();
    let mut props: *mut PropertyChainValue = core::ptr::null_mut();
    let res = svc.GetPropertyValuesChain(
        handle,
        &mut source_count,
        &mut sources,
        &mut prop_count,
        &mut props,
    );
    if res.is_err() {
        return None;
    }
    Some(ChainData {
        source_count,
        sources,
        prop_count,
        props,
    })
}

pub fn wtof(s: &str) -> f64 {
    let t = s.trim_start();
    if t.is_empty() {
        return 0.0;
    }
    if let Ok(v) = t.parse::<f64>() {
        return v;
    }
    // 解析数值前缀（对齐 _wtof 的宽松语义）
    let bytes = t.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut seen_digit = false;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_digit() {
            seen_digit = true;
            i += 1;
        } else if c == b'.' {
            i += 1;
        } else if c == b'e' || c == b'E' {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
                j += 1;
            }
            let mut exp_digits = false;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                exp_digits = true;
                j += 1;
            }
            if exp_digits {
                i = j;
            }
            break;
        } else {
            break;
        }
    }
    let end = i;
    if !seen_digit || end == 0 {
        return 0.0;
    }
    t[..end].parse::<f64>().unwrap_or(0.0)
}

pub fn wtoi64(s: &str) -> i64 {
    let t = s.trim_start();
    let mut chars = t.chars().peekable();
    let mut sign = 1i64;
    match chars.peek() {
        Some('-') => {
            sign = -1;
            chars.next();
        }
        Some('+') => {
            chars.next();
        }
        _ => {}
    }
    let mut val = 0i64;
    let mut any = false;
    for c in chars {
        if let Some(d) = c.to_digit(10) {
            any = true;
            val = val.wrapping_mul(10).wrapping_add(d as i64);
        } else {
            break;
        }
    }
    if any {
        val.wrapping_mul(sign)
    } else {
        0
    }
}

pub fn parsed_handle(s: &str) -> u64 {
    wtoi64(s) as u64
}

pub fn parse_color_str_rs(v: &str) -> Option<u32> {
    let rest = v.strip_prefix('#')?;
    if rest.is_empty() {
        return Some(0);
    }
    if !rest.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(rest, 16).ok()
}

pub unsafe fn parse_color_str_ptr(v: *const u16) -> Option<u32> {
    if v.is_null() {
        return None;
    }
    let s = bstr_to_string(v);
    parse_color_str_rs(&s)
}

pub unsafe fn index_from_chain(h: u64, prop_name: &str) -> Option<u32> {
    let chain = get_chain(h)?;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) {
            return Some(p.Index);
        }
    }
    None
}

pub unsafe fn read_number(h: u64, prop_name: &str) -> Option<f64> {
    let chain = get_chain(h)?;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            return Some(wtof(&bstr_to_string(p.Value)));
        }
    }
    None
}

pub unsafe fn read_prop_text(h: u64, prop_name: &str) -> Option<String> {
    let chain = get_chain(h)?;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            return Some(bstr_to_string(p.Value));
        }
    }
    None
}

pub unsafe fn read_bool_prop(h: u64, prop_name: &str) -> Option<bool> {
    let text = read_prop_text(h, prop_name)?;
    if text.is_empty() {
        return None;
    }
    if text.eq_ignore_ascii_case("true") || text == "1" {
        return Some(true);
    }
    if text.eq_ignore_ascii_case("false") || text == "0" {
        return Some(false);
    }
    None
}

pub unsafe fn read_color_of_brush(brush_h: u64) -> Option<u32> {
    let chain = get_chain(brush_h)?;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, "Color") && !p.Value.is_null() {
            if let Some(a) = parse_color_str_ptr(p.Value) {
                return Some(a);
            }
        }
    }
    None
}

pub unsafe fn read_brush_color(elem: u64, prop_name: &str) -> Option<u32> {
    if elem == 0 {
        return None;
    }
    let mut brush_h = 0u64;
    {
        let chain = get_chain(elem)?;
        for p in chain.props_slice() {
            if !p.PropertyName.is_null()
                && bstr_eq(p.PropertyName, prop_name)
                && !p.Value.is_null()
                && brush_h == 0
            {
                let cand = parsed_handle(&bstr_to_string(p.Value));
                if cand != 0 {
                    brush_h = cand;
                }
            }
        }
    }
    if brush_h == 0 {
        return None;
    }
    let mut ok = false;
    let mut out = 0u32;
    if let Some(chain) = get_chain(brush_h) {
        for p in chain.props_slice() {
            if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, "Color") && !p.Value.is_null() {
                if let Some(argb) = parse_color_str_ptr(p.Value) {
                    if ((argb >> 24) & 0xFF) != 0 || !ok {
                        out = argb;
                        ok = true;
                    }
                    if ok && ((argb >> 24) & 0xFF) != 0 {
                        break;
                    }
                }
            }
        }
    }
    if ok {
        Some(out)
    } else {
        None
    }
}

pub unsafe fn brush_handle_of_prop(elem: u64, prop_name: &str) -> u64 {
    if elem == 0 {
        return 0;
    }
    let Some(chain) = get_chain(elem) else {
        return 0;
    };
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            let cand = parsed_handle(&bstr_to_string(p.Value));
            if cand != 0 {
                return cand;
            }
        }
    }
    0
}

pub unsafe fn brush_handles_of_prop(elem: u64, prop_name: &str) -> Vec<u64> {
    let mut out = Vec::new();
    if elem == 0 {
        return out;
    }
    let Some(chain) = get_chain(elem) else {
        return out;
    };
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            let cand = parsed_handle(&bstr_to_string(p.Value));
            if cand != 0 && !out.contains(&cand) {
                out.push(cand);
            }
        }
    }
    out
}

pub unsafe fn create_instance(type_name: &str, value: &str) -> WinResult<u64> {
    let svc = match vts_base() {
        Some(s) => s,
        None => return Err(windows::core::Error::from_hresult(util::HR_E_FAIL)),
    };
    let tn = bstr_alloc(type_name);
    let val = bstr_alloc(value);
    let mut out = 0u64;
    let res = svc.CreateInstance(tn, val, &mut out);
    bstr_free(tn);
    bstr_free(val);
    res?;
    Ok(out)
}

pub unsafe fn set_color_prop(h: u64, prop_name: &str, argb: u32) -> bool {
    let Some(svc) = vts_base() else {
        return false;
    };
    if h == 0 {
        return false;
    }
    let Some(idx) = index_from_chain(h, prop_name) else {
        return false;
    };
    let color_str = format!("#{:08X}", argb);
    let brush = match create_instance("Windows.UI.Xaml.Media.SolidColorBrush", &color_str) {
        Ok(b) if b != 0 => b,
        _ => return false,
    };
    svc.SetProperty(h, brush, idx).is_ok()
}

pub unsafe fn set_enum_prop(h: u64, prop_name: &str, value_name: &str) -> bool {
    let Some(svc) = vts_base() else {
        return false;
    };
    if h == 0 {
        return false;
    }
    let Some(idx) = index_from_chain(h, prop_name) else {
        return false;
    };
    let tn = bstr_alloc("Windows.UI.Xaml.Visibility");
    let val = bstr_alloc(value_name);
    let mut out = 0u64;
    let res = svc.CreateInstance(tn, val, &mut out);
    bstr_free(tn);
    bstr_free(val);
    let hr = match &res {
        Ok(()) => 0u32,
        Err(e) => e.code().0 as u32,
    };
    if res.is_err() || out == 0 {
        logw!(
            "[Glom] CreateInstance Visibility={} hr=0x{:08X}",
            value_name,
            hr
        );
        return false;
    }
    match svc.SetProperty(h, out, idx) {
        Ok(()) => true,
        Err(e) => {
            logw!(
                "[Glom] SetProperty Visibility={} hr=0x{:08X}",
                value_name,
                e.code().0 as u32
            );
            false
        }
    }
}

pub unsafe fn new_solid_brush(argb: u32) -> u64 {
    let color_str = format!("#{:08X}", argb);
    match create_instance("Windows.UI.Xaml.Media.SolidColorBrush", &color_str) {
        Ok(b) => b,
        Err(_) => 0,
    }
}

pub unsafe fn set_brush_prop(elem: u64, prop_name: &str, brush: u64) -> bool {
    let Some(svc) = vts_base() else {
        return false;
    };
    if elem == 0 || brush == 0 {
        return false;
    }
    let Some(idx) = index_from_chain(elem, prop_name) else {
        return false;
    };
    svc.SetProperty(elem, brush, idx).is_ok()
}

pub unsafe fn clear_color_prop(h: u64, prop_name: &str) -> bool {
    let Some(svc) = vts_base() else {
        return false;
    };
    if h == 0 {
        return false;
    }
    let Some(idx) = index_from_chain(h, prop_name) else {
        return false;
    };
    svc.ClearProperty(h, idx).is_ok()
}

pub unsafe fn clear_prop_by_brush_handle(h: u64, prop_name: &str, brush: u64) -> bool {
    let Some(svc) = vts_base() else {
        return false;
    };
    if h == 0 || brush == 0 {
        return false;
    }
    let Some(chain) = get_chain(h) else {
        return false;
    };
    let mut ok = false;
    for p in chain.props_slice() {
        if p.PropertyName.is_null()
            || !bstr_eq(p.PropertyName, prop_name)
            || p.Value.is_null()
        {
            continue;
        }
        if parsed_handle(&bstr_to_string(p.Value)) != brush {
            continue;
        }
        ok = svc.ClearProperty(h, p.Index).is_ok();
        break;
    }
    ok
}

pub unsafe fn set_brush_color_direct(brush_h: u64, argb: u32) -> bool {
    let Some(svc) = vts_base() else {
        return false;
    };
    if brush_h == 0 {
        return false;
    }
    let Some(idx) = index_from_chain(brush_h, "Color") else {
        return false;
    };
    let color_str = format!("#{:08X}", argb);
    let color_obj = match create_instance("Windows.UI.Color", &color_str) {
        Ok(c) if c != 0 => c,
        _ => return false,
    };
    svc.SetProperty(brush_h, color_obj, idx).is_ok()
}

pub unsafe fn set_brush_color_of_prop(elem: u64, prop_name: &str, argb: u32) -> bool {
    let bh = brush_handle_of_prop(elem, prop_name);
    if bh != 0 {
        set_brush_color_direct(bh, argb)
    } else {
        false
    }
}

pub unsafe fn set_all_brush_colors_of_prop(elem: u64, prop_name: &str, argb: u32) -> i32 {
    let Some(_svc) = vts_base() else {
        return 0;
    };
    let Some(chain) = get_chain(elem) else {
        return 0;
    };
    let mut n = 0;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            let cand = parsed_handle(&bstr_to_string(p.Value));
            if cand != 0 && set_brush_color_direct(cand, argb) {
                n += 1;
            }
        }
    }
    n
}

pub unsafe fn record_brush_origins(elem: u64, prop_name: &str) -> i32 {
    let Some(_svc) = vts_base() else {
        return 0;
    };
    if elem == 0 {
        return 0;
    }
    let Some(chain) = get_chain(elem) else {
        return 0;
    };
    let state = ui();
    let mut n = 0;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            let cand = parsed_handle(&bstr_to_string(p.Value));
            if cand == 0 || state.ind_brush_orig.contains_key(&cand) {
                continue;
            }
            let Some(mut c) = read_color_of_brush(cand) else {
                continue;
            };
            if state.last_ind_selected != 0
                && c == state.last_ind_selected
                && state.restore.ind_selected != 0
            {
                c = state.restore.ind_selected;
            } else if state.last_ind_normal != 0
                && c == state.last_ind_normal
                && state.restore.ind_normal != 0
            {
                c = state.restore.ind_normal;
            }
            state.ind_brush_orig.insert(cand, c);
            n += 1;
        }
    }
    n
}

pub unsafe fn restore_tinted_layers_of(
    elem: u64,
    prop_name: &str,
    tint_normal: u32,
    tint_selected: u32,
    orig_normal: u32,
    orig_selected: u32,
    out_fail: Option<&mut i32>,
) -> i32 {
    let Some(_svc) = vts_base() else {
        return 0;
    };
    if elem == 0 || (orig_normal == 0 && orig_selected == 0) {
        return 0;
    }
    let Some(chain) = get_chain(elem) else {
        return 0;
    };
    let mut n = 0;
    let mut fails = 0;
    for p in chain.props_slice() {
        if !p.PropertyName.is_null() && bstr_eq(p.PropertyName, prop_name) && !p.Value.is_null() {
            let cand = parsed_handle(&bstr_to_string(p.Value));
            if cand == 0 {
                continue;
            }
            let Some(c) = read_color_of_brush(cand) else {
                continue;
            };
            let mut target = 0u32;
            if tint_selected != 0 && c == tint_selected {
                target = orig_selected;
            } else if tint_normal != 0 && c == tint_normal {
                target = orig_normal;
            }
            if target == 0 || c == target {
                continue;
            }
            if set_brush_color_direct(cand, target) {
                n += 1;
            } else {
                fails += 1;
            }
        }
    }
    if let Some(f) = out_fail {
        *f += fails;
    }
    n
}

pub unsafe fn reset_shared_brush() {
    let state = ui();
    state.shared_ind_brush = 0;
    state.shared_ind_color = 0;
}

pub unsafe fn ensure_shared_brush(argb: u32) -> u64 {
    let state = ui();
    if state.shared_ind_brush != 0 && state.shared_ind_color == argb {
        return state.shared_ind_brush;
    }
    if state.shared_ind_brush != 0 && set_brush_color_direct(state.shared_ind_brush, argb) {
        state.shared_ind_color = argb;
        return state.shared_ind_brush;
    }
    let b = new_solid_brush(argb);
    if b == 0 {
        reset_shared_brush();
        return 0;
    }
    state.shared_ind_brush = b;
    state.shared_ind_color = argb;
    b
}

// ---------------------------------------------------------------- 颜色分类与日志

pub fn looks_like_attention_color(c: &Color) -> bool {
    c.R >= 120 && (c.R as i32) > (c.G as i32) + 30 && (c.R as i32) > (c.B as i32) + 30
}

pub unsafe fn task_button_state(bg: u64) -> Option<(bool, bool, bool)> {
    let Some(btn) = non_zero(task_button_of(bg)) else {
        return None;
    };
    let ok_h = read_bool_prop(btn, "IsPointerOver");
    let ok_a = read_bool_prop(btn, "IsActive");
    let ok_r = read_bool_prop(btn, "IsRequestingAttention");
    if ok_h.is_none() && ok_a.is_none() && ok_r.is_none() {
        return None;
    }
    Some((
        ok_h.unwrap_or(false),
        ok_a.unwrap_or(false),
        ok_r.unwrap_or(false),
    ))
}

fn non_zero(v: u64) -> Option<u64> {
    if v == 0 {
        None
    } else {
        Some(v)
    }
}

pub unsafe fn classify_icon_bg(bg: u64) -> (bool, bool) {
    let mut hover = false;
    let mut attention = false;
    let Some(d) = diag() else {
        return (hover, attention);
    };
    if bg == 0 {
        return (hover, attention);
    }
    let mut insp_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    if d.GetIInspectableFromHandle(bg, &mut insp_ptr).is_err() || insp_ptr.is_null() {
        return (hover, attention);
    }
    let insp = IInspectable::from_raw(insp_ptr);
    let Ok(border) = insp.cast::<IBorder>() else {
        return (hover, attention);
    };
    let mut bg_raw: *mut core::ffi::c_void = core::ptr::null_mut();
    if border.get_Background(&mut bg_raw).is_err() || bg_raw.is_null() {
        return (hover, attention);
    }
    let bg_insp = IInspectable::from_raw(bg_raw);
    let Ok(brush) = bg_insp.cast::<ISolidColorBrush>() else {
        return (hover, attention);
    };
    let mut color = Color::default();
    if brush.get_Color(&mut color).is_err() {
        return (hover, attention);
    }

    let now = util::now_ms();
    let orange = color.A != 0 && looks_like_attention_color(&color);
    let rgb = ((color.R as u32) << 16) | ((color.G as u32) << 8) | (color.B as u32);
    let state = ui();
    if state.bg_color_log_budget > 0 {
        // 先看是否需要打日志，再决定扣预算（C++ 对预算内才记账）
    }
    let changed = match state.classify_last_rgb.get(&bg) {
        Some(&last) => last != rgb,
        None => true,
    };
    if changed {
        state.classify_last_rgb.insert(bg, rgb);
        if state.bg_color_log_budget > 0 {
            state.bg_color_log_budget -= 1;
            let argb = ((color.A as u32) << 24) | rgb;
            logw!(
                "[BgColor] h=0x{:X} argb={:08X} at={}",
                bg,
                argb,
                if orange { 1 } else { 0 }
            );
        }
    }
    if orange {
        state.attn_seen_tick.insert(bg, now);
    }

    let btn = task_button_of(bg);
    let sel_now = btn != 0 && state.sel_buttons.contains(&btn);
    let hv_now = btn != 0 && state.hover_buttons.contains_key(&btn);
    let argb = ((color.A as u32) << 24) | rgb;
    if sel_now && !orange {
        let need = match state.classify_last_sel_argb.get(&bg) {
            Some(&v) => v != argb,
            None => true,
        };
        if need && state.bg_alpha_sel_log_budget > 0 {
            state.bg_alpha_sel_log_budget -= 1;
            state.classify_last_sel_argb.insert(bg, argb);
            logw!(
                "[BgAlpha] h=0x{:X} argb={:08X} sel=1 hv={} at=0",
                bg,
                argb,
                if hv_now { 1 } else { 0 }
            );
        }
    }
    if orange {
        let need = match state.classify_attn_max.get(&bg) {
            Some(&m) => color.A > m,
            None => true,
        };
        if need && color.A >= 0xF0 && state.bg_alpha_attn_log_budget > 0 {
            state.bg_alpha_attn_log_budget -= 1;
            state.classify_attn_max.insert(bg, color.A);
            logw!(
                "[BgAlpha] h=0x{:X} argb={:08X} sel={} hv={} at=1",
                bg,
                argb,
                if sel_now { 1 } else { 0 },
                if hv_now { 1 } else { 0 }
            );
        }
    }

    if orange {
        attention = true;
    } else {
        let recent = matches!(state.attn_seen_tick.get(&bg), Some(&t) if now.saturating_sub(t) < 300);
        if recent {
            attention = true;
        } else if color.A != 0 && color.R == color.G && color.G == color.B {
            hover = true;
        }
    }
    (hover, attention)
}

// 兼容旧命名：只算悬停/通知
pub unsafe fn classify_icon_bg_into(bg: u64, hover: Option<&mut bool>, attention: Option<&mut bool>) {
    let (h, a) = classify_icon_bg(bg);
    if let Some(hv) = hover {
        *hv = h;
    }
    if let Some(at) = attention {
        *at = a;
    }
}

/// 轮询/全量扫描共用：当前掩码下四态开关。
pub struct Gate {
    pub bg_on: bool,
    pub border_on: bool,
}

pub unsafe fn compute_gates(
    mask: u32,
    ext_ok: bool,
    ext: &ExtColors,
    hv: bool,
    sel: bool,
    at: bool,
) -> Gate {
    let bg_gate = !ext_ok || ext.bg_gate_on();
    let bg_on = (mask & MASK_HOVER) != 0 && bg_gate;
    let border_on = ext_ok && (mask & MASK_BORDER) != 0 && ext.border_on() && (hv || sel) && !at;
    Gate { bg_on, border_on }
}

pub unsafe fn ext_snapshot() -> Option<ExtColors> {
    if !ext_ready() {
        return None;
    }
    ipc_ext().map(ExtColors::from_raw)
}

pub unsafe fn current_mask() -> u32 {
    ipc().map(|ip| ip.reserved_get(0)).unwrap_or(0)
}

pub fn mark_dirty() {
    DIRTY.store(true, Ordering::SeqCst);
}

pub fn mark_urgent() {
    DIRTY.store(true, Ordering::SeqCst);
    URGENT.store(true, Ordering::SeqCst);
}
