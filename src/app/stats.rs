use std::collections::BTreeMap;

use eframe::egui::{Align, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui};

use crate::model::{MediaEntry, format_bytes, format_duration, trim_float};
use crate::stats::{self, Stats};
use crate::widgets;

use super::helpers::{export_manifest_csv, export_manifest_json};
use super::tab::FolderTab;
use super::{ExifStudioApp, ToastKind};

impl ExifStudioApp {
    pub(super) fn central_stats(&mut self, ui: &mut Ui, tab: &mut FolderTab) {
        if tab.stats_dirty || tab.stats.is_none() {
            tab.stats = Some(Stats::compute(&tab.entries));
            tab.stats_dirty = false;
        }
        let mut export_csv = false;
        let mut export_json = false;
        if let Some(stats) = tab.stats.as_ref() {
            show_stats_view(
                ui,
                stats,
                tab.id,
                tab.scanning,
                &mut export_csv,
                &mut export_json,
            );
        }
        if export_csv || export_json {
            let ext = if export_csv { "csv" } else { "json" };
            let name = format!("folder-manifest.{ext}");
            if let Some(output) = rfd::FileDialog::new()
                .set_title("导出当前文件夹元数据清单")
                .set_file_name(&name)
                .save_file()
            {
                let refs: Vec<&MediaEntry> = tab.entries.iter().collect();
                let res = if export_csv {
                    export_manifest_csv(&refs, false, &output)
                } else {
                    export_manifest_json(&refs, false, &output)
                };
                match res {
                    Ok(count) => self.set_toast(
                        ToastKind::Success,
                        format!("已导出 {count} 条记录到 {}", output.display()),
                    ),
                    Err(err) => self.set_toast(ToastKind::Error, err),
                }
            }
        }
    }
}

fn show_stats_view(
    ui: &mut Ui,
    stats: &Stats,
    tab_id: u64,
    scanning: bool,
    export_csv: &mut bool,
    export_json: &mut bool,
) {
    let p = widgets::palette(ui);
    ScrollArea::vertical()
        .id_salt(("stats-scroll", tab_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 顶部极简标题栏
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("影像统计").size(22.0).strong().color(p.text));
                        ui.add_space(6.0);
                        widgets::pill(
                            ui,
                            &format!("{} 个媒体文件", stats.images + stats.videos),
                            p.ice,
                        );
                        if stats.errors > 0 {
                            widgets::pill(ui, &format!("{} 解析异常", stats.errors), p.red);
                        }
                        if scanning {
                            ui.spinner();
                        }
                    });
                    ui.label(
                        RichText::new("基于本地 EXIF 与视频容器元数据实时聚合，不写入数据库")
                            .size(11.0)
                            .color(p.coffee),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if stats.images + stats.videos > 0 {
                        if widgets::btn_secondary(ui, "导出 JSON").clicked() {
                            *export_json = true;
                        }
                        if widgets::btn_tinted(ui, "导出 CSV", p.teal).clicked() {
                            *export_csv = true;
                        }
                    }
                });
            });
            ui.add_space(14.0);

            let total_files = stats.images + stats.videos;
            if total_files == 0 {
                ui.add_space(60.0);
                widgets::card(ui, |ui| {
                    widgets::empty_hint(
                        ui,
                        if scanning {
                            "正在等待可统计的媒体文件…"
                        } else {
                            "当前文件夹还没有可统计的媒体文件"
                        },
                    );
                });
                return;
            }

            let span_sub = match (stats.years.keys().next(), stats.years.keys().next_back()) {
                (Some(first), Some(last)) if first == last => format!("{first} 年拍摄"),
                (Some(first), Some(last)) => format!("跨度 {first} – {last}"),
                _ => "无 EXIF 拍摄年份".to_string(),
            };
            let video_sub = if stats.video_seconds > 0.0 {
                format!("总时长 {}", format_duration(stats.video_seconds))
            } else {
                "无视频时长数据".to_string()
            };
            let total_bytes = stats.image_bytes + stats.video_bytes;
            let avg_size = format_bytes(total_bytes / total_files.max(1) as u64);
            let gps_pct = (stats.gps_count as f64 * 100.0 / total_files as f64).round() as usize;

            // 顶部 4 格高质感 KPI
            ui.columns(4, |columns| {
                widgets::metric_tile(
                    &mut columns[0],
                    "照片数量",
                    &stats.images.to_string(),
                    &span_sub,
                    p.ice,
                );
                widgets::metric_tile(
                    &mut columns[1],
                    "视频数量",
                    &stats.videos.to_string(),
                    &video_sub,
                    p.amber,
                );
                widgets::metric_tile(
                    &mut columns[2],
                    "媒体总占用",
                    &format_bytes(total_bytes),
                    &format!("单文件均重 {avg_size}"),
                    p.teal,
                );
                widgets::metric_tile(
                    &mut columns[3],
                    "包含 GPS 定位",
                    &stats.gps_count.to_string(),
                    &format!("占总文件 {gps_pct}%"),
                    p.green,
                );
            });

            ui.add_space(14.0);

            // 中部核心时间分布（左：年份柱图  右：月份柱图；柱宽严格克制 <= 36px）
            ui.columns(2, |columns| {
                stats_card(
                    &mut columns[0],
                    "拍摄年份分布",
                    "按 EXIF 拍摄时间",
                    |ui| {
                        widgets::years_chart(ui, &stats.years, p.amber);
                    },
                );
                stats_card(
                    &mut columns[1],
                    "月度拍摄节奏",
                    "全年 1–12 月聚合",
                    |ui| {
                        widgets::months_chart(ui, &stats.months, p.ice);
                    },
                );
            });

            ui.add_space(14.0);

            // 器材与格式构成（左右双列，留白均衡）
            ui.columns(2, |columns| {
                let left = &mut columns[0];
                stats_card(left, "文件格式构成", "", |ui| {
                    widgets::bar_rows(ui, &stats::sorted_counts(&stats.formats, 8), p.ice);
                });
                left.add_space(12.0);
                stats_card(left, "相机品牌 Top", "", |ui| {
                    widgets::bar_rows(ui, &stats::sorted_counts(&stats.makes, 8), p.teal);
                });
                left.add_space(12.0);
                stats_card(left, "常用分辨率 Top", "", |ui| {
                    widgets::bar_rows(
                        ui,
                        &stats::sorted_counts(&stats.image_resolutions, 6),
                        p.coffee,
                    );
                });

                let right = &mut columns[1];
                stats_card(right, "相机型号 Top", "", |ui| {
                    widgets::bar_rows(ui, &stats::sorted_counts(&stats.models, 8), p.amber);
                });
                right.add_space(12.0);
                stats_card(right, "镜头 Top", "", |ui| {
                    widgets::bar_rows(ui, &stats::sorted_counts(&stats.lenses, 8), p.green);
                });
            });

            ui.add_space(14.0);

            // 曝光三角分布
            stats_card(ui, "曝光参数分布", "ISO · 光圈 · 焦段", |ui| {
                exposure_section(ui, stats);
            });

            ui.add_space(14.0);

            // 地理分布
            stats_card(
                ui,
                "地理位置分布",
                &format!("{} 个文件带坐标", stats.gps_count),
                |ui| {
                    if stats.gps_points.is_empty() {
                        widgets::gps_scatter(ui, &stats.gps_points);
                    } else {
                        ui.columns(2, |columns| {
                            widgets::gps_scatter(&mut columns[0], &stats.gps_points);
                            if stats.gps_clusters.is_empty() {
                                widgets::empty_hint(&mut columns[1], "暂无位置聚类");
                            } else {
                                widgets::bar_rows(&mut columns[1], &stats.gps_clusters, p.teal);
                            }
                        });
                    }
                },
            );

            if stats.videos > 0 {
                ui.add_space(14.0);
                stats_card(ui, "视频专项概览", "", |ui| {
                    video_stats_section(ui, stats);
                });
            }
            ui.add_space(24.0);
        });
}

fn stats_card(ui: &mut Ui, title: &str, hint: &str, add: impl FnOnce(&mut Ui)) {
    widgets::card(ui, |ui| {
        widgets::section_header(ui, title, hint);
        add(ui);
    });
}

fn exposure_section(ui: &mut Ui, stats: &Stats) {
    let p = widgets::palette(ui);
    let iso_data: Vec<(String, usize)> = top_numeric_counts(&stats.isos, 8)
        .into_iter()
        .map(|(value, count)| (format!("ISO {value}"), count))
        .collect();
    let aperture_data: Vec<(String, usize)> = top_numeric_counts(&stats.apertures, 8)
        .into_iter()
        .map(|(value, count)| {
            let text = format!("f/{}", trim_float(value as f64 / 10.0, 1));
            (text, count)
        })
        .collect();
    ui.columns(3, |columns| {
        Frame::new()
            .inner_margin(Margin {
                left: 0,
                right: 10,
                top: 0,
                bottom: 0,
            })
            .show(&mut columns[0], |ui| {
                ui.label(
                    RichText::new("ISO 感光度")
                        .size(11.5)
                        .strong()
                        .color(p.coffee),
                );
                ui.add_space(6.0);
                widgets::bar_rows(ui, &iso_data, p.teal);
            });
        Frame::new()
            .inner_margin(Margin::symmetric(10, 0))
            .stroke(Stroke::NONE)
            .show(&mut columns[1], |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [
                        eframe::egui::pos2(r.left() - 10.0, r.top() + 2.0),
                        eframe::egui::pos2(r.left() - 10.0, r.bottom() - 2.0),
                    ],
                    Stroke::new(1.0, p.border),
                );
                ui.label(RichText::new("光圈").size(11.5).strong().color(p.coffee));
                ui.add_space(6.0);
                widgets::bar_rows(ui, &aperture_data, p.amber);
            });
        Frame::new()
            .inner_margin(Margin {
                left: 10,
                right: 0,
                top: 0,
                bottom: 0,
            })
            .show(&mut columns[2], |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment(
                    [
                        eframe::egui::pos2(r.left() - 10.0, r.top() + 2.0),
                        eframe::egui::pos2(r.left() - 10.0, r.bottom() - 2.0),
                    ],
                    Stroke::new(1.0, p.border),
                );
                ui.label(RichText::new("焦段").size(11.5).strong().color(p.coffee));
                ui.add_space(6.0);
                widgets::bar_rows(ui, &stats.focal_bins, p.ice);
            });
    });
}

fn video_stats_section(ui: &mut Ui, stats: &Stats) {
    let p = widgets::palette(ui);
    ui.horizontal(|ui| {
        widgets::pill(
            ui,
            &format!("总时长 {}", format_duration(stats.video_seconds)),
            p.teal,
        );
        widgets::pill(ui, &format!("共 {} 条视频", stats.videos), p.amber);
    });
    ui.add_space(10.0);
    ui.columns(2, |columns| {
        columns[0].label(RichText::new("视频编码").size(11.5).color(p.coffee));
        columns[0].add_space(4.0);
        widgets::bar_rows(
            &mut columns[0],
            &stats::sorted_counts(&stats.video_codecs, 8),
            p.ice,
        );
        columns[0].add_space(10.0);
        columns[0].label(RichText::new("拍摄设备").size(11.5).color(p.coffee));
        columns[0].add_space(4.0);
        widgets::bar_rows(
            &mut columns[0],
            &stats::sorted_counts(&stats.video_makes, 6),
            p.green,
        );

        columns[1].label(RichText::new("视频分辨率").size(11.5).color(p.coffee));
        columns[1].add_space(4.0);
        widgets::bar_rows(
            &mut columns[1],
            &stats::sorted_counts(&stats.video_resolutions, 8),
            p.amber,
        );
        if !stats.video_years.is_empty() {
            columns[1].add_space(10.0);
            widgets::years_chart(&mut columns[1], &stats.video_years, p.teal);
        }
    });
}

fn top_numeric_counts(map: &BTreeMap<u32, usize>, limit: usize) -> Vec<(u32, usize)> {
    let mut values: Vec<(u32, usize)> = map.iter().map(|(key, value)| (*key, *value)).collect();
    values.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    values.truncate(limit);
    values.sort_by_key(|(key, _)| *key);
    values
}
