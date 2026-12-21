//! Right-hand control panel: validation, chapter expansion for `{n}` URL
//! templates, and the two tabs (Download / Advanced).

use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui::{self, RichText, Stroke, Ui};

use super::{col, fill_width, row, sh, sh_wrap, widgets, ScanxApp, Status, Tab};
use crate::core::{is_valid_url, parse_eink, parse_pages, safe_name, slug_for};
use crate::i18n::Translator;
use crate::themes::Theme;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OutputFormat {
    #[default]
    Cbz,
    Pdf,
    Images,
}

pub(super) struct Job {
    pub url: String,
    pub name: String,
}

/// Validated options for one GUI run.
pub(super) struct Request {
    pub jobs: Vec<Job>,
    pub out_dir: PathBuf,
    pub render: bool,
    pub formats: Vec<String>,
    pub keep_images: bool,
    pub page_from: usize,
    pub page_to: usize,
    pub skip: HashSet<usize>,
    pub rotate: u32,
    pub rotate_pages: HashSet<usize>,
    pub workers: usize,
    pub retries: usize,
    pub rate: f64,
    pub eink: Option<(u32, u32)>,
    pub skip_existing: bool,
    pub allow_partial: bool,
}

fn parse_count(text: &str, default: i64) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(default);
    }
    trimmed.parse::<i64>().ok()
}

/// Turn the form fields into a validated request, or return a localized
/// message explaining what is wrong.
pub(super) fn build_request(
    form: &super::Form,
    choices: &[(String, Option<String>)],
    t: &Translator,
) -> Result<Request, String> {
    let url_text = form.url.trim().to_string();
    if url_text.is_empty() {
        return Err(t.tr("gui.status_waiting_url"));
    }
    let series = form.series.trim().to_string();
    let mut jobs: Vec<Job> = Vec::new();

    if url_text.contains("{n") {
        let chapters_text = form.chapters.trim();
        if chapters_text.is_empty() {
            return Err(t.trf("gui.status_template_chapters", &[("n", "{n}".to_string())]));
        }
        let numbers = parse_pages(chapters_text).map_err(|_| t.tr("gui.status_number_error"))?;
        let mut sorted: Vec<usize> = numbers.into_iter().collect();
        sorted.sort_unstable();
        if sorted.len() > 500 {
            return Err(t.tr("gui.status_advanced_numbers"));
        }
        let width = sorted
            .last()
            .map(|number| number.to_string().len())
            .unwrap_or(1);
        for number in sorted {
            let url = crate::cli::format_pattern(&url_text, number as i64)
                .map_err(|_| t.tr("gui.status_template_invalid"))?;
            if !is_valid_url(&url) {
                return Err(t.trf("gui.status_invalid_url", &[("url", url)]));
            }
            let name = if series.is_empty() {
                slug_for(&url)
            } else {
                safe_name(&format!("{} - {:0width$}", series, number, width = width))
            };
            jobs.push(Job { url, name });
        }
    } else if url_text.contains('{') || url_text.contains('}') {
        return Err(t.tr("gui.status_template_invalid"));
    } else {
        if !is_valid_url(&url_text) {
            return Err(t.trf("gui.status_invalid_url", &[("url", url_text.clone())]));
        }
        let name = if series.is_empty() {
            slug_for(&url_text)
        } else {
            safe_name(&series)
        };
        jobs.push(Job {
            url: url_text,
            name,
        });
    }

    let number_error = || t.tr("gui.status_number_error");
    let page_from = parse_count(&form.page_from, 1).ok_or_else(number_error)?;
    if page_from < 1 {
        return Err(number_error());
    }
    let page_to = parse_count(&form.page_to, 0).ok_or_else(number_error)?;
    if page_to < 0 || (page_to != 0 && page_to < page_from) {
        return Err(number_error());
    }
    let skip = parse_pages(&form.skip).map_err(|error| error.localized(t))?;
    let rotate_pages = parse_pages(&form.rotate_pages).map_err(|error| error.localized(t))?;

    let advanced = || t.tr("gui.status_advanced_numbers");
    let workers = parse_count(&form.workers, 6).ok_or_else(advanced)?;
    if !(1..=16).contains(&workers) {
        return Err(advanced());
    }
    let retries = parse_count(&form.retries, 4).ok_or_else(advanced)?;
    if retries < 1 {
        return Err(advanced());
    }
    let rate = match form.rate.trim() {
        "" => 4.0,
        text => text
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0)
            .ok_or_else(advanced)?,
    };

    let custom = form.eink_custom.trim();
    let eink = if !custom.is_empty() {
        parse_eink(custom).map_err(|error| error.localized(t))?
    } else {
        let key = choices
            .get(form.eink_choice)
            .and_then(|(_, key)| key.clone());
        match key {
            Some(key) => parse_eink(&key).map_err(|error| error.localized(t))?,
            None => None,
        }
    };

    let (formats, keep_images) = match form.format {
        OutputFormat::Cbz => (vec!["cbz".to_string()], form.keep_images),
        OutputFormat::Pdf => (vec!["pdf".to_string()], form.keep_images),
        OutputFormat::Images => (Vec::new(), true),
    };
    let out_text = form.out.trim();
    let out_dir = PathBuf::from(if out_text.is_empty() {
        "downloads"
    } else {
        out_text
    });

    Ok(Request {
        jobs,
        out_dir,
        render: form.render,
        formats,
        keep_images,
        page_from: page_from as usize,
        page_to: page_to as usize,
        skip,
        rotate: form.rotate,
        rotate_pages,
        workers: workers as usize,
        retries: retries as usize,
        rate,
        eink,
        skip_existing: form.skip_existing,
        allow_partial: form.allow_partial,
    })
}

// ------------------------------------------------------------ UI helpers
fn primary_button(ui: &mut Ui, pal: &Theme, text: String, enabled: bool, size: egui::Vec2) -> bool {
    let mut clicked = false;
    ui.add_enabled_ui(enabled, |ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = pal.accent;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
        w.hovered.weak_bg_fill = pal.accent_hover;
        w.hovered.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
        w.active.weak_bg_fill = pal.accent_hover;
        w.active.fg_stroke = Stroke::new(1.0_f32, pal.accent_fg);
        clicked = ui
            .add(egui::Button::new(RichText::new(text).strong()).min_size(size))
            .clicked();
    });
    clicked
}

fn heading(ui: &mut Ui, pal: &Theme, text: &str) {
    ui.label(
        RichText::new(text.to_string())
            .size(15.0)
            .strong()
            .color(pal.text),
    );
}

fn hint(ui: &mut Ui, rtl: bool, pal: &Theme, text: &str) {
    col(ui, rtl, |ui| {
        sh_wrap(ui, text, 11.5, pal.muted, fill_width(ui));
    });
}

fn text_field(ui: &mut Ui, value: &mut String, hint_text: &str) {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint_text.to_string())
            .desired_width(fill_width(ui)),
    );
}

/// Buttons pressed in the form; the panel applies them once the borrows end.
#[derive(Default)]
pub(super) struct FormAction {
    pub start: bool,
    pub pause: bool,
    pub cancel: bool,
}

impl ScanxApp {
    pub(super) fn form_ui(&mut self, ui: &mut Ui, pal: &Theme, rtl: bool) -> FormAction {
        let mut action = FormAction::default();
        let pressed = self.status_and_actions(ui, pal, rtl);
        action.start |= pressed.start;
        action.pause |= pressed.pause;
        action.cancel |= pressed.cancel;
        ui.add_space(8.0);

        let download_tab = self.label("gui.download_tab");
        let advanced_tab = self.label("gui.advanced_tab");
        row(ui, rtl, |ui| {
            ui.selectable_value(
                &mut self.tab,
                Tab::Download,
                RichText::new(download_tab).size(15.0).strong(),
            );
            ui.selectable_value(
                &mut self.tab,
                Tab::Advanced,
                RichText::new(advanced_tab).size(15.0).strong(),
            );
        });
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        match self.tab {
            Tab::Download => self.download_tab(ui, pal, rtl),
            Tab::Advanced => self.advanced_tab(ui, pal, rtl),
        }
        action
    }

    fn status_and_actions(&mut self, ui: &mut Ui, pal: &Theme, rtl: bool) -> FormAction {
        let status_text = match &self.status {
            Status::Idle => self.label("gui.status_ready"),
            Status::Running => {
                let total = if self.progress.1 > 0 {
                    self.progress.1
                } else {
                    self.pages_total
                };
                let text = self.label_with(
                    "gui.status_running",
                    &[
                        ("current", self.progress.0.to_string()),
                        ("total", total.to_string()),
                    ],
                );
                if let Some((index, count, name)) = &self.chapter {
                    let chapter_text = self.label_with(
                        "gui.status_chapter",
                        &[
                            ("index", index.to_string()),
                            ("count", count.to_string()),
                            ("name", sh(name)),
                        ],
                    );
                    format!("{} — {}", chapter_text, text)
                } else {
                    text
                }
            }
            Status::Paused => self.label("gui.status_paused"),
            Status::Cancelling => self.label("gui.status_cancelling"),
            Status::Text(text) => sh(text),
        };
        let status_color = if matches!(self.status, Status::Text(_)) && self.status_error {
            pal.error
        } else if self.status == Status::Idle {
            pal.muted
        } else {
            pal.text
        };
        col(ui, rtl, |ui| {
            ui.label(RichText::new(status_text).size(13.0).color(status_color));
        });
        ui.add_space(4.0);

        let total = if self.progress.1 > 0 {
            self.progress.1
        } else {
            self.pages_total
        };
        let fraction = if self.running && total > 0 {
            (self.progress.0 as f32 / total as f32).clamp(0.0, 1.0)
        } else if self.running {
            0.0
        } else {
            0.0
        };
        let bar_text = if self.running && total > 0 {
            format!("{}/{}", self.progress.0, total)
        } else if self.running {
            "...".to_string()
        } else {
            String::new()
        };
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(fill_width(ui))
                .fill(pal.accent)
                .text(bar_text),
        );
        ui.add_space(6.0);

        let start_label = self.label("gui.start");
        let pause_label = if self.paused {
            self.label("gui.resume")
        } else {
            self.label("gui.pause")
        };
        let cancel_label = self.label("gui.cancel");
        let mut start_clicked = false;
        let mut pause_clicked = false;
        let mut cancel_clicked = false;
        row(ui, rtl, |ui| {
            let size = egui::vec2(140.0, 34.0);
            if primary_button(ui, pal, start_label, !self.running, size) {
                start_clicked = true;
            }
            if ui
                .add_enabled(
                    self.running,
                    egui::Button::new(RichText::new(pause_label).strong()).min_size(size),
                )
                .clicked()
            {
                pause_clicked = true;
            }
            if ui
                .add_enabled(
                    self.running && self.status != Status::Cancelling,
                    egui::Button::new(RichText::new(cancel_label).strong()).min_size(size),
                )
                .clicked()
            {
                cancel_clicked = true;
            }
        });
        // Actions are applied by the caller once the borrows above are finished.
        FormAction {
            start: start_clicked,
            pause: pause_clicked,
            cancel: cancel_clicked,
        }
    }

    fn download_tab(&mut self, ui: &mut Ui, pal: &Theme, rtl: bool) {
        let chapter_box = self.label("gui.chapter_box");
        heading(ui, pal, &chapter_box);
        ui.add_space(2.0);
        col(ui, rtl, |ui| {
            let url_label = self.label("gui.url_label");
            ui.label(RichText::new(url_label).color(pal.muted));
            text_field(
                ui,
                &mut self.form.url,
                "https://example.com/series/chapter-{n}",
            );
            let url_hint = self.label("gui.url_hint");
            hint(ui, rtl, pal, &url_hint);

            let series_label = self.label("gui.series_label");
            ui.label(RichText::new(series_label).color(pal.muted));
            text_field(ui, &mut self.form.series, "");
            let series_hint = self.label("gui.series_hint");
            hint(ui, rtl, pal, &series_hint);

            let chapters_label = self.label("gui.chapter_numbers_label");
            ui.label(RichText::new(chapters_label).color(pal.muted));
            text_field(ui, &mut self.form.chapters, "1-3");
            let chapters_hint = self.label("gui.chapter_numbers_hint");
            hint(ui, rtl, pal, &chapters_hint);

            let pages_text = if self.pages_total > 0 {
                self.label_with(
                    "gui.pages_found",
                    &[("count", self.pages_total.to_string())],
                )
            } else {
                self.label("gui.pages_none")
            };
            ui.label(RichText::new(pages_text).size(12.5).color(pal.muted));

            row(ui, rtl, |ui| {
                let pages_label = self.label("gui.pages_label");
                ui.label(RichText::new(pages_label).color(pal.muted));
                let from_label = self.label("gui.pages_from");
                ui.label(RichText::new(from_label).color(pal.muted));
                ui.add(egui::TextEdit::singleline(&mut self.form.page_from).desired_width(52.0));
                let to_label = self.label("gui.pages_to");
                ui.label(RichText::new(to_label).color(pal.muted));
                ui.add(egui::TextEdit::singleline(&mut self.form.page_to).desired_width(52.0));
                let to_hint = self.label("gui.pages_to_hint");
                ui.label(RichText::new(to_hint).size(11.5).color(pal.muted));
            });
            let skip_label = self.label("gui.skip_label");
            ui.label(RichText::new(skip_label).color(pal.muted));
            let skip_hint = self.label("gui.skip_hint");
            text_field(ui, &mut self.form.skip, &skip_hint);
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        let format_box = self.label("gui.format_box");
        heading(ui, pal, &format_box);
        col(ui, rtl, |ui| {
            row(ui, rtl, |ui| {
                let format_label = self.label("gui.format_label");
                ui.label(RichText::new(format_label).color(pal.muted));
                let cbz = self.label("gui.format_cbz");
                let pdf = self.label("gui.format_pdf");
                let images = self.label("gui.format_images");
                widgets::radio_value(
                    ui,
                    rtl,
                    &mut self.form.format,
                    OutputFormat::Cbz,
                    cbz,
                    pal.text,
                );
                widgets::radio_value(
                    ui,
                    rtl,
                    &mut self.form.format,
                    OutputFormat::Pdf,
                    pdf,
                    pal.text,
                );
                widgets::radio_value(
                    ui,
                    rtl,
                    &mut self.form.format,
                    OutputFormat::Images,
                    images,
                    pal.text,
                );
            });
            let keep_label = self.label("gui.keep_images");
            let keep_enabled = self.form.format != OutputFormat::Images;
            ui.add_enabled_ui(keep_enabled, |ui| {
                widgets::checkbox(ui, rtl, &mut self.form.keep_images, keep_label, pal.text);
            });

            row(ui, rtl, |ui| {
                let rotation_label = self.label("gui.rotation_label");
                ui.label(RichText::new(rotation_label).color(pal.muted));
                egui::ComboBox::from_id_salt("scanx_rotate")
                    .selected_text(format!("{}°", self.form.rotate))
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for angle in [0u32, 90, 180, 270] {
                            ui.selectable_value(
                                &mut self.form.rotate,
                                angle,
                                format!("{}°", angle),
                            );
                        }
                    });
                let rotate_pages_label = self.label("gui.rotate_pages_label");
                ui.label(RichText::new(rotate_pages_label).color(pal.muted));
                let rotate_hint = self.label("gui.rotate_pages_hint");
                ui.add(
                    egui::TextEdit::singleline(&mut self.form.rotate_pages)
                        .hint_text(rotate_hint)
                        .desired_width(fill_width(ui)),
                );
            });

            let render_label = self.label("gui.render_check");
            widgets::checkbox(ui, rtl, &mut self.form.render, render_label, pal.text);
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        let output_box = self.label("gui.output_box");
        heading(ui, pal, &output_box);
        col(ui, rtl, |ui| {
            let browse_label = self.label("gui.browse");
            let mut browse = false;
            row(ui, rtl, |ui| {
                let hint_text = "downloads".to_string();
                text_field(ui, &mut self.form.out, &hint_text);
                browse = ui
                    .add(egui::Button::new(browse_label).min_size(egui::vec2(96.0, 28.0)))
                    .clicked();
            });
            if browse {
                self.picker = Some(super::Picker::open(&self.form.out));
            }
        });
    }

    fn advanced_tab(&mut self, ui: &mut Ui, pal: &Theme, rtl: bool) {
        let speed_box = self.label("gui.speed_box");
        heading(ui, pal, &speed_box);
        col(ui, rtl, |ui| {
            row(ui, rtl, |ui| {
                let workers_label = self.label("gui.workers_label");
                ui.label(RichText::new(workers_label).color(pal.muted));
                ui.add(egui::TextEdit::singleline(&mut self.form.workers).desired_width(56.0));
                let workers_hint = self.label("gui.workers_hint");
                ui.label(RichText::new(workers_hint).size(11.5).color(pal.muted));
            });
            row(ui, rtl, |ui| {
                let rate_label = self.label("gui.rate_label");
                ui.label(RichText::new(rate_label).color(pal.muted));
                ui.add(egui::TextEdit::singleline(&mut self.form.rate).desired_width(56.0));
                let rate_hint = self.label("gui.rate_hint");
                ui.label(RichText::new(rate_hint).size(11.5).color(pal.muted));
            });
            row(ui, rtl, |ui| {
                let retries_label = self.label("gui.retries_label");
                ui.label(RichText::new(retries_label).color(pal.muted));
                ui.add(egui::TextEdit::singleline(&mut self.form.retries).desired_width(56.0));
                let retries_hint = self.label("gui.retries_hint");
                ui.label(RichText::new(retries_hint).size(11.5).color(pal.muted));
            });
            let skip_label = self.label("gui.skip_existing");
            widgets::checkbox(ui, rtl, &mut self.form.skip_existing, skip_label, pal.text);
            let partial_label = self.label("gui.allow_partial");
            widgets::checkbox(
                ui,
                rtl,
                &mut self.form.allow_partial,
                partial_label,
                pal.text,
            );
        });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);
        let eink_box = self.label("gui.eink_box");
        let eink_tip = self.label("gui.eink_tip");
        heading(ui, pal, &eink_box);
        col(ui, rtl, |ui| {
            let choices: Vec<String> = self
                .eink_choices
                .iter()
                .map(|(label, _)| sh(label))
                .collect();
            let selected = choices
                .get(self.form.eink_choice)
                .cloned()
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("scanx_eink")
                .selected_text(selected)
                .width(fill_width(ui))
                .show_ui(ui, |ui| {
                    for (index, label) in choices.iter().enumerate() {
                        ui.selectable_value(&mut self.form.eink_choice, index, label);
                    }
                })
                .response
                .on_hover_text(eink_tip);
            row(ui, rtl, |ui| {
                let custom_label = self.label("gui.eink_custom_label");
                ui.label(RichText::new(custom_label).color(pal.muted));
                let custom_hint = "1264x1680".to_string();
                text_field(ui, &mut self.form.eink_custom, &custom_hint);
            });
            let eink_hint = self.label("gui.eink_hint");
            hint(ui, rtl, pal, &eink_hint);
        });
    }
}
