//! 由共享渐变 logo 生成窗口大/小图标（任务栏按钮与 Alt+Tab 使用）。

use std::ffi::c_void;

use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, RGBQUAD,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

use super::draw::ImageData;

/// 取 DPI 对应的大/小图标尺寸，从 128px 共享 logo 缩放生成 HICON。
pub fn make_icons(logo: &ImageData, dpi: u32) -> Option<(HICON, HICON)> {
    let scale = dpi.max(96) as f32 / 96.0;
    let big_px = ((32.0 * scale).round() as u32).clamp(16, 256);
    let small_px = ((16.0 * scale).round() as u32).clamp(8, 128);
    let big = hicon_from_logo(logo, big_px)?;
    let Some(small) = hicon_from_logo(logo, small_px) else {
        unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(big); }
        return None;
    };
    Some((big, small))
}

fn hicon_from_logo(logo: &ImageData, size: u32) -> Option<HICON> {
    let bgra = resample_straight_bgra(logo, size)?;
    hicon_from_bgra(&bgra, size)
}

/// 面积平均缩放（在预乘空间求平均，再还原为直通 BGRA，符合 CreateIconIndirect 的口径）。
fn resample_straight_bgra(logo: &ImageData, size: u32) -> Option<Vec<u8>> {
    if size == 0 || logo.width == 0 || logo.height == 0 {
        return None;
    }
    let sw = logo.width;
    let sh = logo.height;
    let mut out = vec![0u8; (size * size * 4) as usize];
    let sx_scale = sw as f32 / size as f32;
    let sy_scale = sh as f32 / size as f32;
    for oy in 0..size {
        let y0 = oy as f32 * sy_scale;
        let y1 = (oy + 1) as f32 * sy_scale;
        let iy0 = y0.floor() as u32;
        let iy1 = (y1.ceil() as u32).min(sh);
        for ox in 0..size {
            let x0 = ox as f32 * sx_scale;
            let x1 = (ox + 1) as f32 * sx_scale;
            let ix0 = x0.floor() as u32;
            let ix1 = (x1.ceil() as u32).min(sw);
            let mut acc = [0.0f32; 4];
            let mut weight = 0.0f32;
            for sy in iy0..iy1 {
                let wy = ((sy + 1) as f32).min(y1) - (sy as f32).max(y0);
                if wy <= 0.0 {
                    continue;
                }
                for sx in ix0..ix1 {
                    let wx = ((sx + 1) as f32).min(x1) - (sx as f32).max(x0);
                    if wx <= 0.0 {
                        continue;
                    }
                    let w = wx * wy;
                    let src = ((sy * sw + sx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += logo.bgra_premul[src + c] as f32 * w;
                    }
                    weight += w;
                }
            }
            if weight <= 0.0 {
                continue;
            }
            let inv = 1.0 / weight;
            let b = (acc[0] * inv).round().clamp(0.0, 255.0) as u32;
            let g = (acc[1] * inv).round().clamp(0.0, 255.0) as u32;
            let r = (acc[2] * inv).round().clamp(0.0, 255.0) as u32;
            let a = (acc[3] * inv).round().clamp(0.0, 255.0) as u32;
            let (b, g, r) = if a > 0 {
                (
                    ((b * 255 + a / 2) / a).min(255),
                    ((g * 255 + a / 2) / a).min(255),
                    ((r * 255 + a / 2) / a).min(255),
                )
            } else {
                (0, 0, 0)
            };
            let dst = ((oy * size + ox) * 4) as usize;
            out[dst] = b as u8;
            out[dst + 1] = g as u8;
            out[dst + 2] = r as u8;
            out[dst + 3] = a as u8;
        }
    }
    Some(out)
}

fn hicon_from_bgra(bgra: &[u8], size: u32) -> Option<HICON> {
    // SAFETY: GetDC(NULL) 返回屏幕 DC，配对 ReleaseDC。
    let screen = unsafe { GetDC(HWND::default()) };
    if screen.is_invalid() {
        return None;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        bmiColors: [RGBQUAD::default(); 1],
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    // SAFETY: bmi 合法；bits 是本函数输出指针。
    let color_bmp = match unsafe {
        CreateDIBSection(screen, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
    } {
        Ok(bmp) if !bits.is_null() => bmp,
        Ok(bmp) => {
            // SAFETY: 句柄由 CreateDIBSection 创建。
            unsafe {
                let _ = DeleteObject(bmp);
                ReleaseDC(HWND::default(), screen);
            }
            return None;
        }
        Err(_) => {
            // SAFETY: screen 由 GetDC 取得。
            unsafe { ReleaseDC(HWND::default(), screen) };
            return None;
        }
    };
    // SAFETY: DIB 位缓冲大小为 size*size*4，bgra 长度匹配。
    unsafe {
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
    }
    // SAFETY: mask 尺寸位深合法；32bpp alpha 图标下内容由 alpha 决定。
    let mask = unsafe { CreateBitmap(size as i32, size as i32, 1, 1, None) };
    let info = ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color_bmp,
    };
    // SAFETY: info 完整初始化，两个位图有效。
    let icon = unsafe { CreateIconIndirect(&info) }.ok();
    // SAFETY: 系统已复制位图，源句柄在此释放。
    unsafe {
        let _ = DeleteObject(mask);
        let _ = DeleteObject(color_bmp);
        ReleaseDC(HWND::default(), screen);
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_keeps_dimensions_and_premultiplied_invariants() {
        let logo = crate::native::logo_data();
        for size in [16u32, 32, 48] {
            let bgra = resample_straight_bgra(&logo, size).expect("可缩放");
            assert_eq!(bgra.len(), (size * size * 4) as usize);
            let center = (((size / 2) * size + size / 2) * 4) as usize;
            assert!(bgra[center + 3] > 0, "中心像素应有颜色");
            // 透明角落不得出现非零颜色。
            for (x, y) in [(0usize, 0usize), (size as usize - 1, 0)] {
                let i = (y * size as usize + x) * 4;
                assert_eq!(bgra[i + 3], 0);
                assert_eq!([bgra[i], bgra[i + 1], bgra[i + 2]], [0, 0, 0]);
            }
        }
    }
}
