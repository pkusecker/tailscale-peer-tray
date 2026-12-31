use std::path::PathBuf;
use tailscale_peer_tray::icon::{
    clear_canvas, draw_image_on, draw_label_on, render_state_bitmap, save_bitmap_png,
    GdiPlusSession, RenderedBitmap,
};
use tailscale_peer_tray::model::TrayState;

fn main() {
    let _g = GdiPlusSession::start().unwrap();
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("docs/icon-preview.png"));

    let states = [
        (TrayState::Direct, "Direct 直连"),
        (TrayState::Relay, "Relay 中转"),
        (TrayState::Mixed, "Mixed 混合"),
        (TrayState::NoOnlinePeers, "NoOnline 无在线"),
        (TrayState::Pending, "Pending 待连接"),
        (TrayState::Inactive, "Inactive 未连接"),
        (TrayState::Error, "Error 错误"),
    ];

    let cell = 140i32;
    let sheet = RenderedBitmap::with_size(cell * states.len() as i32, 340).unwrap();
    clear_canvas(&sheet, 0xFF1E1E1E);

    // Light background lower half via a solid fill bitmap draw.
    let light_band = RenderedBitmap::with_size(cell * states.len() as i32, 170).unwrap();
    clear_canvas(&light_band, 0xFFF8FAFC);
    draw_band(&sheet, &light_band, 0, 170);

    for (i, (state, label)) in states.iter().enumerate() {
        let icon = render_state_bitmap(*state, 48).unwrap();
        let base_x = i as i32 * cell;
        draw_image_on(&sheet, &icon, base_x + 46, 22, 48);
        draw_image_on(&sheet, &icon, base_x + 46, 92, 16);
        draw_label_on(&sheet, label, base_x as f32, 118.0, cell as f32, 0xFFE5E7EB);

        draw_image_on(&sheet, &icon, base_x + 46, 192, 48);
        draw_image_on(&sheet, &icon, base_x + 46, 262, 16);
        draw_label_on(&sheet, label, base_x as f32, 288.0, cell as f32, 0xFF1F2937);
    }

    save_bitmap_png(&sheet, &out).expect("save icon sheet");
    println!("Saved {}", out.display());
}

fn draw_band(dst: &RenderedBitmap, band: &RenderedBitmap, x: i32, y: i32) {
    unsafe {
        use windows_sys::Win32::Graphics::GdiPlus::*;
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipGetImageGraphicsContext(dst.bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
            GdipDrawImageRectI(g, band.bmp as *mut GpImage, x, y, band_w(band), band_h(band));
            GdipDeleteGraphics(g);
        }
    }
}

fn band_w(b: &RenderedBitmap) -> i32 {
    let _ = b;
    140 * 7
}

fn band_h(_b: &RenderedBitmap) -> i32 {
    170
}
