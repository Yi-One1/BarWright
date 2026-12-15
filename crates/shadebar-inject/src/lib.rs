//! 随影/栏匠 注入载荷（Rust cdylib）。
//! 通过 XAML 诊断接口修改任务栏配色、图标四态背景/边框与标签可见性。

pub mod abi;
pub mod com;
pub mod ipc;
pub mod logs;
pub mod ops;
pub mod plates;
pub mod state;
pub mod util;
pub mod worker;
pub mod xaml;

#[cfg(test)]
mod tests {
    use crate::plates::{boost_alpha, compute_plate_targets};
    use crate::xaml::parse_color_str_rs;

    #[test]
    fn parse_color_accepts_hash_argb() {
        assert_eq!(parse_color_str_rs("#80FFFFFF"), Some(0x80FF_FFFF));
        assert_eq!(parse_color_str_rs("#00000000"), Some(0));
        assert_eq!(parse_color_str_rs("80FFFFFF"), None);
        assert_eq!(parse_color_str_rs("#GG000000"), None);
        assert_eq!(parse_color_str_rs("#"), Some(0));
    }

    #[test]
    fn boost_alpha_bounds() {
        assert_eq!(boost_alpha(0x0000_0000, 20), 0);
        assert_eq!(boost_alpha(0xFF00_0000, 20), 0xFF00_0000);
    }

    #[test]
    fn targets_struct_is_plain_data() {
        let ext = crate::ipc::ExtColors::default();
        let t = compute_plate_targets(false, false, false, true, false, &ext, 0);
        assert_eq!(t.bg, 0);
        assert_eq!(t.stroke, 0);
    }
}
