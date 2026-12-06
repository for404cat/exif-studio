#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use eframe::egui;
use exif_studio::app::{ExifStudioApp, LaunchOptions, ViewTab};
use exif_studio::settings::ThemeMode;

fn main() -> eframe::Result<()> {
    let mut launch = LaunchOptions::default();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--stats" => launch.initial_view = Some(ViewTab::Stats),
            "--duplicates" => launch.initial_view = Some(ViewTab::Duplicates),
            "--light" => launch.theme_override = Some(ThemeMode::Light),
            "--dark" => launch.theme_override = Some(ThemeMode::Dark),
            _ if !arg.starts_with('-') && launch.initial.is_none() => {
                launch.initial = Some(PathBuf::from(arg));
            }
            _ => {}
        }
    }

    // 部分 Intel 驱动上 wgpu 的 WGL 后端会栈溢出，仅启用 DX12/Vulkan。
    let mut wgpu_setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    wgpu_setup.instance_descriptor.backends = eframe::wgpu::Backends::PRIMARY;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lumina EXIF · 白露影像台")
        .with_inner_size([1380.0, 900.0])
        .with_min_inner_size([1080.0, 700.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(wgpu_setup),
            ..Default::default()
        },
        ..Default::default()
    };

    eframe::run_native(
        "Lumina EXIF",
        options,
        Box::new(move |cc| Ok(Box::new(ExifStudioApp::with_options(cc, launch)))),
    )
}

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/icon_128.png");
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}
