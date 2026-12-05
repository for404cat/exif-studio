use eframe::egui::{
    self, Align2, FontId, Id, Label, Order, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit,
    Ui, Vec2,
};

use crate::api::generate_token;
use crate::model::format_bytes;
use crate::platform;
use crate::settings::{self, DuplicatesLayout, ThemeMode};
use crate::vision::DuplicateSensitivity;
use crate::widgets;

use super::helpers::token_hint;
use super::{ExifStudioApp, ToastKind};

impl ExifStudioApp {
    pub(super) fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let p = widgets::palette_ctx(ctx);
        let mut draft = self.settings_draft.clone();
        let saved_token = self.settings.api_token.clone();
        let saved_port = self.settings.api_port;
        let saved_enabled = self.settings.api_enabled;
        let usage = self.cache.usage_bytes();
        let metadata_size = self.meta_cache.file_size();
        let metadata_records = self.meta_cache.len();
        let api_running = self.api_server.is_some();
        let api_port = self.api_server.as_ref().map(|server| server.port);
        let api_error = self.api_error.clone();
        let any_scanning = self.tabs.iter().any(|tab| tab.scanning);

        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let mut choose_cache = false;
        let mut default_cache = false;
        let mut clear_cache = false;
        let mut open_cache = false;
        let mut copy_token = false;
        let mut regenerate_token = false;

        let settings_height = (ctx.content_rect().height() * 0.82).clamp(440.0, 740.0);
        egui::Window::new("设置")
            .id(Id::unique("settings-window"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(610.0, settings_height))
            .show(ctx, |ui| {
                let footer_height = 42.0;
                ScrollArea::vertical()
                    .id_salt("settings-scroll")
                    .max_height((ui.available_height() - footer_height).max(200.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(RichText::new("外观主题").size(14.5).strong().color(p.text));
                        ui.add_space(6.0);
                        widgets::card_compact(ui, |ui| {
                            ui.columns(2, |columns| {
                                if theme_option_card(
                                    &mut columns[0],
                                    ThemeMode::Light,
                                    draft.theme == ThemeMode::Light,
                                )
                                .clicked()
                                {
                                    draft.theme = ThemeMode::Light;
                                }
                                if theme_option_card(
                                    &mut columns[1],
                                    ThemeMode::Dark,
                                    draft.theme == ThemeMode::Dark,
                                )
                                .clicked()
                                {
                                    draft.theme = ThemeMode::Dark;
                                }
                            });
                        });

                        ui.add_space(10.0);
                        ui.label(RichText::new("缓存管理").size(14.5).strong().color(p.text));
                        ui.add_space(6.0);
                        widgets::card_compact(ui, |ui| {
                            ui.label(RichText::new("缓存目录").size(11.5).strong().color(p.text));
                            let cache_path = draft.cache_dir().display().to_string();
                            ui.add(
                                Label::new(RichText::new(&cache_path).size(11.0).color(p.muted))
                                    .truncate(),
                            )
                            .on_hover_text(cache_path);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if widgets::btn_secondary(ui, "选择目录…").clicked() {
                                    choose_cache = true;
                                }
                                if widgets::btn_secondary(ui, "恢复默认").clicked() {
                                    default_cache = true;
                                }
                                if widgets::btn_secondary(ui, "打开目录").clicked() {
                                    open_cache = true;
                                }
                            });
                            if any_scanning {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("扫描进行中，缓存目录暂不可切换。")
                                        .size(10.5)
                                        .color(p.amber),
                                );
                            }
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("缩略图与预览磁盘缓存上限")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for preset in [512u64, 1024, 2048, 4096, 8192] {
                                    let label = if preset >= 1024 {
                                        format!("{} GB", preset / 1024)
                                    } else {
                                        format!("{preset} MB")
                                    };
                                    if widgets::segment_chip(
                                        ui,
                                        &label,
                                        draft.cache_limit_mb == preset,
                                    )
                                    .clicked()
                                    {
                                        draft.cache_limit_mb = preset;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("自定义上限").size(11.5).color(p.muted));
                                ui.add_sized(
                                    Vec2::new(108.0, widgets::BTN_HEIGHT),
                                    egui::DragValue::new(&mut draft.cache_limit_mb)
                                        .range(settings::cache_limit_range_mb())
                                        .speed(64.0)
                                        .suffix(" MB"),
                                );
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!(
                                    "当前占用：缩略图/预览 {} · 元数据 {} ({metadata_records} 条) · 视觉指纹 {} 条",
                                    format_bytes(usage),
                                    format_bytes(metadata_size),
                                    self.vision_cache.len(),
                                ))
                                .size(11.0)
                                .color(p.coffee),
                            );
                            ui.add_space(6.0);
                            if widgets::btn_tinted(ui, "清理全部缓存", p.red).clicked() {
                                clear_cache = true;
                            }
                        });

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("编辑与显示")
                                .size(14.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        widgets::card_compact(ui, |ui| {
                            ui.checkbox(
                                &mut draft.backup,
                                RichText::new("写入 EXIF 前自动创建 .bak 备份").size(12.0),
                            );
                            ui.add_space(4.0);
                            ui.checkbox(
                                &mut draft.show_raw_tags,
                                RichText::new("显示原始未映射的 Tag(...) 字段").size(12.0),
                            );
                        });

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("查重与隔离区")
                                .size(14.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        widgets::card_compact(ui, |ui| {
                            ui.label(
                                RichText::new("默认严格度")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(3.0);
                            ui.horizontal_wrapped(|ui| {
                                for preset in DuplicateSensitivity::ALL {
                                    if widgets::segment_chip(
                                        ui,
                                        preset.label(),
                                        draft.duplicates_sensitivity == preset,
                                    )
                                    .clicked()
                                    {
                                        draft.duplicates_sensitivity = preset;
                                    }
                                }
                            });
                            ui.label(
                                RichText::new(draft.duplicates_sensitivity.description())
                                    .size(10.5)
                                    .color(p.coffee),
                            );
                            ui.add_space(8.0);
                            ui.columns(2, |columns| {
                                if static_layout_option(
                                    &mut columns[0],
                                    DuplicatesLayout::Paged,
                                    draft.duplicates_layout == DuplicatesLayout::Paged,
                                )
                                .clicked()
                                {
                                    draft.duplicates_layout = DuplicatesLayout::Paged;
                                }
                                if static_layout_option(
                                    &mut columns[1],
                                    DuplicatesLayout::Waterfall,
                                    draft.duplicates_layout == DuplicatesLayout::Waterfall,
                                )
                                .clicked()
                                {
                                    draft.duplicates_layout = DuplicatesLayout::Waterfall;
                                }
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("重复文件隔离文件夹名")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                TextEdit::singleline(&mut draft.quarantine_folder)
                                    .hint_text(settings::DEFAULT_QUARANTINE_FOLDER)
                                    .desired_width(240.0),
                            );
                            ui.label(
                                RichText::new(
                                    "清理非优选照片时不会直接删除文件，而是安全移动到目录根路径下的该子文件夹。",
                                )
                                .size(10.5)
                                .color(p.coffee),
                            );
                        });

                        ui.add_space(10.0);
                        ui.label(RichText::new("隐写水印").size(14.5).strong().color(p.text));
                        ui.add_space(6.0);
                        widgets::card_compact(ui, |ui| {
                            ui.label(
                                RichText::new("水印输出子文件夹")
                                    .size(11.5)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(3.0);
                            ui.add(
                                TextEdit::singleline(&mut draft.watermark_folder)
                                    .hint_text("watermarked")
                                    .desired_width(240.0),
                            );
                        });

                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("本地只读 API")
                                .size(14.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        widgets::card_compact(ui, |ui| {
                            ui.checkbox(
                                &mut draft.api_enabled,
                                RichText::new("启用仅限 127.0.0.1 的只读元数据接口").size(12.0),
                            );
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("端口").size(11.5).color(p.muted));
                                ui.add(
                                    egui::DragValue::new(&mut draft.api_port)
                                        .range(1024..=65535)
                                        .speed(1.0),
                                );
                                ui.add_space(10.0);
                                let (status, color) = if api_running {
                                    (
                                        format!(
                                            "● 运行中 · 127.0.0.1:{}",
                                            api_port.unwrap_or(saved_port)
                                        ),
                                        p.green,
                                    )
                                } else if saved_enabled {
                                    ("● 未启动".to_string(), p.red)
                                } else {
                                    ("○ 已关闭".to_string(), p.muted)
                                };
                                ui.label(RichText::new(status).size(11.5).color(color));
                            });
                            if let Some(error) = &api_error {
                                ui.label(RichText::new(error).size(10.5).color(p.red));
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    RichText::new(token_hint(&draft.api_token))
                                        .size(11.5)
                                        .monospace()
                                        .color(p.text),
                                );
                                if ui
                                    .add_enabled(
                                        !draft.api_token.is_empty(),
                                        widgets::button_secondary_widget(ui, "复制 Token"),
                                    )
                                    .clicked()
                                {
                                    copy_token = true;
                                }
                                if widgets::btn_secondary(ui, "重新生成").clicked() {
                                    regenerate_token = true;
                                }
                            });
                            if draft.api_token != saved_token {
                                ui.label(
                                    RichText::new("Token 已变更，保存后重启接口生效。")
                                        .size(10.5)
                                        .color(p.amber),
                                );
                            }
                        });
                    });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if widgets::btn_primary(ui, "保存并应用").clicked() {
                        apply = true;
                    }
                    if widgets::btn_secondary(ui, "取消").clicked() {
                        cancel = true;
                    }
                });
            });

        if choose_cache
            && let Some(path) = rfd::FileDialog::new()
                .set_title("选择缓存目录")
                .set_directory(draft.cache_dir())
                .pick_folder()
        {
            draft.cache_dir = Some(path);
        }
        if default_cache {
            draft.cache_dir = None;
        }
        if regenerate_token {
            draft.api_token = generate_token();
        }
        if copy_token {
            let token = if draft.api_token.is_empty() {
                saved_token
            } else {
                draft.api_token.clone()
            };
            if !token.is_empty() {
                ctx.copy_text(token);
                self.set_toast(ToastKind::Success, "Bearer Token 已复制到剪贴板");
            }
        }
        if open_cache {
            let directory = draft.cache_dir();
            let _ = std::fs::create_dir_all(&directory);
            platform::open_directory(&directory);
        }
        self.settings_draft = draft;

        if clear_cache {
            self.clear_caches();
            self.set_toast(ToastKind::Success, "当前缓存已清理");
        }
        if apply {
            self.apply_settings(ctx);
        } else if cancel || !open {
            self.show_settings = false;
        }
    }
}

fn theme_option_card(ui: &mut Ui, mode: ThemeMode, selected: bool) -> egui::Response {
    let p = widgets::palette(ui);
    let preview_p = widgets::palette_for(mode);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 82.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        10,
        if selected {
            widgets::color_soft(p.ice, if p.dark { 24 } else { 18 })
        } else {
            p.surface_soft
        },
    );
    painter.rect_stroke(
        rect,
        10,
        Stroke::new(
            if selected { 1.5 } else { 1.0 },
            if selected { p.ice } else { p.border },
        ),
        egui::StrokeKind::Inside,
    );

    // 微缩主题预览色板
    let swatch = Rect::from_min_size(rect.min + Vec2::new(10.0, 12.0), Vec2::new(66.0, 56.0));
    painter.rect_filled(swatch, 7, preview_p.canvas);
    painter.rect_stroke(
        swatch,
        7,
        Stroke::new(1.0, preview_p.border_strong),
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_min_size(swatch.min + Vec2::new(6.0, 8.0), Vec2::new(54.0, 18.0)),
        4,
        preview_p.surface_solid,
    );
    painter.circle_filled(swatch.min + Vec2::new(18.0, 39.0), 6.0, preview_p.ice);
    painter.circle_filled(swatch.min + Vec2::new(34.0, 39.0), 6.0, preview_p.amber);
    painter.circle_filled(swatch.min + Vec2::new(50.0, 39.0), 6.0, preview_p.coffee);

    painter.text(
        egui::pos2(rect.left() + 88.0, rect.top() + 30.0),
        Align2::LEFT_CENTER,
        mode.label(),
        FontId::proportional(13.0),
        if selected { p.ice } else { p.text },
    );
    painter.text(
        egui::pos2(rect.left() + 88.0, rect.top() + 50.0),
        Align2::LEFT_CENTER,
        match mode {
            ThemeMode::Light => "霜白纸感 · 冰蓝暖珀",
            ThemeMode::Dark => "星夜靛灰 · 低噪护眼",
        },
        FontId::proportional(10.0),
        p.coffee,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn static_layout_option(ui: &mut Ui, layout: DuplicatesLayout, selected: bool) -> egui::Response {
    let p = widgets::palette(ui);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 90.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        10,
        if selected {
            widgets::color_soft(p.ice, if p.dark { 22 } else { 16 })
        } else {
            p.surface_soft
        },
    );
    painter.rect_stroke(
        rect,
        10,
        Stroke::new(
            if selected { 1.4 } else { 1.0 },
            if selected { p.ice } else { p.border },
        ),
        egui::StrokeKind::Inside,
    );

    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(10.0, 10.0), Vec2::new(68.0, 42.0));
    painter.rect_filled(icon_rect, 6, p.canvas);
    match layout {
        DuplicatesLayout::Paged => {
            for row in 0..2 {
                let y = icon_rect.top() + 7.0 + row as f32 * 15.0;
                painter.rect_filled(
                    Rect::from_min_size(
                        egui::pos2(icon_rect.left() + 7.0, y),
                        Vec2::new(54.0, 10.0),
                    ),
                    3,
                    widgets::color_soft(p.ice, 120),
                );
            }
        }
        DuplicatesLayout::Waterfall => {
            for col in 0..2 {
                let x = icon_rect.left() + 7.0 + col as f32 * 28.0;
                let h1 = if col == 0 { 15.0 } else { 10.0 };
                painter.rect_filled(
                    Rect::from_min_size(egui::pos2(x, icon_rect.top() + 6.0), Vec2::new(24.0, h1)),
                    3,
                    widgets::color_soft(p.teal, 125),
                );
                painter.rect_filled(
                    Rect::from_min_size(
                        egui::pos2(x, icon_rect.top() + 10.0 + h1),
                        Vec2::new(24.0, 28.0 - h1),
                    ),
                    3,
                    widgets::color_soft(p.amber, 115),
                );
            }
        }
    }

    painter.text(
        egui::pos2(rect.left() + 88.0, rect.top() + 25.0),
        Align2::LEFT_CENTER,
        layout.label(),
        FontId::proportional(13.0),
        if selected { p.ice } else { p.text },
    );
    painter.text(
        egui::pos2(rect.left() + 12.0, rect.bottom() - 15.0),
        Align2::LEFT_CENTER,
        match layout {
            DuplicatesLayout::Paged => "每页 20 组，适合逐页核对",
            DuplicatesLayout::Waterfall => "双列紧凑排版，按需加载",
        },
        FontId::proportional(10.0),
        p.coffee,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}
