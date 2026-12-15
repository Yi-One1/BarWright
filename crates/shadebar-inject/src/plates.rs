//! 图标底色/边框自有图层、悬停/尺寸/属性监听与通知脉动。

use std::panic::{catch_unwind, AssertUnwindSafe};

use windows::core::{HSTRING, IInspectable};
use windows::Foundation::PropertyValue;
use windows::Win32::System::WinRT::{RoActivateInstance, RoGetActivationFactory};
use windows_core::Interface;

use crate::abi::*;
use crate::ipc::ExtColors;
use crate::logw;
use crate::state::*;
use crate::util;
use crate::xaml;

// ---------------------------------------------------------------- 纯逻辑

pub const HOVER_ON_SELECTED_BOOST_PCT: i32 = 20;
pub const FADE_IN_TICKS: i64 = 70 * 10000;
pub const FADE_OUT_TICKS: i64 = 50 * 10000;
pub const FADE_YIELD_TICKS: i64 = 25 * 10000;
pub const PULSE_LOW: f64 = 0.3;
pub const PULSE_HALF_TICKS: i64 = 750 * 10000;
pub const PULSE_BLINKS: f64 = 2.0;
pub const PULSE_SETTLE_MS: u64 = 3400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlateTargets {
    pub bg: u32,
    pub stroke: u32,
}

pub fn boost_alpha(argb: u32, pct: i32) -> u32 {
    let a = (argb >> 24) & 0xFF;
    if a == 0 {
        return argb;
    }
    let add = (255 * pct as u32 + 50) / 100;
    let sum = a + add;
    let out = if sum > 255 { 255 } else { sum };
    (argb & 0x00FF_FFFF) | (out << 24)
}

pub fn compute_plate_targets(
    at: bool,
    hv: bool,
    sel: bool,
    bg_on: bool,
    border_on: bool,
    ext: &ExtColors,
    hover_bg: u32,
) -> PlateTargets {
    let mut t = PlateTargets::default();
    if bg_on {
        t.bg = if at {
            ext.attention_bg
        } else if hv {
            if sel {
                boost_alpha(hover_bg, HOVER_ON_SELECTED_BOOST_PCT)
            } else {
                hover_bg
            }
        } else if sel {
            ext.selected_bg
        } else {
            ext.default_bg
        };
    }
    if border_on {
        t.stroke = if hv {
            if sel {
                boost_alpha(ext.border_hover, HOVER_ON_SELECTED_BOOST_PCT)
            } else {
                ext.border_hover
            }
        } else if sel {
            ext.border_selected
        } else {
            0
        };
    }
    t
}

pub fn fmt_len(v: f64) -> String {
    if v.is_nan() {
        "auto".to_string()
    } else if v > 1e8 {
        "inf".to_string()
    } else {
        format!("{:.1}", v)
    }
}

pub fn to_winrt_color(argb: u32) -> Color {
    Color {
        A: (argb >> 24) as u8,
        R: (argb >> 16) as u8,
        G: (argb >> 8) as u8,
        B: argb as u8,
    }
}

pub fn color_to_argb(c: &Color) -> u32 {
    ((c.A as u32) << 24) | ((c.R as u32) << 16) | ((c.G as u32) << 8) | (c.B as u32)
}

unsafe fn hstring_raw(h: &HSTRING) -> *mut core::ffi::c_void {
    core::mem::transmute_copy(h)
}

fn double_ref(v: f64) -> *mut core::ffi::c_void {
    let cached = {
        let got = ui().double_refs;
        match got {
            Some(t) => t,
            None => {
                let Ok(i0) = PropertyValue::CreateDouble(0.0) else {
                    return core::ptr::null_mut();
                };
                let Ok(ilow) = PropertyValue::CreateDouble(0.3) else {
                    return core::ptr::null_mut();
                };
                let Ok(i1) = PropertyValue::CreateDouble(1.0) else {
                    return core::ptr::null_mut();
                };
                let t = (
                    i0.into_raw() as usize,
                    ilow.into_raw() as usize,
                    i1.into_raw() as usize,
                );
                ui().double_refs = Some(t);
                t
            }
        }
    };
    let raw = if v >= 1.0 {
        cached.2
    } else if v <= 0.0 {
        cached.0
    } else {
        cached.1
    };
    raw as *mut core::ffi::c_void
}

pub unsafe fn new_winrt_brush(argb: u32) -> Option<ISolidColorBrush> {
    let cls = HSTRING::from("Windows.UI.Xaml.Media.SolidColorBrush");
    let insp = RoActivateInstance(&cls).ok()?;
    let brush: ISolidColorBrush = insp.cast().ok()?;
    let _ = brush.put_Color(to_winrt_color(argb));
    Some(brush)
}

// ---------------------------------------------------------------- 文字/几何工具

pub unsafe fn apply_plate_colors(p: &mut IconPlate, bg: u32, stroke: u32) {
    if let Some(b) = &p.bg {
        let _ = b.put_Color(to_winrt_color(bg));
    }
    if let Some(s) = &p.stroke {
        let _ = s.put_Color(to_winrt_color(stroke));
    }
    p.shown_bg = bg;
    p.shown_stroke = stroke;
}

pub unsafe fn ensure_fade_objects(p: &mut IconPlate) -> bool {
    if p.fade_sb.is_some() && p.fade_anim.is_some() && p.fade_timeline.is_some() {
        return true;
    }
    let sb_cls = HSTRING::from("Windows.UI.Xaml.Media.Animation.Storyboard");
    let anim_cls = HSTRING::from("Windows.UI.Xaml.Media.Animation.DoubleAnimation");
    let Ok(sb_insp) = RoActivateInstance(&sb_cls) else {
        return false;
    };
    let Ok(anim_insp) = RoActivateInstance(&anim_cls) else {
        return false;
    };
    let Ok(sb) = sb_insp.cast::<IStoryboard>() else {
        return false;
    };
    let Ok(anim) = anim_insp.cast::<IDoubleAnimation>() else {
        return false;
    };
    let Ok(timeline) = anim_insp.cast::<ITimeline>() else {
        return false;
    };
    let Ok(statics) = RoGetActivationFactory::<IStoryboardStatics>(&sb_cls) else {
        return false;
    };
    let Ok(target) = p.ui.cast::<IDependencyObject>() else {
        return false;
    };
    if statics
        .SetTarget(timeline.as_raw(), target.as_raw())
        .is_err()
    {
        return false;
    }
    let path = HSTRING::from("Opacity");
    if statics
        .SetTargetProperty(timeline.as_raw(), hstring_raw(&path))
        .is_err()
    {
        return false;
    }

    let ease_cls = HSTRING::from("Windows.UI.Xaml.Media.Animation.CubicEase");
    if let Ok(ease_insp) = RoActivateInstance(&ease_cls) {
        if let Ok(ease_base) = ease_insp.cast::<IEasingFunctionBase>() {
            let _ = ease_base.put_EasingMode(EASING_EASE_OUT);
            let _ = anim.put_EasingFunction(ease_base.as_raw());
        }
    }
    let _ = anim.put_From(core::ptr::null_mut());

    let mut kids_ptr: *mut IVectorTimeline = core::ptr::null_mut();
    if sb.get_Children(&mut kids_ptr).is_err() || kids_ptr.is_null() {
        return false;
    }
    let kids = IVectorTimeline::from_raw(kids_ptr as *mut core::ffi::c_void);
    if kids.Append(timeline.as_raw()).is_err() {
        return false;
    }
    p.fade_sb = Some(sb);
    p.fade_anim = Some(anim);
    p.fade_timeline = Some(timeline);
    true
}

pub unsafe fn fade_plate_to(p: &mut IconPlate, target: f64, dur_ticks: i64) {
    if p.target_op == target && dur_ticks == 0 {
        return;
    }
    if !ensure_fade_objects(p) {
        let _ = p.ui.put_Opacity(target);
        p.target_op = target;
        return;
    }
    let to_ref = double_ref(target);
    if to_ref.is_null() {
        let _ = p.ui.put_Opacity(target);
        p.target_op = target;
        return;
    }
    let want_dur = if dur_ticks != 0 {
        dur_ticks
    } else if target > 0.0 {
        FADE_IN_TICKS
    } else {
        FADE_OUT_TICKS
    };
    if let Some(anim) = &p.fade_anim {
        let _ = anim.put_To(to_ref);
    }
    if want_dur != p.last_dur_ticks {
        if let Some(tl) = &p.fade_timeline {
            let _ = tl.put_Duration(Duration {
                TimeSpan: want_dur,
                Type: DURATION_TIMESPAN,
            });
        }
        p.last_dur_ticks = want_dur;
    }
    if let Some(sb) = &p.fade_sb {
        let _ = sb.Begin();
    }
    let _ = p.ui.put_Opacity(target);
    p.target_op = target;
}

pub unsafe fn stop_plate_fade(p: &mut IconPlate) {
    let _ = p.ui.put_Opacity(1.0);
    if let Some(sb) = &p.fade_sb {
        let _ = sb.Stop();
    }
    p.target_op = -1.0;
}

pub unsafe fn yield_prev_hover(new_bg: u64) {
    let old = ui().last_hover_bg;
    if old != 0 && old != new_bg {
        if let Some(p) = ui().plates.get_mut(&old) {
            if p.target_op == 0.0 {
                fade_plate_to(p, 0.0, FADE_YIELD_TICKS);
            }
        }
    }
    ui().last_hover_bg = new_bg;
}

pub unsafe fn start_pulse(p: &mut IconPlate) {
    if !ensure_fade_objects(p) {
        let _ = p.ui.put_Opacity(1.0);
        p.target_op = -1.0;
        return;
    }
    if let Some(sb) = &p.fade_sb {
        let _ = sb.Stop();
    }
    if let Some(anim) = &p.fade_anim {
        let _ = anim.put_From(double_ref(1.0));
        let _ = anim.put_To(double_ref(PULSE_LOW));
    }
    if let Some(tl) = &p.fade_timeline {
        let _ = tl.put_AutoReverse(true);
        let _ = tl.put_RepeatBehavior(RepeatBehavior {
            Count: PULSE_BLINKS,
            Duration: 0,
            Type: REPEAT_COUNT,
        });
        let _ = tl.put_Duration(Duration {
            TimeSpan: PULSE_HALF_TICKS,
            Type: DURATION_TIMESPAN,
        });
    }
    if let Some(sb) = &p.fade_sb {
        let _ = sb.Begin();
    }
    let _ = p.ui.put_Opacity(1.0);
    p.target_op = -1.0;
    p.pulse_start = util::now_ms();
}

pub unsafe fn stop_pulse(p: &mut IconPlate) {
    if let Some(sb) = &p.fade_sb {
        let _ = sb.Stop();
    }
    if let Some(anim) = &p.fade_anim {
        let _ = anim.put_From(core::ptr::null_mut());
    }
    if let Some(tl) = &p.fade_timeline {
        let _ = tl.put_AutoReverse(false);
        let _ = tl.put_RepeatBehavior(RepeatBehavior {
            Count: 1.0,
            Duration: 0,
            Type: REPEAT_COUNT,
        });
    }
    p.last_dur_ticks = -1;
    let _ = p.ui.put_Opacity(1.0);
    p.target_op = -1.0;
    p.pulse_start = 0;
}

pub fn refresh_pulse_count() {
    let mut n: i32 = 0;
    let state = ui();
    for h in state.pulsing.iter() {
        if let Some(p) = state.plates.get(h) {
            if p.pulse_start != 0 {
                n += 1;
            }
        }
    }
    PULSE_N.store(n, std::sync::atomic::Ordering::SeqCst);
}

pub unsafe fn sync_pulse(bg_h: u64, at: bool) {
    if ui().trace_freeze {
        return;
    }
    if at {
        if !ui().pulsing.contains(&bg_h) {
            if let Some(p) = ui().plates.get_mut(&bg_h) {
                start_pulse(p);
            }
            ui().pulsing.insert(bg_h);
        }
    } else if ui().pulsing.remove(&bg_h) {
        if let Some(p) = ui().plates.get_mut(&bg_h) {
            stop_pulse(p);
        }
    }
    refresh_pulse_count();
}

pub unsafe fn ui_pulse_settle_proc() {
    let now = util::now_ms();
    let keys: Vec<u64> = ui().pulsing.iter().copied().collect();
    for h in keys {
        let age = match ui().plates.get(&h) {
            Some(p) if p.pulse_start != 0 => now.saturating_sub(p.pulse_start),
            _ => continue,
        };
        if age < PULSE_SETTLE_MS {
            continue;
        }
        if let Some(p) = ui().plates.get_mut(&h) {
            p.pulse_start = 0;
            if let Some(sb) = &p.fade_sb {
                let _ = sb.Stop();
            }
            let _ = p.ui.put_Opacity(1.0);
            p.target_op = -1.0;
        }
    }
    refresh_pulse_count();
}

// ---------------------------------------------------------------- 图层

pub unsafe fn apply_plate_geometry(p: &mut IconPlate, border_on: bool) {
    let state = border_on as i32;
    if p.applied_border_on == state {
        return;
    }
    p.applied_border_on = state;
    let mut m = p.base_margin;
    if !border_on {
        m.Left += p.system_stroke.Left;
        m.Top += p.system_stroke.Top;
        m.Right += p.system_stroke.Right;
        m.Bottom += p.system_stroke.Bottom;
    }
    if let Ok(fe) = p.ui.cast::<IFrameworkElement>() {
        let _ = fe.put_Margin(m);
    }
    let thickness = if border_on {
        Thickness {
            Left: 1.0,
            Top: 1.0,
            Right: 1.0,
            Bottom: 1.0,
        }
    } else {
        Thickness::default()
    };
    let _ = p.border.put_BorderThickness(thickness);
}

pub unsafe fn bounds_in_parent(
    e: &IFrameworkElement,
    rel: &IFrameworkElement,
) -> Option<Rect> {
    let mut w = 0.0;
    let mut h = 0.0;
    if e.get_ActualWidth(&mut w).is_err() || e.get_ActualHeight(&mut h).is_err() {
        return None;
    }
    let self_ui = e.cast::<IUIElement>().ok()?;
    let other_ui = rel.cast::<IUIElement>().ok()?;
    let mut tr_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    if self_ui
        .TransformToVisual(other_ui.as_raw(), &mut tr_ptr)
        .is_err()
        || tr_ptr.is_null()
    {
        return None;
    }
    let tr = IGeneralTransform::from_raw(tr_ptr);
    let local = Rect {
        X: 0.0,
        Y: 0.0,
        Width: w as f32,
        Height: h as f32,
    };
    let mut out = Rect::default();
    if tr.TransformBounds(local, &mut out).is_err() {
        return None;
    }
    Some(out)
}

pub unsafe fn log_plate_geom(
    p: &mut IconPlate,
    bg_h: u64,
    our_x: f64,
    our_y: f64,
    our_w: f64,
    our_h: f64,
    our_margin: [f64; 4],
    our_align_h: i32,
    our_align_v: i32,
) {
    if p.geom_logged {
        return;
    }
    p.geom_logged = true;
    if ui().plate_geom_budget <= 0 {
        return;
    }
    ui().plate_geom_budget -= 1;
    let (pt, pn) = {
        let t = tree_lock();
        (
            t.type_map.get(&p.parent).cloned().unwrap_or_else(|| "?".into()),
            t.name_map.get(&p.parent).cloned().unwrap_or_default(),
        )
    };
    logw!(
        "[Geom] bg=0x{:X} parent={}/{} {:.0}x{:.0}",
        bg_h,
        pt,
        pn,
        p.geom_parent_w,
        p.geom_parent_h
    );
    logw!(
        "[Geom]   sys  rect=({:.1},{:.1}) {:.1}x{:.1} margin={:.1},{:.1},{:.1},{:.1} pad={:.1},{:.1},{:.1},{:.1} corner={:.1} align={}/{}",
        p.geom_sys_x, p.geom_sys_y, p.geom_sys_w, p.geom_sys_h,
        p.geom_sys_margin[0], p.geom_sys_margin[1], p.geom_sys_margin[2], p.geom_sys_margin[3],
        p.geom_sys_pad[0], p.geom_sys_pad[1], p.geom_sys_pad[2], p.geom_sys_pad[3],
        p.geom_corner, p.geom_sys_align_h, p.geom_sys_align_v
    );
    logw!(
        "[Geom]   ours rect=({:.1},{:.1}) {:.1}x{:.1} margin={:.1},{:.1},{:.1},{:.1} align={}/{} border={}",
        our_x, our_y, our_w, our_h,
        our_margin[0], our_margin[1], our_margin[2], our_margin[3],
        our_align_h, our_align_v, p.applied_border_on
    );
    logw!(
        "[Geom]   delta w={:+.1} h={:+.1} x={:+.1} y={:+.1}",
        our_w - p.geom_sys_w,
        our_h - p.geom_sys_h,
        our_x - p.geom_sys_x,
        our_y - p.geom_sys_y
    );
}

pub unsafe fn copy_box_model(
    src: &IFrameworkElement,
    dst: &IFrameworkElement,
    src_border: Option<&IBorder>,
    dst_border: &IBorder,
) {
    let mut v = 0.0f64;
    macro_rules! copy_f64 {
        ($get:ident, $put:ident) => {
            if src.$get(&mut v).is_ok() {
                let _ = dst.$put(v);
            }
        };
    }
    copy_f64!(get_Width, put_Width);
    copy_f64!(get_Height, put_Height);
    copy_f64!(get_MinWidth, put_MinWidth);
    copy_f64!(get_MinHeight, put_MinHeight);
    copy_f64!(get_MaxWidth, put_MaxWidth);
    copy_f64!(get_MaxHeight, put_MaxHeight);

    let mut ha = ALIGN_STRETCH;
    if src.get_HorizontalAlignment(&mut ha).is_ok() {
        let _ = dst.put_HorizontalAlignment(ha);
    }
    let mut va = ALIGN_STRETCH;
    if src.get_VerticalAlignment(&mut va).is_ok() {
        let _ = dst.put_VerticalAlignment(va);
    }
    let mut margin = Thickness::default();
    if src.get_Margin(&mut margin).is_ok() {
        let _ = dst.put_Margin(margin);
    }
    if let Some(sb) = src_border {
        let mut bt = Thickness::default();
        if sb.get_BorderThickness(&mut bt).is_ok() {
            let mut m = Thickness::default();
            if dst.get_Margin(&mut m).is_ok() {
                m.Left += bt.Left;
                m.Top += bt.Top;
                m.Right += bt.Right;
                m.Bottom += bt.Bottom;
                let _ = dst.put_Margin(m);
            }
        }
        let mut pad = Thickness::default();
        if sb.get_Padding(&mut pad).is_ok() {
            let _ = dst_border.put_Padding(pad);
        }
        let mut cr = CornerRadius::default();
        if sb.get_CornerRadius(&mut cr).is_ok() {
            let _ = dst_border.put_CornerRadius(cr);
        }
    }

    let mut h_align = ALIGN_STRETCH;
    let mut v_align = ALIGN_STRETCH;
    let _ = src.get_HorizontalAlignment(&mut h_align);
    let _ = src.get_VerticalAlignment(&mut v_align);
    let mut actual_w = 0.0;
    let mut actual_h = 0.0;
    let _ = src.get_ActualWidth(&mut actual_w);
    let _ = src.get_ActualHeight(&mut actual_h);
    let mut self_w = 0.0;
    let mut self_h = 0.0;
    let _ = dst.get_Width(&mut self_w);
    let _ = dst.get_Height(&mut self_h);
    if h_align != ALIGN_STRETCH && actual_w > 0.0 && self_w.is_nan() {
        let _ = dst.put_Width(actual_w);
    }
    if v_align != ALIGN_STRETCH && actual_h > 0.0 && self_h.is_nan() {
        let _ = dst.put_Height(actual_h);
    }
}

pub unsafe fn log_box_model(bg_h: u64, fe: &IFrameworkElement) {
    if ui().box_budget <= 0 {
        return;
    }
    ui().box_budget -= 1;
    let mut w = 0.0;
    let mut h = 0.0;
    let mut min_w = 0.0;
    let mut min_h = 0.0;
    let mut max_w = 0.0;
    let mut max_h = 0.0;
    let _ = fe.get_Width(&mut w);
    let _ = fe.get_Height(&mut h);
    let _ = fe.get_MinWidth(&mut min_w);
    let _ = fe.get_MinHeight(&mut min_h);
    let _ = fe.get_MaxWidth(&mut max_w);
    let _ = fe.get_MaxHeight(&mut max_h);
    let mut ha = ALIGN_STRETCH;
    let mut va = ALIGN_STRETCH;
    let _ = fe.get_HorizontalAlignment(&mut ha);
    let _ = fe.get_VerticalAlignment(&mut va);
    let mut aw = 0.0;
    let mut ah = 0.0;
    let _ = fe.get_ActualWidth(&mut aw);
    let _ = fe.get_ActualHeight(&mut ah);
    logw!(
        "[Box] h=0x{:X} w={} h={} min={}/{} max={}/{} align={}/{} actual={:.1} x {:.1}",
        bg_h,
        fmt_len(w),
        fmt_len(h),
        fmt_len(min_w),
        fmt_len(min_h),
        fmt_len(max_w),
        fmt_len(max_h),
        ha,
        va,
        aw,
        ah
    );
}

pub unsafe fn create_plate(bg_h: u64, parent_h: u64) -> Option<IconPlate> {
    let cls = HSTRING::from("Windows.UI.Xaml.Controls.Border");
    let insp = RoActivateInstance(&cls).ok()?;
    let border: IBorder = insp.cast().ok()?;
    let ui_obj: IUIElement = insp.cast().ok()?;
    let bg = new_winrt_brush(0)?;
    let stroke = new_winrt_brush(0)?;
    if let Ok(bg_brush) = bg.cast::<IBrush>() {
        let _ = border.put_Background(bg_brush.as_raw());
    }
    if let Ok(stroke_brush) = stroke.cast::<IBrush>() {
        let _ = border.put_BorderBrush(stroke_brush.as_raw());
    }
    let _ = border.put_BorderThickness(Thickness::default());

    let mut plate = IconPlate {
        parent: 0,
        border,
        ui: ui_obj,
        sys_ui: None,
        bg: Some(bg),
        stroke: Some(stroke),
        sys_brush: None,
        sys_orig: 0,
        shown_bg: 0,
        shown_stroke: 0,
        fade_sb: None,
        fade_anim: None,
        fade_timeline: None,
        target_op: 0.0,
        checked_at: 0,
        last_dur_ticks: -1,
        pulse_start: 0,
        geom_logged: false,
        geom_valid: false,
        geom_tries: 0,
        geom_sys_x: 0.0,
        geom_sys_y: 0.0,
        geom_sys_w: 0.0,
        geom_sys_h: 0.0,
        geom_parent_w: 0.0,
        geom_parent_h: 0.0,
        geom_sys_margin: [0.0; 4],
        geom_sys_pad: [0.0; 4],
        geom_corner: 0.0,
        geom_sys_align_h: -1,
        geom_sys_align_v: -1,
        base_margin: Thickness::default(),
        system_stroke: Thickness::default(),
        applied_border_on: -1,
    };

    if let Some(d) = diag() {
        let mut sys_raw: *mut core::ffi::c_void = core::ptr::null_mut();
        if d.GetIInspectableFromHandle(bg_h, &mut sys_raw).is_ok() && !sys_raw.is_null() {
            let sys_insp = IInspectable::from_raw(sys_raw);
            if let Ok(sys_border) = sys_insp.cast::<IBorder>() {
                let mut cr = CornerRadius::default();
                if sys_border.get_CornerRadius(&mut cr).is_ok() {
                    let _ = plate.border.put_CornerRadius(cr);
                }
            }
            if let Ok(sys_fe) = sys_insp.cast::<IFrameworkElement>() {
                if let Ok(our_fe) = insp.cast::<IFrameworkElement>() {
                    let sys_border = sys_insp.cast::<IBorder>().ok();
                    copy_box_model(&sys_fe, &our_fe, sys_border.as_ref(), &plate.border);
                    let mut sys_stroke = Thickness::default();
                    if let Some(sb) = &sys_border {
                        let _ = sb.get_BorderThickness(&mut sys_stroke);
                    }
                    plate.system_stroke = sys_stroke;
                    let mut sys_margin = Thickness::default();
                    if sys_fe.get_Margin(&mut sys_margin).is_ok() {
                        plate.base_margin = sys_margin;
                    } else {
                        let mut our_margin = Thickness::default();
                        if our_fe.get_Margin(&mut our_margin).is_ok() {
                            our_margin.Left -= sys_stroke.Left;
                            our_margin.Top -= sys_stroke.Top;
                            our_margin.Right -= sys_stroke.Right;
                            our_margin.Bottom -= sys_stroke.Bottom;
                            plate.base_margin = our_margin;
                        }
                    }
                }
                log_box_model(bg_h, &sys_fe);

                // 布局取证（只读）
                {
                    let mut par_raw: *mut core::ffi::c_void = core::ptr::null_mut();
                    if d.GetIInspectableFromHandle(parent_h, &mut par_raw).is_ok()
                        && !par_raw.is_null()
                    {
                        let par_insp = IInspectable::from_raw(par_raw);
                        if let Ok(par_el) = par_insp.cast::<IFrameworkElement>() {
                            if let Some(sr) = bounds_in_parent(&sys_fe, &par_el) {
                                plate.geom_valid = true;
                                plate.geom_sys_x = sr.X as f64;
                                plate.geom_sys_y = sr.Y as f64;
                                plate.geom_sys_w = sr.Width as f64;
                                plate.geom_sys_h = sr.Height as f64;
                            }
                            let mut pw = 0.0;
                            let mut ph = 0.0;
                            let _ = par_el.get_ActualWidth(&mut pw);
                            let _ = par_el.get_ActualHeight(&mut ph);
                            plate.geom_parent_w = pw;
                            plate.geom_parent_h = ph;
                        }
                    }
                    let mut mt = Thickness::default();
                    if sys_fe.get_Margin(&mut mt).is_ok() {
                        plate.geom_sys_margin = [mt.Left, mt.Top, mt.Right, mt.Bottom];
                    }
                    let mut ha = ALIGN_STRETCH;
                    let mut va = ALIGN_STRETCH;
                    let _ = sys_fe.get_HorizontalAlignment(&mut ha);
                    let _ = sys_fe.get_VerticalAlignment(&mut va);
                    plate.geom_sys_align_h = ha;
                    plate.geom_sys_align_v = va;
                    if let Ok(sb) = sys_insp.cast::<IBorder>() {
                        let mut pd = Thickness::default();
                        if sb.get_Padding(&mut pd).is_ok() {
                            plate.geom_sys_pad = [pd.Left, pd.Top, pd.Right, pd.Bottom];
                        }
                        let mut cr = CornerRadius::default();
                        if sb.get_CornerRadius(&mut cr).is_ok() {
                            plate.geom_corner = cr.TopLeft;
                        }
                    }
                }

                // Grid 行列占位
                let grid_cls = HSTRING::from("Windows.UI.Xaml.Controls.Grid");
                if let Ok(grid) = RoGetActivationFactory::<IGridStatics>(&grid_cls) {
                    if let Ok(our_fe) = insp.cast::<IFrameworkElement>() {
                        let mut value = 0i32;
                        if grid.GetRow(sys_fe.as_raw(), &mut value).is_ok() {
                            let _ = grid.SetRow(our_fe.as_raw(), value);
                        }
                        if grid.GetRowSpan(sys_fe.as_raw(), &mut value).is_ok() {
                            let _ = grid.SetRowSpan(our_fe.as_raw(), value);
                        }
                        if grid.GetColumn(sys_fe.as_raw(), &mut value).is_ok() {
                            let _ = grid.SetColumn(our_fe.as_raw(), value);
                        }
                        if grid.GetColumnSpan(sys_fe.as_raw(), &mut value).is_ok() {
                            let _ = grid.SetColumnSpan(our_fe.as_raw(), value);
                        }
                    }
                }
            }
            plate.sys_ui = sys_insp.cast::<IUIElement>().ok();
        }
    }

    let _ = plate.ui.put_IsHitTestVisible(false);
    let _ = plate.ui.put_Opacity(0.0);
    plate.target_op = 0.0;

    let d = diag()?;
    let mut pinsp_raw: *mut core::ffi::c_void = core::ptr::null_mut();
    if d.GetIInspectableFromHandle(parent_h, &mut pinsp_raw).is_err() || pinsp_raw.is_null() {
        return None;
    }
    let pinsp = IInspectable::from_raw(pinsp_raw);
    let panel: IPanel = pinsp.cast().ok()?;
    let mut kids_ptr: *mut IVectorUIElement = core::ptr::null_mut();
    if panel.get_Children(&mut kids_ptr).is_err() || kids_ptr.is_null() {
        return None;
    }
    let kids = IVectorUIElement::from_raw(kids_ptr as *mut core::ffi::c_void);
    let mut at = 0u32;
    if let Some(sys_ui) = &plate.sys_ui {
        let mut sys_index = 0u32;
        let mut found = false;
        if kids
            .IndexOf(sys_ui.as_raw(), &mut sys_index, &mut found)
            .is_ok()
            && found
        {
            at = sys_index + 1;
        }
    }
    if kids.InsertAt(at, plate.ui.as_raw()).is_err() {
        return None;
    }
    plate.parent = parent_h;
    if let Some(sys_ui) = &plate.sys_ui {
        let _ = sys_ui.put_Visibility(COLLAPSED);
    }
    Some(plate)
}

pub unsafe fn plate_attached(p: &IconPlate) -> bool {
    if p.parent == 0 {
        return false;
    }
    let Some(d) = diag() else {
        return false;
    };
    let mut pinsp_raw: *mut core::ffi::c_void = core::ptr::null_mut();
    if d.GetIInspectableFromHandle(p.parent, &mut pinsp_raw).is_err() || pinsp_raw.is_null() {
        return false;
    }
    let pinsp = IInspectable::from_raw(pinsp_raw);
    let Ok(panel) = pinsp.cast::<IPanel>() else {
        return false;
    };
    let mut kids_ptr: *mut IVectorUIElement = core::ptr::null_mut();
    if panel.get_Children(&mut kids_ptr).is_err() || kids_ptr.is_null() {
        return false;
    }
    let kids = IVectorUIElement::from_raw(kids_ptr as *mut core::ffi::c_void);
    let mut index = 0u32;
    let mut found = false;
    kids.IndexOf(p.ui.as_raw(), &mut index, &mut found).is_ok() && found
}

pub unsafe fn remove_plate(bg_h: u64) {
    let Some(mut p) = ui().plates.remove(&bg_h) else {
        return;
    };
    stop_plate_fade(&mut p);
    if let Some(sys_ui) = &p.sys_ui {
        let _ = sys_ui.put_Visibility(VISIBLE);
        let _ = sys_ui.put_Opacity(1.0);
    }
    if let Some(sys_brush) = &p.sys_brush {
        let _ = sys_brush.put_Color(to_winrt_color(p.sys_orig));
    }
    if p.parent != 0 {
        if let Some(d) = diag() {
            let mut pinsp_raw: *mut core::ffi::c_void = core::ptr::null_mut();
            if d.GetIInspectableFromHandle(p.parent, &mut pinsp_raw).is_ok()
                && !pinsp_raw.is_null()
            {
                let pinsp = IInspectable::from_raw(pinsp_raw);
                if let Ok(panel) = pinsp.cast::<IPanel>() {
                    let mut kids_ptr: *mut IVectorUIElement = core::ptr::null_mut();
                    if panel.get_Children(&mut kids_ptr).is_ok() && !kids_ptr.is_null() {
                        let kids = IVectorUIElement::from_raw(kids_ptr as *mut core::ffi::c_void);
                        let mut index = 0u32;
                        let mut found = false;
                        if kids
                            .IndexOf(p.ui.as_raw(), &mut index, &mut found)
                            .is_ok()
                            && found
                        {
                            let _ = kids.RemoveAt(index);
                        }
                    }
                }
            }
        }
    }
}

pub unsafe fn remove_all_plates() {
    let keys: Vec<u64> = ui().plates.keys().copied().collect();
    for h in keys {
        remove_plate(h);
    }
}

pub unsafe fn update_plate(
    bg_h: u64,
    want: u32,
    stroke_want: u32,
    border_on: bool,
    pulsing: bool,
    bg_on: bool,
) {
    if ui().trace_freeze {
        return;
    }
    let parent = tree_lock().parent_map.get(&bg_h).copied().unwrap_or(0);
    if parent == 0 {
        return;
    }
    let mut exists = ui().plates.contains_key(&bg_h);
    if exists {
        let now = util::now_ms();
        let (parent_changed, need_check) = {
            let p = ui().plates.get(&bg_h).unwrap();
            (
                p.parent != parent,
                p.parent != parent || now.saturating_sub(p.checked_at) > 2000,
            )
        };
        if need_check {
            if let Some(p) = ui().plates.get_mut(&bg_h) {
                p.checked_at = now;
            }
            let attached = if parent_changed {
                false
            } else {
                ui().plates.get(&bg_h).map(|p| plate_attached(p)).unwrap_or(false)
            };
            if parent_changed || !attached {
                remove_plate(bg_h);
                exists = false;
            }
        }
    }
    if !exists {
        let Some(plate) = create_plate(bg_h, parent) else {
            if ui().plate_fail_log > 0 {
                ui().plate_fail_log -= 1;
                logw!(
                    "[Plate] 创建失败 bg=0x{:X} parent=0x{:X}",
                    bg_h,
                    parent
                );
            }
            if bg_on {
                let _ = xaml::set_color_prop(bg_h, "Background", want);
            }
            if border_on {
                let _ = xaml::set_color_prop(bg_h, "BorderBrush", stroke_want);
            }
            return;
        };
        ui().plates.insert(bg_h, plate);
    }

    if let Some(p) = ui().plates.get_mut(&bg_h) {
        apply_plate_geometry(p, border_on);
    }

    // 布局取证（最多 40 次，成功一次后停止）
    let need_geom = {
        let p = ui().plates.get(&bg_h).unwrap();
        !p.geom_logged && p.geom_tries < 40
    };
    if need_geom {
        if let Some(p) = ui().plates.get_mut(&bg_h) {
            p.geom_tries += 1;
        }
        let aw;
        let ah;
        {
            let p = ui().plates.get(&bg_h).unwrap();
            let mut w = 0.0;
            let mut h = 0.0;
            if let Ok(fe) = p.ui.cast::<IFrameworkElement>() {
                let _ = fe.get_ActualWidth(&mut w);
                let _ = fe.get_ActualHeight(&mut h);
            }
            aw = w;
            ah = h;
        }
        if aw > 0.0 && ah > 0.0 {
            let mut ox = 0.0;
            let mut oy = 0.0;
            let mut om = [0.0f64; 4];
            let mut oh = -1;
            let mut ov = -1;
            let our_fe = ui()
                .plates
                .get(&bg_h)
                .and_then(|p| p.ui.cast::<IFrameworkElement>().ok());
            if let Some(fe) = &our_fe {
                if let Some(d) = diag() {
                    let mut par_raw: *mut core::ffi::c_void = core::ptr::null_mut();
                    if d.GetIInspectableFromHandle(parent, &mut par_raw).is_ok()
                        && !par_raw.is_null()
                    {
                        let par_insp = IInspectable::from_raw(par_raw);
                        if let Ok(par_el) = par_insp.cast::<IFrameworkElement>() {
                            if let Some(rc) = bounds_in_parent(fe, &par_el) {
                                ox = rc.X as f64;
                                oy = rc.Y as f64;
                            }
                        }
                    }
                }
                let mut mt = Thickness::default();
                if fe.get_Margin(&mut mt).is_ok() {
                    om = [mt.Left, mt.Top, mt.Right, mt.Bottom];
                }
                let mut h = ALIGN_STRETCH;
                let mut v = ALIGN_STRETCH;
                let _ = fe.get_HorizontalAlignment(&mut h);
                let _ = fe.get_VerticalAlignment(&mut v);
                oh = h;
                ov = v;
            }
            if let Some(p) = ui().plates.get_mut(&bg_h) {
                log_plate_geom(p, bg_h, ox, oy, aw, ah, om, oh, ov);
            }
        }
    }

    let stroke = if border_on { stroke_want } else { 0 };
    let visible = ((want >> 24) & 0xFF) > 0 || ((stroke >> 24) & 0xFF) > 0;
    let need_color = {
        let p = ui().plates.get(&bg_h).unwrap();
        visible && (want != p.shown_bg || stroke != p.shown_stroke)
    };
    if need_color {
        if let Some(p) = ui().plates.get_mut(&bg_h) {
            apply_plate_colors(p, want, stroke);
        }
    }
    if let Some(p) = ui().plates.get_mut(&bg_h) {
        if pulsing {
            if p.target_op >= 0.0 {
                let _ = p.ui.put_Opacity(1.0);
                p.target_op = -1.0;
            }
        } else {
            fade_plate_to(p, if visible { 1.0 } else { 0.0 }, 0);
        }
        if let Some(sys_ui) = &p.sys_ui {
            let _ = sys_ui.put_Visibility(if bg_on { COLLAPSED } else { VISIBLE });
        }
    }
}

pub unsafe fn update_button_now(btn: u64) {
    if btn == 0 || ipc().is_none() || !ui().app_buttons.contains(&btn) {
        return;
    }
    let Some(bg_h) = ui().btn_bg.get(&btn).copied() else {
        return;
    };
    if !ext_ready() {
        return;
    }
    let Some(ip) = ipc() else {
        return;
    };
    let cmd = ipc_snapshot(ip);
    let Some(ext_raw) = ipc_ext() else {
        return;
    };
    let ext = ExtColors::from_raw(ext_raw);
    let mask = cmd.reserved0;
    let hv = ui().hover_buttons.contains_key(&btn);
    let sel = ui().sel_buttons.contains(&btn);
    let at = if let Some(&v) = ui().at_cache.get(&bg_h) {
        v
    } else {
        let (_, a) = xaml::classify_icon_bg(bg_h);
        ui().at_cache.insert(bg_h, a);
        a
    };
    let bg_gate = (ext.flags & 2) != 0;
    let bg_on = (mask & crate::ipc::MASK_HOVER) != 0 && bg_gate;
    let border_on = (mask & crate::ipc::MASK_BORDER) != 0
        && (ext.flags & 1) != 0
        && (hv || sel)
        && !at;
    if !bg_on && !border_on {
        remove_plate(bg_h);
        sync_pulse(bg_h, false);
        return;
    }
    let t = compute_plate_targets(at, hv, sel, bg_on, border_on, &ext, cmd.reserved4);
    ui().bg_target.insert(bg_h, t.bg);
    sync_pulse(bg_h, bg_on && at);
    update_plate(bg_h, t.bg, t.stroke, border_on, bg_on && at, bg_on);
}

// ---------------------------------------------------------------- 属性变更监听

unsafe fn background_dp() -> *mut core::ffi::c_void {
    let existing = ui().bg_dp;
    if !existing.is_null() {
        return existing;
    }
    let cls = HSTRING::from("Windows.UI.Xaml.Controls.Border");
    let Ok(statics) = RoGetActivationFactory::<IBorderStatics>(&cls) else {
        logw!("[HoverWatch] 取 Border 静态接口失败");
        return core::ptr::null_mut();
    };
    let mut dp: *mut core::ffi::c_void = core::ptr::null_mut();
    if statics.get_BackgroundProperty(&mut dp).is_err() || dp.is_null() {
        logw!("[HoverWatch] 取 BackgroundProperty 失败");
        return core::ptr::null_mut();
    }
    ui().bg_dp = dp;
    dp
}

#[windows::core::implement(IDependencyPropertyChangedCallback)]
pub struct HoverBackgroundWatcher {
    pub h: u64,
}

impl IDependencyPropertyChangedCallback_Impl for HoverBackgroundWatcher_Impl {
    unsafe fn Invoke(
        &self,
        sender: *mut core::ffi::c_void,
        _dp: *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            if sender.is_null() || ipc().is_none() {
                return;
            }
            let mask = xaml::current_mask();
            if mask & (crate::ipc::MASK_HOVER | crate::ipc::MASK_BORDER) == 0 {
                return;
            }
            let btn = task_button_of(self.h);
            if btn != 0 {
                update_button_now(btn);
            }
            DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        if result.is_err() {
            return Err(windows::core::Error::from_hresult(util::HR_E_FAIL));
        }
        Ok(())
    }
}

pub unsafe fn ensure_background_watcher(h: u64) {
    if h == 0 || diag().is_none() || ui().bg_watch_obj.contains_key(&h) {
        return;
    }
    let dp = background_dp();
    if dp.is_null() {
        return;
    }
    let Some(d) = diag() else {
        return;
    };
    let mut insp_raw: *mut core::ffi::c_void = core::ptr::null_mut();
    if d.GetIInspectableFromHandle(h, &mut insp_raw).is_err() || insp_raw.is_null() {
        return;
    }
    let insp = IInspectable::from_raw(insp_raw);
    let Ok(obj) = insp.cast::<IDependencyObject2>() else {
        return;
    };
    let del: IDependencyPropertyChangedCallback = HoverBackgroundWatcher { h }.into();
    let mut token = 0i64;
    if obj
        .RegisterPropertyChangedCallback(dp, del.as_raw(), &mut token)
        .is_err()
    {
        logw!("[HoverWatch] Register 失败 el=0x{:X}", h);
        return;
    }
    ui().bg_watch_obj.insert(h, obj);
    ui().bg_watch_token.insert(h, token);
    ui().bg_watch_del.insert(h, del);
    if ui().hover_log_budget > 0 {
        ui().hover_log_budget -= 1;
        logw!("[HoverWatch] 已监听 el=0x{:X}", h);
    }
}

pub unsafe fn drop_background_watcher(h: u64) {
    let token = ui().bg_watch_token.remove(&h);
    let obj = ui().bg_watch_obj.remove(&h);
    ui().bg_watch_del.remove(&h);
    if let (Some(obj), Some(token)) = (obj, token) {
        let dp = ui().bg_dp;
        if !dp.is_null() {
            let _ = obj.UnregisterPropertyChangedCallback(dp, token);
        }
    }
}

pub unsafe fn drop_all_background_watchers() {
    let keys: Vec<u64> = ui().bg_watch_obj.keys().copied().collect();
    for h in keys {
        drop_background_watcher(h);
    }
    ui().bg_watch_obj.clear();
    ui().bg_watch_token.clear();
    ui().bg_watch_del.clear();
}

// ---------------------------------------------------------------- 按钮悬停事件

#[windows::core::implement(IPointerEventHandler)]
pub struct HoverButtonHandler {
    pub btn: u64,
    pub enter: bool,
}

impl IPointerEventHandler_Impl for HoverButtonHandler_Impl {
    unsafe fn Invoke(
        &self,
        _sender: *mut core::ffi::c_void,
        _args: *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            if self.enter {
                let stale: Vec<u64> = ui()
                    .hover_buttons
                    .keys()
                    .copied()
                    .filter(|&k| k != self.btn)
                    .collect();
                for old in stale {
                    ui().hover_buttons.remove(&old);
                    update_button_now(old);
                }
                ui().hover_buttons.insert(self.btn, true);
                let bg = ui().btn_bg.get(&self.btn).copied().unwrap_or(0);
                yield_prev_hover(bg);
            } else {
                ui().hover_buttons.remove(&self.btn);
            }
            let t0 = util::now_us();
            update_button_now(self.btn);
            let t1 = util::now_us();
            let us = t1.saturating_sub(t0) as i32;
            if us >= 3000 && ui().hover_slow_log > 0 {
                ui().hover_slow_log -= 1;
                logw!("[Hover] 重绘耗时 {} us（>=3000 us 会看得出延迟）", us);
            }
        }));
        if result.is_err() {
            return Err(windows::core::Error::from_hresult(util::HR_E_FAIL));
        }
        Ok(())
    }
}

pub unsafe fn ensure_button_watch(btn: u64) {
    if btn == 0 || diag().is_none() || ui().btn_watch.contains_key(&btn) {
        return;
    }
    if !ui().app_buttons.contains(&btn) {
        return;
    }
    let Some(d) = diag() else {
        return;
    };
    let mut insp_raw: *mut core::ffi::c_void = core::ptr::null_mut();
    if d.GetIInspectableFromHandle(btn, &mut insp_raw).is_err() || insp_raw.is_null() {
        return;
    }
    let insp = IInspectable::from_raw(insp_raw);
    let Ok(ui_obj) = insp.cast::<IUIElement>() else {
        return;
    };
    let enter_del: IPointerEventHandler = HoverButtonHandler {
        btn,
        enter: true,
    }
    .into();
    let exit_del: IPointerEventHandler = HoverButtonHandler {
        btn,
        enter: false,
    }
    .into();
    let mut enter_tok = 0i64;
    if ui_obj
        .add_PointerEntered(enter_del.as_raw(), &mut enter_tok)
        .is_err()
    {
        return;
    }
    let mut exit_tok = 0i64;
    if ui_obj
        .add_PointerExited(exit_del.as_raw(), &mut exit_tok)
        .is_err()
    {
        let _ = ui_obj.remove_PointerEntered(enter_tok);
        return;
    }
    ui().btn_watch.insert(
        btn,
        ButtonWatch {
            ui: ui_obj,
            enter: enter_tok,
            exit: exit_tok,
            enter_del,
            exit_del,
        },
    );
}

pub unsafe fn drop_button_watch(btn: u64) {
    let Some(w) = ui().btn_watch.remove(&btn) else {
        return;
    };
    let _ = w.ui.remove_PointerEntered(w.enter);
    let _ = w.ui.remove_PointerExited(w.exit);
    ui().hover_buttons.remove(&btn);
}

pub unsafe fn drop_all_button_watches() {
    let keys: Vec<u64> = ui().btn_watch.keys().copied().collect();
    for b in keys {
        drop_button_watch(b);
    }
    ui().btn_watch.clear();
    ui().hover_buttons.clear();
}

// ---------------------------------------------------------------- 选中态尺寸事件

#[windows::core::implement(ISizeChangedEventHandler)]
pub struct IndicatorSizeHandler {
    pub btn: u64,
}

impl ISizeChangedEventHandler_Impl for IndicatorSizeHandler_Impl {
    unsafe fn Invoke(
        &self,
        sender: *mut core::ffi::c_void,
        _args: *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut w = 0.0;
            if !sender.is_null() {
                if let Some(fe) = util::qi_raw::<IFrameworkElement>(sender) {
                    let _ = fe.get_ActualWidth(&mut w);
                }
            }
            if w >= 10.0 {
                ui().sel_buttons.insert(self.btn);
            } else {
                ui().sel_buttons.remove(&self.btn);
            }
            update_button_now(self.btn);
            DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        if result.is_err() {
            return Err(windows::core::Error::from_hresult(util::HR_E_FAIL));
        }
        Ok(())
    }
}

pub unsafe fn ensure_indicator_watch(ind: u64, btn: u64) {
    if ind == 0 || btn == 0 || diag().is_none() || ui().ind_watch.contains_key(&ind) {
        return;
    }
    let Some(d) = diag() else {
        return;
    };
    let mut insp_raw: *mut core::ffi::c_void = core::ptr::null_mut();
    if d.GetIInspectableFromHandle(ind, &mut insp_raw).is_err() || insp_raw.is_null() {
        return;
    }
    let insp = IInspectable::from_raw(insp_raw);
    let Ok(fe) = insp.cast::<IFrameworkElement>() else {
        return;
    };
    let handler: ISizeChangedEventHandler = IndicatorSizeHandler { btn }.into();
    let mut token = 0i64;
    if fe.add_SizeChanged(handler.as_raw(), &mut token).is_err() {
        return;
    }
    ui().ind_watch.insert(
        ind,
        IndicatorWatch {
            fe,
            token,
            handler,
        },
    );
}

pub unsafe fn drop_indicator_watch(ind: u64) {
    let Some(w) = ui().ind_watch.remove(&ind) else {
        return;
    };
    let _ = w.fe.remove_SizeChanged(w.token);
}

pub unsafe fn drop_all_indicator_watches() {
    let keys: Vec<u64> = ui().ind_watch.keys().copied().collect();
    for k in keys {
        drop_indicator_watch(k);
    }
    ui().ind_watch.clear();
}

// ---------------------------------------------------------------- 还原悬停画刷 / 重置句柄

pub unsafe fn restore_hover_brushes() -> i32 {
    let items: Vec<(u64, u32)> = ui().hover_brush_orig.drain().collect();
    let mut n = 0;
    for (handle, argb) in items {
        if xaml::set_brush_color_direct(handle, argb) {
            n += 1;
        }
    }
    n
}

pub unsafe fn reset_tree_handles() {
    xaml::reset_shared_brush();
    remove_all_plates();
    drop_all_button_watches();
    drop_all_indicator_watches();
    {
        let state = ui();
        state.pulsing.clear();
        PULSE_N.store(0, std::sync::atomic::Ordering::SeqCst);
        state.btn_bg.clear();
        state.app_buttons.clear();
        state.sel_buttons.clear();
        state.attn_seen_tick.clear();
        state.at_cache.clear();
        state.last_hover_bg = 0;
        state.ind_sel_state.clear();
        state.hover_active_cache.clear();
        state.bg_state_cache.clear();
        state.hover_brush_set.clear();
        state.attention_brush_set.clear();
    }
    CHEVRON_DUMPED.store(false, std::sync::atomic::Ordering::SeqCst);
}

// ---------------------------------------------------------------- 单元测试

#[cfg(test)]
mod tests {
    use super::*;

    fn ext() -> ExtColors {
        ExtColors {
            magic: crate::ipc::IPC_EXT_MAGIC,
            version: 1,
            default_bg: 0x1000_0001,
            selected_bg: 0x2000_0002,
            attention_bg: 0x3000_0003,
            border_hover: 0x4000_0004,
            border_selected: 0x5000_0005,
            flags: 3,
        }
    }

    #[test]
    fn boost_alpha_adds_twenty_points_and_caps() {
        assert_eq!(boost_alpha(0x80FF_FFFF, 20), 0xB3FF_FFFF);
        assert_eq!(boost_alpha(0x0000_0000, 20), 0x0000_0000);
        assert_eq!(boost_alpha(0x00FF_FFFF, 20), 0x00FF_FFFF);
        assert_eq!(boost_alpha(0xF0FF_FFFF, 20), 0xFFFF_FFFF);
        assert_eq!(boost_alpha(0x8012_3456, 20), 0xB312_3456);
    }

    #[test]
    fn plate_priority_attention_over_hover_over_selected_over_default() {
        let e = ext();
        let hover = 0x8000_AAAAu32;
        let t = compute_plate_targets(true, false, false, true, true, &e, hover);
        assert_eq!(t.bg, e.attention_bg);
        assert_eq!(t.stroke, 0);
        // 通知态优先于悬停/选中
        let t = compute_plate_targets(true, true, true, true, true, &e, hover);
        assert_eq!(t.bg, e.attention_bg);

        let t = compute_plate_targets(false, true, false, true, true, &e, hover);
        assert_eq!(t.bg, hover);
        assert_eq!(t.stroke, e.border_hover);

        let t = compute_plate_targets(false, true, true, true, true, &e, hover);
        assert_eq!(t.bg, boost_alpha(hover, 20));
        assert_eq!(t.stroke, boost_alpha(e.border_hover, 20));

        let t = compute_plate_targets(false, false, true, true, true, &e, hover);
        assert_eq!(t.bg, e.selected_bg);
        assert_eq!(t.stroke, e.border_selected);

        let t = compute_plate_targets(false, false, false, true, true, &e, hover);
        assert_eq!(t.bg, e.default_bg);
        assert_eq!(t.stroke, 0);
    }

    #[test]
    fn plate_targets_zero_when_switches_off() {
        let e = ext();
        let t = compute_plate_targets(true, true, true, false, false, &e, 0x8000_AAAA);
        assert_eq!(t.bg, 0);
        assert_eq!(t.stroke, 0);
    }

    #[test]
    fn fmt_len_handles_nan_and_inf() {
        assert_eq!(fmt_len(f64::NAN), "auto");
        assert_eq!(fmt_len(2.0e9), "inf");
        assert_eq!(fmt_len(38.0), "38.0");
    }
}
