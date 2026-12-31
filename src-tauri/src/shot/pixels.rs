use image::{GenericImageView, ImageBuffer, Rgba};
use std::sync::Arc;

/// 共享捕获层的只读像素，裁剪和缩小不占用会话锁。
#[derive(Clone)]
pub(super) struct Pixels {
    size: (u32, u32),
    rgba: Arc<Vec<u8>>,
}

impl Pixels {
    pub(super) fn new(size: (u32, u32), rgba: Vec<u8>) -> Self {
        Self {
            size,
            rgba: Arc::new(rgba),
        }
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        Arc::unwrap_or_clone(self.rgba)
    }

    fn valid(&self) -> bool {
        let (w, h) = self.size;
        w > 0
            && h > 0
            && (w as usize)
                .checked_mul(h as usize)
                .and_then(|n| n.checked_mul(4))
                == Some(self.rgba.len())
    }

    pub(super) fn read(&self, [x, y, w, h]: [u32; 4], [dw, dh]: [u32; 2]) -> Option<Vec<u8>> {
        let (width, height) = self.size;
        if !self.valid()
            || dw == 0
            || dh == 0
            || dw > w
            || dh > h
            || x.checked_add(w)? > width
            || y.checked_add(h)? > height
        {
            return None;
        }
        if (w, h) != (dw, dh) {
            let frame = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, self.rgba.as_slice())?;
            return Some(image::imageops::thumbnail(&*frame.view(x, y, w, h), dw, dh).into_raw());
        }
        let stride = width as usize * 4;
        let len = w as usize * 4;
        let mut out = Vec::with_capacity(len * h as usize);
        for row in y..y + h {
            let start = row as usize * stride + x as usize * 4;
            out.extend_from_slice(&self.rgba[start..start + len]);
        }
        Some(out)
    }
}

#[cfg(target_os = "macos")]
pub(super) mod native {
    use super::*;
    use std::ffi::c_void;
    use tauri::WebviewWindow;

    type Release = extern "C" fn(*const c_void, *const u8, usize);
    unsafe extern "C" {
        fn xp_shot_install(
            window: *mut c_void,
            w: usize,
            h: usize,
            data: *const u8,
            owner: *const c_void,
            release: Release,
        ) -> bool;
        fn xp_shot_clear(window: *mut c_void);
        fn xp_shot_pressure() -> i32;
    }

    extern "C" fn release(owner: *const c_void, _: *const u8, _: usize) {
        // SAFETY: install 交出的一份强引用；Swift 在构造失败或 provider 释放时归还一次。
        unsafe {
            drop(Arc::<Vec<u8>>::from_raw(owner.cast()));
        }
    }

    // 以下函数只在主线程调用，窗口指针只在同步调用期间借用。
    pub(crate) fn install(win: &WebviewWindow, p: &Pixels) -> bool {
        let Ok(window) = win.ns_window() else {
            return false;
        };
        if !p.valid() {
            return false;
        }
        let owner = Arc::into_raw(p.rgba.clone()).cast();
        unsafe {
            xp_shot_install(
                window,
                p.size.0 as usize,
                p.size.1 as usize,
                p.rgba.as_ptr(),
                owner,
                release,
            )
        }
    }

    pub(crate) fn clear(win: &WebviewWindow) {
        if let Ok(window) = win.ns_window() {
            unsafe { xp_shot_clear(window) }
        }
    }

    pub(crate) fn pressure() -> &'static str {
        match unsafe { xp_shot_pressure() } {
            0 => "normal",
            1 => "warning",
            2 => "critical",
            _ => "unknown",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_crop_preserves_rows_and_channels() {
        let p = Pixels::new((3, 2), (0..24).collect());
        assert_eq!(
            p.read([1, 0, 2, 2], [2, 2]).unwrap(),
            (4..12).chain(16..24).collect::<Vec<_>>()
        );
        assert_eq!(p.read([2, 1, 1, 1], [1, 1]).unwrap(), [20, 21, 22, 23]);
    }

    #[test]
    fn rejects_empty_overflow_out_of_bounds_and_enlargement() {
        let p = Pixels::new((3, 2), vec![0; 24]);
        for rect in [
            [0, 0, 0, 1],
            [0, 2, 1, 1],
            [2, 1, 2, 1],
            [u32::MAX, 0, 2, 1],
        ] {
            assert!(p.read(rect, [1, 1]).is_none());
        }
        for size in [[0, 1], [1, 0], [4, 1], [1, 3]] {
            assert!(p.read([0, 0, 3, 2], size).is_none());
        }
        assert!(
            Pixels::new((2, 2), vec![0; 15])
                .read([0, 0, 2, 2], [2, 2])
                .is_none()
        );
    }

    #[test]
    fn downsample_only_uses_selected_pixels() {
        let p = Pixels::new(
            (3, 2),
            [0, 80, 120, 0, 80, 120]
                .into_iter()
                .flat_map(|v| [v, v, v, 255])
                .collect(),
        );
        assert_eq!(p.read([1, 0, 2, 2], [1, 1]).unwrap(), [100, 100, 100, 255]);
    }
}
