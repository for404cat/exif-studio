use std::path::PathBuf;

use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, FontId, Frame, Label, Layout, Margin, Rect,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2,
};

use crate::exif_io;
use crate::map_picker::{self, MapPickerTarget};
use crate::model::{
    CAMERA_BRANDS, MediaEntry, MediaKind, format_bytes, format_friendly_local,
    is_writable_extension, known_camera_brand, trim_float,
};
use crate::platform;
use crate::scan;
use crate::widgets;

use super::helpers::{
    HoverTipExt, build_info_text, collapsed_summary, datetime_field, export_manifest_csv,
    export_manifest_json, field_label, friendly_media_error, info_row, is_raw_label, labeled_field,
    orientation_label, orientation_options, show_details_pending, show_summary_line,
    show_video_placeholder, tab_button, unit_field, warning_card,
};
use super::tab::{DeleteRequest, DetailTab, FolderTab, LightboxState};
use super::{ExifStudioApp, ToastKind, WatermarkDialog};

impl ExifStudioApp {
    pub(super) fn show_detail_header(
        &mut self,
        ui: &mut Ui,
        tab: &mut FolderTab,
        entry: &MediaEntry,
    ) {
        let p = widgets::palette(ui);
        let mut reveal = false;
        let mut reload = false;
        let mut play_video = false;
        let mut open_lightbox = false;
        ui.horizontal(|ui| {
            let color = match entry.kind {
                MediaKind::Image => p.ice,
                MediaKind::Video => p.amber,
            };
            widgets::pill(ui, entry.kind.label(), color);
            widgets::pill(ui, &entry.format_label(), p.coffee);
            if tab.scanning {
                widgets::pill(ui, "扫描中", p.teal);
            }
            ui.add_space(4.0);
            ui.add(
                Label::new(RichText::new(&entry.name).size(18.5).strong().color(p.text)).truncate(),
            )
            .hover_tip(&entry.name);
        });
        let path = entry.path.display().to_string();
        let actions_width = if entry.kind == MediaKind::Video {
            280.0
        } else {
            290.0
        };
        let path_width = (ui.available_width() - actions_width).max(120.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(path_width, 28.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(Label::new(RichText::new(&path).size(10.5).color(p.coffee)).truncate())
                        .hover_tip(path);
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if entry.kind == MediaKind::Video {
                    if widgets::btn_amber(ui, "播放")
                        .hover_tip("在系统默认播放器中打开")
                        .clicked()
                    {
                        play_video = true;
                    }
                } else if widgets::btn_secondary(ui, "大图预览")
                    .hover_tip("全屏灯箱预览，支持缩放与拖拽 (Space)")
                    .clicked()
                {
                    open_lightbox = true;
                }
                if widgets::btn_ghost(ui, "重新读取").clicked() {
                    reload = true;
                }
                if widgets::btn_ghost(ui, "打开位置")
                    .hover_tip("在系统文件管理器中定位")
                    .clicked()
                {
                    reveal = true;
                }
            });
        });
        if let Some(error) = &entry.read_error {
            ui.add_space(5.0);
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "无法读取照片元数据：{}",
                        friendly_media_error(error)
                    ))
                    .size(11.0)
                    .color(p.red),
                )
                .wrap(),
            )
            .on_hover_text(error);
        }
        if reveal {
            platform::reveal_in_file_manager(&entry.path);
        }
        if play_video {
            self.pending_open_video = Some(entry.path.clone());
        }
        if open_lightbox {
            tab.lightbox = Some(LightboxState::default());
        }
        if reload {
            self.reload_selected(tab);
        }
    }

    pub(super) fn show_preview(&mut self, ui: &mut Ui, tab: &mut FolderTab, entry: &MediaEntry) {
        let p = widgets::palette(ui);
        let mut retry = false;
        let mut play_video = false;
        let mut open_lightbox = false;
        Frame::new()
            .fill(p.media_well)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(13)
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if entry.kind == MediaKind::Video {
                    let error = self.preview.error.as_deref();
                    if show_video_placeholder(
                        ui,
                        entry,
                        self.preview.texture.as_ref(),
                        self.preview.loading,
                        error,
                    ) {
                        play_video = true;
                    }
                    return;
                }
                if let Some(texture) = &self.preview.texture {
                    let available = ui.available_width();
                    let texture_size = texture.size_vec2();
                    let max_height = 380.0;
                    let scale = (available / texture_size.x.max(1.0))
                        .min(max_height / texture_size.y.max(1.0))
                        .clamp(0.01, 1.5);
                    let size = texture_size * scale;
                    let height = (size.y + 12.0).clamp(150.0, max_height + 12.0);
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(available, height), Sense::click());
                    let image_rect = Rect::from_center_size(rect.center(), size);
                    ui.painter().image(
                        texture.id(),
                        image_rect,
                        Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().rect_stroke(
                        image_rect,
                        2,
                        Stroke::new(1.0, p.border),
                        egui::StrokeKind::Outside,
                    );
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ZoomIn);
                        let hint_rect = Rect::from_min_size(
                            rect.right_bottom() - Vec2::new(142.0, 26.0),
                            Vec2::new(134.0, 22.0),
                        );
                        let (hint_bg, hint_fg) = if p.dark {
                            (
                                Color32::from_rgba_unmultiplied(12, 16, 24, 204),
                                Color32::from_rgb(236, 240, 248),
                            )
                        } else {
                            (Color32::from_rgba_unmultiplied(255, 255, 255, 232), p.text)
                        };
                        ui.painter().rect_filled(hint_rect, 6, hint_bg);
                        ui.painter().rect_stroke(
                            hint_rect,
                            6,
                            Stroke::new(0.8, p.border),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            hint_rect.center(),
                            Align2::CENTER_CENTER,
                            "点击 / Space 大图缩放",
                            FontId::proportional(10.0),
                            hint_fg,
                        );
                    }
                    if response.clicked() {
                        open_lightbox = true;
                    }
                } else if let Some(error) = &self.preview.error {
                    let (rect, preview_response) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 160.0),
                        Sense::hover(),
                    );
                    preview_response.on_hover_text(error);
                    ui.painter().text(
                        rect.center() - Vec2::new(0.0, 16.0),
                        Align2::CENTER_CENTER,
                        "无法生成预览",
                        FontId::proportional(15.0),
                        p.text,
                    );
                    ui.painter().text(
                        rect.center() + Vec2::new(0.0, 8.0),
                        Align2::CENTER_CENTER,
                        widgets::truncate(&friendly_media_error(error), 68),
                        FontId::proportional(11.5),
                        p.muted,
                    );
                    let button_rect = Rect::from_center_size(
                        rect.center() + Vec2::new(0.0, 42.0),
                        Vec2::new(76.0, widgets::BTN_HEIGHT),
                    );
                    if ui
                        .put(button_rect, widgets::button_secondary_widget(ui, "重试"))
                        .clicked()
                    {
                        retry = true;
                    }
                } else {
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 190.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.add_space(60.0);
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label(RichText::new("正在生成预览…").size(12.0).color(p.muted));
                        },
                    );
                }
            });
        if retry {
            self.request_preview(entry);
        }
        if play_video {
            self.pending_open_video = Some(entry.path.clone());
        }
        if open_lightbox {
            tab.lightbox = Some(LightboxState::default());
        }
    }

    pub(super) fn show_detail_tabs(
        &mut self,
        ui: &mut Ui,
        tab: &mut FolderTab,
        entry: &MediaEntry,
    ) {
        let p = widgets::palette(ui);
        let writable = tab
            .details
            .as_ref()
            .map(|details| details.is_writable)
            .unwrap_or(false);
        let dirty = tab.edit_is_dirty();
        let mut next_tab = tab.detail_tab;
        ui.horizontal(|ui| {
            if tab_button(ui, "完整信息", tab.detail_tab == DetailTab::Info).clicked() {
                next_tab = DetailTab::Info;
            }
            if entry.kind == MediaKind::Image {
                let response = ui.add_enabled(
                    writable,
                    Button::new(RichText::new("编辑 EXIF").size(12.5).color(
                        if tab.detail_tab == DetailTab::Edit {
                            p.ice
                        } else {
                            p.muted
                        },
                    ))
                    .frame(tab.detail_tab == DetailTab::Edit)
                    .fill(if tab.detail_tab == DetailTab::Edit {
                        p.surface_soft
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(8),
                );
                if response.clicked() {
                    next_tab = DetailTab::Edit;
                }
                if !writable {
                    response.on_disabled_hover_text("该格式不支持写入 EXIF");
                }
            }
            if dirty {
                ui.add_space(6.0);
                widgets::pill(ui, "有未保存修改", p.amber);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if entry.kind == MediaKind::Video {
                    ui.label(
                        RichText::new("视频容器元数据为只读")
                            .size(11.0)
                            .color(p.coffee),
                    );
                }
            });
        });
        tab.detail_tab = next_tab;
        ui.add_space(6.0);
        widgets::divider(ui);
    }

    pub(super) fn show_info_tab(&mut self, ui: &mut Ui, tab: &mut FolderTab, entry: &MediaEntry) {
        let p = widgets::palette(ui);
        let Some(details) = tab.details.as_ref() else {
            show_details_pending(ui, tab.details_request.is_some());
            return;
        };
        let show_raw = self.settings.show_raw_tags;
        let mut copy = false;
        let mut watermark = false;
        let mut extract_template = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("文件信息").size(14.5).strong().color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if widgets::btn_ghost(ui, "复制全部").clicked() {
                    copy = true;
                }
                if entry.kind == MediaKind::Image {
                    if widgets::btn_ghost(ui, "隐写水印")
                        .hover_tip("写入或识别不可见水印")
                        .clicked()
                    {
                        watermark = true;
                    }
                    if is_writable_extension(&entry.ext)
                        && widgets::btn_tinted(ui, "提取为批量模板", p.ice)
                            .hover_tip("把当前照片的相机、镜头、焦段、GPS 与署名装填到批量工作台，方便同步给其他照片")
                            .clicked()
                    {
                        extract_template = true;
                    }
                }
            });
        });
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            info_row(ui, "文件名", &entry.name);
            info_row(ui, "路径", &entry.path.display().to_string());
            info_row(
                ui,
                "类型",
                &format!("{} · {}", entry.kind.label(), entry.format_label()),
            );
            info_row(ui, "大小", &entry.size_label());
            if let Some(modified) = entry.modified {
                info_row(ui, "修改时间", &format_friendly_local(&modified));
            }
            if let Some(resolution) = entry.resolution_label() {
                info_row(ui, "尺寸", &resolution);
            }
            match entry.kind {
                MediaKind::Image => {
                    let has_exif = entry
                        .image
                        .as_ref()
                        .map(|info| info.has_exif)
                        .unwrap_or(false);
                    info_row(ui, "EXIF", if has_exif { "有" } else { "无" });
                    if let Some(gps) = entry.image.as_ref().and_then(|info| info.gps) {
                        info_row(ui, "GPS", &format!("{:.6}, {:.6}", gps.0, gps.1));
                    }
                }
                MediaKind::Video => {
                    if let Some(info) = &entry.video
                        && let Some(gps) = info.gps
                    {
                        info_row(ui, "GPS", &format!("{:.6}, {:.6}", gps.0, gps.1));
                    }
                    info_row(ui, "元数据", "容器标签 · 只读");
                }
            }
        });

        if let Some(error) = &details.exif_error {
            ui.add_space(10.0);
            warning_card(ui, "照片读取提示", &friendly_media_error(error));
        }
        if let Some(error) = &details.write_error {
            ui.add_space(10.0);
            warning_card(ui, "EXIF 写入不可用", error);
        }

        if details.groups.is_empty() {
            ui.add_space(10.0);
            widgets::card(ui, |ui| {
                widgets::empty_hint(ui, "这个文件没有可读取的 EXIF 信息");
            });
        } else {
            for group in &details.groups {
                let visible_count = group
                    .fields
                    .iter()
                    .filter(|field| show_raw || !is_raw_label(&field.label))
                    .count();
                if visible_count == 0 {
                    continue;
                }
                ui.add_space(10.0);
                let collapsed = self.collapsed.contains(&group.name);
                let mut toggle = false;
                widgets::card(ui, |ui| {
                    if widgets::collapsible_header(
                        ui,
                        &group.name,
                        &format!("{visible_count} 项"),
                        collapsed,
                    ) {
                        toggle = true;
                    }
                    if collapsed {
                        let summary = collapsed_summary(&group.name, entry, group);
                        show_summary_line(ui, &summary);
                    } else {
                        let mut shown = 0usize;
                        for field in &group.fields {
                            if !show_raw && is_raw_label(&field.label) {
                                continue;
                            }
                            if shown > 0 {
                                ui.add_space(1.5);
                            }
                            info_row(ui, &field.label, &field.value);
                            shown += 1;
                        }
                    }
                });
                if toggle {
                    if collapsed {
                        self.collapsed.remove(&group.name);
                    } else {
                        self.collapsed.insert(group.name.clone());
                    }
                }
            }
        }

        if copy {
            let text = build_info_text(entry, &details.groups, show_raw);
            ui.ctx().copy_text(text);
            self.set_toast(ToastKind::Success, "已复制全部元数据");
        }
        if watermark {
            self.watermark_dialog = Some(WatermarkDialog::new(
                tab.id,
                entry.path.clone(),
                self.settings.watermark_folder.clone(),
            ));
        }
        if extract_template {
            match exif_io::read_editable(&entry.path) {
                Ok(fields) => {
                    let count = tab.batch_draft.load_template_from(&fields);
                    if count > 0 {
                        self.set_toast(
                            ToastKind::Success,
                            format!(
                                "已从 {} 提取 {count} 项参数到批量草稿（多选后可直接套用）",
                                entry.name
                            ),
                        );
                    } else {
                        self.set_toast(ToastKind::Info, "该照片没有可提取的器材/GPS/署名字段");
                    }
                }
                Err(err) => self.set_toast(ToastKind::Error, err),
            }
        }
    }

    pub(super) fn show_edit_tab(&mut self, ui: &mut Ui, tab: &mut FolderTab, _entry: &MediaEntry) {
        let p = widgets::palette(ui);
        let Some(details) = tab.details.as_ref() else {
            show_details_pending(ui, tab.details_request.is_some());
            return;
        };
        if !details.is_writable {
            widgets::card(ui, |ui| {
                ui.label(
                    RichText::new("该格式不支持写入 EXIF")
                        .size(14.0)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("支持写入的格式：JPEG、PNG、TIFF、WebP、HEIF、AVIF、JXL。")
                        .size(12.0)
                        .color(p.muted),
                );
            });
            return;
        }
        let Some(original) = details.original.clone() else {
            let error = details
                .write_error
                .clone()
                .unwrap_or_else(|| "无法读取可编辑的 EXIF 字段".to_string());
            warning_card(ui, "EXIF 写入不可用", &error);
            return;
        };
        let mut editable = details.editable.clone().unwrap_or_else(|| original.clone());
        let last_saved = details.last_saved.clone();
        let mut backup = self.settings.backup;
        let mut save_clicked = false;
        let mut reset_clicked = false;
        let mut insert_now = false;
        let matched_brand = known_camera_brand(&editable.make);
        let mut brand_custom =
            details.brand_custom || (!editable.make.trim().is_empty() && matched_brand.is_none());
        let dirty = editable != original;

        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("编辑 EXIF").size(14.5).strong().color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            dirty,
                            Button::new(RichText::new("保存修改").size(12.5).color(p.on_accent))
                                .fill(p.ice)
                                .stroke(Stroke::NONE),
                        )
                        .hover_tip("把当前修改写入文件 (Ctrl+S)")
                        .clicked()
                    {
                        save_clicked = true;
                    }
                    if ui
                        .add_enabled(
                            dirty,
                            Button::new(RichText::new("撤销修改").size(12.0)).fill(p.surface_soft),
                        )
                        .clicked()
                    {
                        reset_clicked = true;
                    }
                    if ui
                        .add(
                            Button::new(RichText::new("一键脱敏").size(11.5).color(p.teal))
                                .fill(widgets::color_soft(p.teal, 20)),
                        )
                        .hover_tip("清空 GPS 坐标、作者、版权与处理软件（保留拍摄时间与曝光参数）")
                        .clicked()
                    {
                        editable.gps_latitude.clear();
                        editable.gps_longitude.clear();
                        editable.gps_altitude.clear();
                        editable.artist.clear();
                        editable.copyright.clear();
                        editable.software.clear();
                        editable.user_comment.clear();
                    }
                });
            });
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut backup,
                    RichText::new("写入前创建 .bak 备份").size(11.5),
                );
                ui.add_space(8.0);
                if dirty {
                    ui.label(RichText::new("有未保存的修改").size(11.0).color(p.amber));
                } else if let Some(message) = &last_saved {
                    ui.label(RichText::new(message).size(11.0).color(p.green));
                }
            });
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section_header(ui, "描述与署名", "留空表示不写入或清除该项");
            labeled_field(
                ui,
                "图像描述",
                true,
                "例如：傍晚的城市天际线",
                &mut editable.description,
            );
            ui.columns(2, |columns| {
                labeled_field(
                    &mut columns[0],
                    "作者",
                    true,
                    "摄影师姓名",
                    &mut editable.artist,
                );
                labeled_field(
                    &mut columns[1],
                    "版权",
                    true,
                    "例如 © 2026 for404cat",
                    &mut editable.copyright,
                );
                labeled_field(
                    &mut columns[0],
                    "处理软件",
                    true,
                    "例如 Adobe Lightroom",
                    &mut editable.software,
                );
            });
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section_header(ui, "设备与镜头", "");
            ui.columns(2, |columns| {
                let brand = &mut columns[0];
                field_label(brand, "相机品牌", false);
                let selected_brand = if editable.make.trim().is_empty() {
                    "未设置"
                } else if brand_custom {
                    "其他"
                } else {
                    matched_brand.unwrap_or("其他")
                };
                ComboBox::from_id_salt(("camera-brand", tab.id))
                    .selected_text(selected_brand)
                    .width(brand.available_width())
                    .show_ui(brand, |ui| {
                        if ui
                            .selectable_label(selected_brand == "未设置", "未设置")
                            .clicked()
                            && !editable.make.trim().is_empty()
                        {
                            editable.make.clear();
                            brand_custom = false;
                        }
                        for candidate in CAMERA_BRANDS {
                            if ui
                                .selectable_label(selected_brand == candidate, candidate)
                                .clicked()
                                && selected_brand != candidate
                            {
                                if candidate == "其他" {
                                    brand_custom = true;
                                } else {
                                    editable.make = candidate.to_string();
                                    brand_custom = false;
                                }
                            }
                        }
                    });
                if brand_custom {
                    brand.add_space(4.0);
                    labeled_field(
                        brand,
                        "自定义品牌",
                        false,
                        "输入相机品牌",
                        &mut editable.make,
                    );
                }
                labeled_field(
                    &mut columns[1],
                    "相机型号",
                    true,
                    "例如 ILCE-7M4、EOS R5",
                    &mut editable.model,
                );
                labeled_field(
                    &mut columns[0],
                    "镜头品牌",
                    true,
                    "例如 SONY、SIGMA",
                    &mut editable.lens_make,
                );
                labeled_field(
                    &mut columns[1],
                    "镜头型号",
                    true,
                    "例如 FE 24-70mm F2.8 GM II",
                    &mut editable.lens_model,
                );
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("方向").size(11.5).color(p.muted));
                ComboBox::from_id_salt("orientation")
                    .selected_text(orientation_label(editable.orientation))
                    .width(156.0)
                    .show_ui(ui, |ui| {
                        for (value, label) in orientation_options() {
                            ui.selectable_value(&mut editable.orientation, value, label);
                        }
                    });
            });
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section_header(ui, "拍摄参数", "自动转换为 EXIF 有理数");
            ui.columns(3, |columns| {
                unit_field(&mut columns[0], "ISO", None, None, "100", &mut editable.iso);
                unit_field(
                    &mut columns[1],
                    "光圈",
                    Some("f /"),
                    None,
                    "2.8",
                    &mut editable.f_number,
                );
                unit_field(
                    &mut columns[2],
                    "快门",
                    None,
                    Some("s"),
                    "1/125",
                    &mut editable.exposure_time,
                );
                unit_field(
                    &mut columns[0],
                    "焦距",
                    None,
                    Some("mm"),
                    "35",
                    &mut editable.focal_length,
                );
                unit_field(
                    &mut columns[1],
                    "35mm 等效",
                    None,
                    Some("mm"),
                    "52",
                    &mut editable.focal_length_35mm,
                );
            });
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section_header(ui, "时间信息", "");
            datetime_field(ui, &mut editable.date_time_original);
            ui.horizontal(|ui| {
                ui.label(RichText::new("时区偏移").size(11.5).color(p.muted));
                ui.add(
                    TextEdit::singleline(&mut editable.offset_time_original)
                        .hint_text("+08:00")
                        .desired_width(96.0),
                );
                if widgets::btn_ghost(ui, "当前时间").clicked() {
                    insert_now = true;
                }
                if !editable.date_time_original.trim().is_empty()
                    && widgets::btn_ghost(ui, "清除").clicked()
                {
                    editable.date_time_original.clear();
                }
            });
        });

        ui.add_space(10.0);
        let mut open_single_map = false;
        widgets::card(ui, |ui| {
            widgets::section_header(
                ui,
                "GPS 位置",
                "十进制度 · 支持下方开源在线地图直接点选或展开大地图搜索",
            );
            ui.columns(3, |columns| {
                labeled_field(
                    &mut columns[0],
                    "纬度",
                    true,
                    "31.2304",
                    &mut editable.gps_latitude,
                );
                labeled_field(
                    &mut columns[1],
                    "经度",
                    true,
                    "121.4737",
                    &mut editable.gps_longitude,
                );
                labeled_field(
                    &mut columns[2],
                    "海拔 (m)",
                    true,
                    "12.5",
                    &mut editable.gps_altitude,
                );
            });
            let latitude = editable.gps_latitude.trim().parse::<f64>().ok();
            let longitude = editable.gps_longitude.trim().parse::<f64>().ok();
            let valid_coord = match (latitude, longitude) {
                (Some(lat), Some(lon))
                    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) =>
                {
                    Some((lat, lon))
                }
                _ => None,
            };
            let invalid = latitude.is_some_and(|v| !(-90.0..=90.0).contains(&v))
                || longitude.is_some_and(|v| !(-180.0..=180.0).contains(&v));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if invalid {
                    ui.label(
                        RichText::new("纬度需在 -90…90，经度需在 -180…180。")
                            .size(11.0)
                            .color(p.red),
                    );
                } else {
                    ui.label(
                        RichText::new("北纬/东经为正，南纬/西经为负；单击地图即可落点。")
                            .size(11.0)
                            .color(p.coffee),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if (!editable.gps_latitude.trim().is_empty()
                        || !editable.gps_longitude.trim().is_empty()
                        || !editable.gps_altitude.trim().is_empty())
                        && widgets::btn_ghost(ui, "清除位置").clicked()
                    {
                        editable.gps_latitude.clear();
                        editable.gps_longitude.clear();
                        editable.gps_altitude.clear();
                    }
                    if widgets::btn_tinted(ui, "大地图选点", p.ice)
                        .hover_tip("展开全屏在线地图，支持地名搜索与街道级精准选点")
                        .clicked()
                    {
                        open_single_map = true;
                    }
                });
            });
            ui.add_space(8.0);
            tab.edit_map
                .sync_external_coord(valid_coord, self.settings.theme);
            let outcome = map_picker::render_map_canvas(
                ui,
                &mut self.map_service,
                &mut tab.edit_map,
                220.0,
                true,
            );
            if let Some((lat, lon)) = outcome.picked {
                editable.gps_latitude = trim_float(lat, 6);
                editable.gps_longitude = trim_float(lon, 6);
            }
            if outcome.open_fullscreen {
                open_single_map = true;
            }
        });
        if open_single_map {
            self.open_map_picker(
                MapPickerTarget::SingleEdit { tab_id: tab.id },
                tab.edit_map.clone(),
            );
        }

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section_header(ui, "用户备注", "UserComment");
            ui.add(
                TextEdit::multiline(&mut editable.user_comment)
                    .hint_text("输入备注信息…")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
        });

        if insert_now {
            let now = chrono::Local::now();
            editable.date_time_original = now.format("%Y:%m:%d %H:%M:%S").to_string();
            editable.offset_time_original = now.format("%:z").to_string();
        }
        if backup != self.settings.backup {
            self.settings.backup = backup;
            self.settings_draft.backup = backup;
            self.settings.save();
        }
        if save_clicked {
            if let Some(details) = tab.details.as_mut() {
                details.editable = Some(editable);
            }
            self.save_selected(tab);
            return;
        }
        if reset_clicked {
            if let Some(details) = tab.details.as_mut() {
                details.editable = details.original.clone();
                details.write_error = None;
                details.brand_custom = details.original.as_ref().is_some_and(|fields| {
                    !fields.make.trim().is_empty() && known_camera_brand(&fields.make).is_none()
                });
            }
            self.set_toast(ToastKind::Info, "已撤销未保存的修改");
            return;
        }
        if let Some(details) = tab.details.as_mut() {
            details.editable = Some(editable);
            details.brand_custom = brand_custom;
        }
    }

    /// 批量工作台：批量 EXIF 写入、隐私脱敏、清单导出、以及带二次确认的「全部删除所选」。
    pub(super) fn show_batch_workbench(&mut self, ui: &mut Ui, tab: &mut FolderTab) {
        let p = widgets::palette(ui);
        let selected_paths: Vec<PathBuf> = tab.selected_set.iter().cloned().collect();
        let selected_entries: Vec<MediaEntry> = selected_paths
            .iter()
            .filter_map(|path| tab.entry_by_path(path).cloned())
            .collect();
        let total_count = selected_entries.len();
        let total_bytes: u64 = selected_entries.iter().map(|e| e.size).sum();
        let writable_paths: Vec<PathBuf> = selected_entries
            .iter()
            .filter(|e| e.kind == MediaKind::Image && is_writable_extension(&e.ext))
            .map(|e| e.path.clone())
            .collect();
        let writable_count = writable_paths.len();

        let mut apply_batch = false;
        let mut quick_strip_gps = false;
        let mut quick_strip_privacy = false;
        let mut request_delete = false;
        let mut export_csv = false;
        let mut export_json = false;
        let mut include_sha256 = ui.ctx().data(|d| {
            d.get_temp::<bool>(egui::Id::unique("manifest-include-sha256"))
                .unwrap_or(true)
        });
        let mut star_all: Option<bool> = None;
        let mut clear_multi = false;
        let mut open_batch_map = false;
        let mut backup = self.settings.backup;

        ScrollArea::vertical()
            .id_salt(("batch-workbench", tab.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    widgets::pill(ui, "批量工作台", p.ice);
                    ui.label(
                        RichText::new(format!("已选择 {total_count} 个文件"))
                            .size(19.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · 其中 {writable_count} 张支持写入 EXIF",
                            format_bytes(total_bytes)
                        ))
                        .size(11.5)
                        .color(p.coffee),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if widgets::btn_secondary(ui, "退出多选").clicked() {
                            clear_multi = true;
                        }
                        if widgets::btn_tinted(ui, &format!("删除所选 ({total_count})"), p.red)
                            .hover_tip("弹出二次确认：可移至系统回收站或彻底永久删除")
                            .clicked()
                        {
                            request_delete = true;
                        }
                        if widgets::btn_ghost(ui, "取消星标").clicked() {
                            star_all = Some(false);
                        }
                        if widgets::btn_ghost(ui, "★ 批量星标").clicked() {
                            star_all = Some(true);
                        }
                    });
                });

                ui.add_space(12.0);

                // Card 1: 导出清单
                widgets::card(ui, |ui| {
                    widgets::section_header(
                        ui,
                        "导出元数据清单",
                        "用于归档、交付核验或外部脚本处理",
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.checkbox(
                            &mut include_sha256,
                            RichText::new("附带每个文件的 SHA-256 校验值").size(12.0),
                        );
                        ui.add_space(8.0);
                        if widgets::btn_tinted(ui, "导出 CSV 清单", p.teal).clicked() {
                            export_csv = true;
                        }
                        if widgets::btn_secondary(ui, "导出 JSON 清单").clicked() {
                            export_json = true;
                        }
                    });
                });

                ui.add_space(12.0);

                // Card 2: 批量写入 EXIF（署名 + 相机/镜头 + 焦段/时间 + GPS 地图选点）
                widgets::card(ui, |ui| {
                    widgets::section_header(
                        ui,
                        "批量写入 EXIF",
                        "仅修改勾选的字段，未勾选字段在每张照片中保持原样",
                    );
                    if writable_count == 0 {
                        widgets::empty_hint(ui, "当前选中文件中没有支持写入 EXIF 的图片");
                        return;
                    }
                    let draft = &mut tab.batch_draft;

                    ui.label(RichText::new("署名与描述").size(11.5).strong().color(p.coffee));
                    ui.add_space(4.0);
                    batch_text_row(
                        ui,
                        &mut draft.apply_artist,
                        "作者",
                        "留空表示清除作者字段",
                        &mut draft.artist,
                    );
                    batch_text_row(
                        ui,
                        &mut draft.apply_copyright,
                        "版权",
                        "例如 © 2026 for404cat",
                        &mut draft.copyright,
                    );
                    batch_text_row(
                        ui,
                        &mut draft.apply_description,
                        "图像描述",
                        "留空表示清除描述",
                        &mut draft.description,
                    );
                    batch_text_row(
                        ui,
                        &mut draft.apply_software,
                        "处理软件",
                        "留空表示清除软件字段",
                        &mut draft.software,
                    );
                    batch_text_row(
                        ui,
                        &mut draft.apply_user_comment,
                        "用户备注",
                        "写入 UserComment",
                        &mut draft.user_comment,
                    );

                    ui.add_space(6.0);
                    widgets::divider(ui);
                    ui.add_space(8.0);

                    ui.label(
                        RichText::new("相机、镜头与焦段")
                            .size(11.5)
                            .strong()
                            .color(p.coffee),
                    );
                    ui.add_space(4.0);
                    ui.columns(2, |columns| {
                        batch_text_row(
                            &mut columns[0],
                            &mut draft.apply_make,
                            "相机品牌",
                            "例如 SONY / Canon / Panasonic",
                            &mut draft.make,
                        );
                        batch_text_row(
                            &mut columns[1],
                            &mut draft.apply_model,
                            "相机型号",
                            "例如 ILCE-7M4 / DC-S1",
                            &mut draft.model,
                        );
                        batch_text_row(
                            &mut columns[0],
                            &mut draft.apply_lens_make,
                            "镜头品牌",
                            "例如 SIGMA / FE / LUMIX",
                            &mut draft.lens_make,
                        );
                        batch_text_row(
                            &mut columns[1],
                            &mut draft.apply_lens_model,
                            "镜头型号",
                            "例如 FE 35mm F1.4 GM",
                            &mut draft.lens_model,
                        );
                        batch_text_row(
                            &mut columns[0],
                            &mut draft.apply_focal_length,
                            "焦距 (mm)",
                            "例如 35 或 85",
                            &mut draft.focal_length,
                        );
                        batch_text_row(
                            &mut columns[1],
                            &mut draft.apply_focal_length_35mm,
                            "35mm 等效",
                            "整数，例如 50",
                            &mut draft.focal_length_35mm,
                        );
                    });

                    // 拍摄时间（支持固定时间写入，或 ±天/时/分/秒 相对偏移校时）
                    ui.horizontal_wrapped(|ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(104.0, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if ui
                                    .checkbox(
                                        &mut draft.apply_date_time,
                                        RichText::new("固定拍摄时间").size(12.0),
                                    )
                                    .changed()
                                    && draft.apply_date_time
                                {
                                    draft.apply_time_shift = false;
                                }
                            },
                        );
                        ui.add_enabled(
                            draft.apply_date_time,
                            TextEdit::singleline(&mut draft.date_time_original)
                                .hint_text("YYYY:MM:DD HH:MM:SS")
                                .desired_width(185.0),
                        );
                        ui.add_enabled(
                            draft.apply_date_time,
                            TextEdit::singleline(&mut draft.offset_time_original)
                                .hint_text("+08:00")
                                .desired_width(72.0),
                        );
                        if draft.apply_date_time && widgets::btn_ghost(ui, "填入当前时间").clicked() {
                            let now = chrono::Local::now();
                            draft.date_time_original =
                                now.format("%Y:%m:%d %H:%M:%S").to_string();
                            draft.offset_time_original = now.format("%:z").to_string();
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(104.0, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if ui
                                    .checkbox(
                                        &mut draft.apply_time_shift,
                                        RichText::new("时间批量偏移").size(12.0),
                                    )
                                    .changed()
                                    && draft.apply_time_shift
                                {
                                    draft.apply_date_time = false;
                                }
                            },
                        );
                        ui.add_enabled(
                            draft.apply_time_shift,
                            egui::DragValue::new(&mut draft.shift_days)
                                .range(-3650..=3650)
                                .suffix(" 天"),
                        );
                        ui.add_enabled(
                            draft.apply_time_shift,
                            egui::DragValue::new(&mut draft.shift_hours)
                                .range(-23..=23)
                                .suffix(" 时"),
                        );
                        ui.add_enabled(
                            draft.apply_time_shift,
                            egui::DragValue::new(&mut draft.shift_minutes)
                                .range(-59..=59)
                                .suffix(" 分"),
                        );
                        ui.add_enabled(
                            draft.apply_time_shift,
                            egui::DragValue::new(&mut draft.shift_seconds)
                                .range(-59..=59)
                                .suffix(" 秒"),
                        );
                        ui.label(
                            RichText::new("修正时区或双机时间差，保留连拍间隔")
                                .size(10.5)
                                .color(p.coffee),
                        );
                    });

                    ui.add_space(6.0);
                    widgets::divider(ui);
                    ui.add_space(8.0);

                    // GPS 位置（支持批量写入 + 地图选点，或批量清除脱敏，二者互斥）
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut draft.apply_gps,
                                RichText::new("批量写入 GPS 位置（经纬度 / 海拔）")
                                    .size(12.0)
                                    .strong()
                                    .color(p.ice),
                            )
                            .changed()
                            && draft.apply_gps
                        {
                            draft.clear_gps = false;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::btn_tinted(ui, "大地图选点", p.ice)
                                .hover_tip("打开全屏开源地图，搜索地名并点选坐标批量写入")
                                .clicked()
                            {
                                open_batch_map = true;
                            }
                        });
                    });
                    if draft.apply_gps {
                        ui.add_space(6.0);
                        ui.columns(3, |columns| {
                            labeled_field(
                                &mut columns[0],
                                "纬度",
                                true,
                                "31.2304",
                                &mut draft.gps_latitude,
                            );
                            labeled_field(
                                &mut columns[1],
                                "经度",
                                true,
                                "121.4737",
                                &mut draft.gps_longitude,
                            );
                            labeled_field(
                                &mut columns[2],
                                "海拔 (m)",
                                true,
                                "12.5",
                                &mut draft.gps_altitude,
                            );
                        });
                        let batch_coord = match (
                            draft.gps_latitude.trim().parse::<f64>().ok(),
                            draft.gps_longitude.trim().parse::<f64>().ok(),
                        ) {
                            (Some(lat), Some(lon))
                                if (-90.0..=90.0).contains(&lat)
                                    && (-180.0..=180.0).contains(&lon) =>
                            {
                                Some((lat, lon))
                            }
                            _ => None,
                        };
                        ui.add_space(6.0);
                        tab.batch_map
                            .sync_external_coord(batch_coord, self.settings.theme);
                        let outcome = map_picker::render_map_canvas(
                            ui,
                            &mut self.map_service,
                            &mut tab.batch_map,
                            210.0,
                            true,
                        );
                        if let Some((lat, lon)) = outcome.picked {
                            draft.gps_latitude = trim_float(lat, 6);
                            draft.gps_longitude = trim_float(lon, 6);
                        }
                        if outcome.open_fullscreen {
                            open_batch_map = true;
                        }
                    }

                    ui.add_space(6.0);
                    if ui
                        .checkbox(
                            &mut draft.clear_gps,
                            RichText::new("批量清除所有选中照片的 GPS 经纬度与海拔（隐私脱敏）")
                                .size(12.0)
                                .color(p.amber),
                        )
                        .changed()
                        && draft.clear_gps
                    {
                        draft.apply_gps = false;
                    }

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut backup, RichText::new("写入前创建 .bak 备份").size(11.5));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if ui
                                .add_enabled(
                                    draft.has_any_change(),
                                    widgets::button_primary_widget(
                                        ui,
                                        &format!("应用到 {writable_count} 张图片"),
                                    ),
                                )
                                .clicked()
                            {
                                apply_batch = true;
                            }
                            if widgets::btn_tinted(ui, "一键全量隐私脱敏", p.amber)
                                .hover_tip("清空 GPS、相机型号、镜头、作者与备注（保留像素与拍摄方向）")
                                .clicked()
                            {
                                quick_strip_privacy = true;
                            }
                            if widgets::btn_tinted(ui, "一键仅清除 GPS", p.teal).clicked() {
                                quick_strip_gps = true;
                            }
                        });
                    });
                });

                ui.add_space(12.0);

                // Card 3: 批量文件清理（危险操作区，二次确认保护）
                widgets::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("批量删除文件")
                                    .size(14.0)
                                    .strong()
                                    .color(p.red),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "共 {total_count} 个文件（{}），点击右侧按钮后需二次确认（默认移至系统回收站）。",
                                    format_bytes(total_bytes)
                                ))
                                .size(11.0)
                                .color(p.muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::btn_danger(
                                ui,
                                &format!("全部删除所选 ({total_count})"),
                            )
                            .clicked()
                            {
                                request_delete = true;
                            }
                        });
                    });
                });

                ui.add_space(12.0);

                // Card 4: 已选文件清单预览
                widgets::card(ui, |ui| {
                    widgets::section_header(
                        ui,
                        "已选文件列表",
                        &format!("显示前 {} / {total_count} 项", total_count.min(40)),
                    );
                    for entry in selected_entries.iter().take(40) {
                        ui.horizontal(|ui| {
                            widgets::pill(ui, &entry.format_label(), p.coffee);
                            ui.add(
                                Label::new(RichText::new(&entry.name).size(12.0).color(p.text))
                                    .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(entry.size_label())
                                        .size(11.0)
                                        .monospace()
                                        .color(p.muted),
                                );
                                if let Some(res) = entry.resolution_label() {
                                    ui.label(
                                        RichText::new(res)
                                            .size(11.0)
                                            .monospace()
                                            .color(p.coffee),
                                    );
                                }
                            });
                        });
                        ui.add_space(2.0);
                    }
                });
                ui.add_space(20.0);
            });

        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::unique("manifest-include-sha256"), include_sha256);
        });
        if backup != self.settings.backup {
            self.settings.backup = backup;
            self.settings_draft.backup = backup;
            self.settings.save();
        }
        if request_delete && !selected_paths.is_empty() {
            self.pending_delete = Some(DeleteRequest {
                tab_id: tab.id,
                paths: selected_paths.clone(),
                total_bytes,
                title: format!("确认删除所选的 {total_count} 个文件"),
                confirm_permanent: false,
            });
        }
        if let Some(mark) = star_all {
            let auto_preferred = tab
                .vision_report
                .as_ref()
                .map(|r| r.preferred.clone())
                .unwrap_or_default();
            for path in &selected_paths {
                let is_auto = auto_preferred.contains(path);
                let current = self.ratings.is_favorite(path, is_auto);
                if current != mark {
                    self.ratings.toggle(path, is_auto);
                }
            }
            tab.filter_dirty = true;
            tab.favorites_dirty = true;
            self.set_toast(
                ToastKind::Success,
                if mark {
                    format!("已为 {total_count} 个文件设为星标")
                } else {
                    format!("已取消 {total_count} 个文件的星标")
                },
            );
        }
        if export_csv || export_json {
            let ext = if export_csv { "csv" } else { "json" };
            let default_name = format!("exif-manifest.{ext}");
            if let Some(output) = rfd::FileDialog::new()
                .set_title("保存元数据清单")
                .set_file_name(&default_name)
                .save_file()
            {
                let refs: Vec<&MediaEntry> = selected_entries.iter().collect();
                let res = if export_csv {
                    export_manifest_csv(&refs, include_sha256, &output)
                } else {
                    export_manifest_json(&refs, include_sha256, &output)
                };
                match res {
                    Ok(count) => self.set_toast(
                        ToastKind::Success,
                        format!("已导出 {count} 条清单到 {}", output.display()),
                    ),
                    Err(err) => self.set_toast(ToastKind::Error, err),
                }
            }
        }
        if quick_strip_privacy {
            let strip_draft = super::tab::BatchEditDraft {
                strip_all_privacy: true,
                ..Default::default()
            };
            self.execute_batch_exif(tab, &writable_paths, &strip_draft);
        } else if quick_strip_gps {
            let strip_draft = super::tab::BatchEditDraft {
                clear_gps: true,
                ..Default::default()
            };
            self.execute_batch_exif(tab, &writable_paths, &strip_draft);
        } else if apply_batch {
            let draft = tab.batch_draft.clone();
            self.execute_batch_exif(tab, &writable_paths, &draft);
        }
        if open_batch_map {
            let batch_coord = match (
                tab.batch_draft.gps_latitude.trim().parse::<f64>().ok(),
                tab.batch_draft.gps_longitude.trim().parse::<f64>().ok(),
            ) {
                (Some(lat), Some(lon))
                    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) =>
                {
                    Some((lat, lon))
                }
                _ => None,
            };
            tab.batch_map
                .sync_external_coord(batch_coord, self.settings.theme);
            self.open_map_picker(
                MapPickerTarget::BatchEdit { tab_id: tab.id },
                tab.batch_map.clone(),
            );
        }
        if clear_multi {
            if let Some(primary) = tab.selected.clone() {
                tab.set_single_selection(primary);
            } else {
                tab.selected_set.clear();
            }
        }
    }

    fn execute_batch_exif(
        &mut self,
        tab: &mut FolderTab,
        paths: &[PathBuf],
        draft: &super::tab::BatchEditDraft,
    ) {
        if paths.is_empty() {
            return;
        }
        let started = std::time::Instant::now();
        let make_backup = self.settings.backup;
        // 发挥 Rust 原生多线程优势：按 CPU 核心数并发读写 EXIF，大批量提速 4–8×
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(8)
            .min(paths.len())
            .max(1);
        let chunk_size = paths.len().div_ceil(workers);
        let mut results: Vec<(PathBuf, Result<(), String>)> = Vec::with_capacity(paths.len());

        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(workers);
            for chunk in paths.chunks(chunk_size) {
                handles.push(scope.spawn(move || {
                    let mut local = Vec::with_capacity(chunk.len());
                    for path in chunk {
                        let outcome = exif_io::read_editable(path).and_then(|mut fields| {
                            draft.apply_to(&mut fields);
                            exif_io::save_edits(path, &fields, make_backup).map(|_| ())
                        });
                        local.push((path.clone(), outcome));
                    }
                    local
                }));
            }
            for handle in handles {
                if let Ok(local) = handle.join() {
                    results.extend(local);
                }
            }
        });

        let mut ok_count = 0usize;
        let mut fail_count = 0usize;
        let mut last_error = None;
        for (path, res) in results {
            match res {
                Ok(()) => {
                    ok_count += 1;
                    let old_entry = tab.entry_by_path(&path).cloned();
                    self.meta_cache.forget(&path);
                    let new_entry = scan::load_entry(&path, &self.meta_cache);
                    if let Some(old) = &old_entry {
                        self.invalidate_entry_visuals(old);
                        tab.total_bytes = tab
                            .total_bytes
                            .saturating_sub(old.size)
                            .saturating_add(new_entry.size);
                    }
                    if let Some(idx) = tab.entries.iter().position(|e| e.path == path) {
                        tab.entries[idx] = new_entry;
                    }
                }
                Err(err) => {
                    fail_count += 1;
                    last_error = Some(err);
                }
            }
        }
        self.meta_cache.save();
        tab.entry_index_dirty = true;
        tab.filter_dirty = true;
        tab.stats_dirty = true;
        tab.details = None;
        tab.details_request = None;
        self.api_dirty = true;

        let elapsed = started.elapsed().as_secs_f32();
        if fail_count == 0 {
            self.set_toast(
                ToastKind::Success,
                format!("多线程批量写入完成：已更新 {ok_count} 张图片（{elapsed:.2}s）"),
            );
        } else {
            let detail = last_error.unwrap_or_default();
            self.set_toast(
                ToastKind::Error,
                format!(
                    "批量写入完成：成功 {ok_count}，失败 {fail_count}（{elapsed:.2}s · {detail}）"
                ),
            );
        }
    }
}

fn batch_text_row(ui: &mut Ui, enabled: &mut bool, label: &str, hint: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(104.0, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.checkbox(enabled, RichText::new(label).size(12.0));
            },
        );
        ui.add_enabled(
            *enabled,
            TextEdit::singleline(value)
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        );
    });
    ui.add_space(4.0);
}
