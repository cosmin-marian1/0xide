use egui::{Align, Color32, CornerRadius, Frame, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use shared::{EngineCommand, MeterSnapshot, TrackId, TrackKind, MAX_TRACKS};

use crate::theme;

use super::mixer::{render_stereo_meter, track_meter_peaks};
use super::state::{track_kind_label, DraggingClip, OxideApp, SnapMode, TrackView, UiClip};

impl OxideApp {
    pub(super) fn split_clip_at_playhead(&mut self, at_sec: f32) -> bool {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let Some(clip_pos) = self.tracks.get(idx).and_then(|t| {
            t.clips
                .iter()
                .position(|c| at_sec > c.start_sec + 0.02 && at_sec < c.start_sec + c.dur_sec - 0.02)
        }) else {
            return false;
        };
        let clip_id = self.tracks[idx].clips[clip_pos].id;
        let tid = self.track_id_at(idx);
        if let Err(err) = self.engine.split_clip(tid, clip_id, at_sec) {
            self.status_line = format!("Split eșuat: {err}");
            return false;
        }
        if let Some(clips) = self.engine.track_clips(tid) {
            self.tracks[idx].clips = clips;
        } else {
            let orig = self.tracks[idx].clips.remove(clip_pos);
            let left_dur = (at_sec - orig.start_sec).max(0.01);
            let right_dur = (orig.dur_sec - left_dur).max(0.01);
            let frac = (left_dur / orig.dur_sec.max(0.001)).clamp(0.0, 1.0);
            let split_idx = ((orig.peaks.len() as f32 * frac).round() as usize)
                .min(orig.peaks.len());
            let left_peaks = orig.peaks[..split_idx].to_vec();
            let right_peaks = orig.peaks[split_idx..].to_vec();
            let right_id = self.next_local_clip_id;
            self.next_local_clip_id += 1;
            self.tracks[idx].clips.insert(
                clip_pos,
                UiClip {
                    id: orig.id,
                    start_sec: orig.start_sec,
                    dur_sec: left_dur,
                    peaks: left_peaks,
                    name: orig.name.clone(),
                },
            );
            self.tracks[idx].clips.insert(
                clip_pos + 1,
                UiClip {
                    id: right_id,
                    start_sec: at_sec,
                    dur_sec: right_dur,
                    peaks: right_peaks,
                    name: orig.name,
                },
            );
        }
        self.status_line = format!("Split clip la {at_sec:.2}s");
        true
    }

    pub(super) fn move_clip_to_track(
        &mut self,
        clip_id: u64,
        source_idx: usize,
        target_idx: usize,
        start_sec: f32,
    ) -> bool {
        let clamped_start = start_sec.max(0.0);
        if source_idx >= self.tracks.len() || target_idx >= self.tracks.len() {
            return false;
        }
        let source_tid = self.track_id_at(source_idx);
        let target_tid = self.track_id_at(target_idx);
        if let Err(err) = self.engine.move_clip(clip_id, target_tid, clamped_start) {
            self.status_line = format!("Mutare clip eșuată: {err}");
            return false;
        }
        let synced_src = self.engine.track_clips(source_tid);
        let synced_dst = self.engine.track_clips(target_tid);
        if let (Some(src_clips), Some(dst_clips)) = (synced_src, synced_dst) {
            self.tracks[source_idx].clips = src_clips;
            self.tracks[target_idx].clips = dst_clips;
        } else {
            let Some(pos) = self.tracks[source_idx]
                .clips
                .iter()
                .position(|c| c.id == clip_id)
            else {
                return false;
            };
            let mut clip = self.tracks[source_idx].clips.remove(pos);
            clip.start_sec = clamped_start;
            self.tracks[target_idx].clips.push(clip);
        }
        for i in [source_idx, target_idx] {
            self.tracks[i].clip_dur_sec = self.tracks[i]
                .clips
                .iter()
                .map(|c| c.start_sec + c.dur_sec)
                .fold(0.0_f32, f32::max);
        }
        self.status_line = format!(
            "Clip mutat pe Track {} la {clamped_start:.2}s",
            target_idx + 1
        );
        true
    }

    pub(super) fn delete_selected_range(&mut self) {
        let Some((idx, a, b)) = self.clip_selection else {
            return;
        };
        if b - a <= 0.01 {
            return;
        }
        let tid = self.track_id_at(idx);
        self.send_engine(
            EngineCommand::DeleteClipRange(tid, a, b),
            Some(format!("Tăiat interval {a:.2}s–{b:.2}s")),
        );
        self.clip_selection = None;
        self.refresh_track_waveform(idx);
    }

    pub(super) fn trim_selected_range(&mut self) {
        let Some((idx, a, b)) = self.clip_selection else {
            return;
        };
        if b - a <= 0.01 {
            return;
        }
        let tid = self.track_id_at(idx);
        self.send_engine(
            EngineCommand::SetClipTrim(tid, a, b),
            Some(format!("Trim la {a:.2}s–{b:.2}s")),
        );
        self.clip_selection = None;
        self.refresh_track_waveform(idx);
    }

    pub(super) fn clear_selected_clip(&mut self) {
        let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
        let tid = self.track_id_at(idx);
        self.send_engine(
            EngineCommand::ClearClip(tid),
            Some(format!("Clip șters de pe Track {}", idx + 1)),
        );
        if self.clip_selection.is_some_and(|(s_idx, _, _)| s_idx == idx) {
            self.clip_selection = None;
        }
        self.refresh_track_waveform(idx);
    }


    pub(super) fn render_playlist(&mut self, ui: &mut Ui, meters: MeterSnapshot) {
        // Header bar: sidebar toggle arrow docked right of track header + timeline zoom
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Playlist")
                    .strong()
                    .size(14.0)
                    .color(theme::TEXT_PRIMARY),
            );
            let arrow = if self.sidebar_open {
                format!("{} Files", egui_phosphor::regular::CARET_LEFT)
            } else {
                format!("{} Files", egui_phosphor::regular::CARET_RIGHT)
            };
            if ui
                .small_button(arrow)
                .on_hover_text("Deschide/închide Project Files")
                .clicked()
            {
                self.sidebar_open = !self.sidebar_open;
            }
            ui.separator();
            ui.label(RichText::new("Zoom").small().color(theme::TEXT_SECONDARY));
            ui.add(
                egui::Slider::new(&mut self.timeline_zoom, 0.5..=8.0)
                    .show_value(false)
                    .max_decimals(1),
            );
            ui.label(
                RichText::new(format!("{:.1}x", self.timeline_zoom))
                    .small()
                    .monospace()
                    .color(theme::TEXT_SECONDARY),
            );
            ui.separator();
            ui.label(RichText::new("Snap").small().color(theme::TEXT_SECONDARY));
            egui::ComboBox::from_id_salt("playlist_snap_mode")
                .width(64.0)
                .selected_text(self.snap_mode.label())
                .show_ui(ui, |ui| {
                    for mode in SnapMode::ALL {
                        ui.selectable_value(&mut self.snap_mode, mode, mode.label());
                    }
                });
            let follow_btn = egui::Button::new("Follow").small().fill(if self.follow_playhead {
                theme::ACCENT_LILAC.gamma_multiply(0.3)
            } else {
                theme::BG_WIDGET
            });
            if ui
                .add(follow_btn)
                .on_hover_text("Urmărește playhead-ul în timpul redării")
                .clicked()
            {
                self.follow_playhead = !self.follow_playhead;
            }
            ui.separator();
            let has_sel = self
                .clip_selection
                .is_some_and(|(_, a, b)| b - a > 0.01);
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(format!("{} Cut Sel", egui_phosphor::regular::SCISSORS))
                        .small(),
                )
                .on_hover_text("Taie selecția curentă din clip (Delete)")
                .clicked()
            {
                self.delete_selected_range();
            }
            let can_split = self.tracks.get(self.selected_track).is_some_and(|t| {
                t.clips.iter().any(|c| {
                    meters.playhead_sec > c.start_sec + 0.02
                        && meters.playhead_sec < c.start_sec + c.dur_sec - 0.02
                })
            });
            if ui
                .add_enabled(
                    can_split,
                    egui::Button::new(format!("{} Split", egui_phosphor::regular::SCISSORS))
                        .small(),
                )
                .on_hover_text("Împarte clipul la linia verde (playhead) în 2 bucăți")
                .clicked()
            {
                self.split_clip_at_playhead(meters.playhead_sec);
            }
            if ui
                .add_enabled(
                    has_sel,
                    egui::Button::new(format!("{} Trim Sel", egui_phosphor::regular::CROP)).small(),
                )
                .on_hover_text("Păstrează doar selecția curentă (trim)")
                .clicked()
            {
                self.trim_selected_range();
            }
            let has_clip = self.tracks.get(self.selected_track).is_some_and(|t| {
                !t.clips.is_empty() || !t.waveform.is_empty() || t.clip_path.is_some()
            });
            if ui
                .add_enabled(
                    has_clip,
                    egui::Button::new(format!("{} Clear", egui_phosphor::regular::X)).small(),
                )
                .on_hover_text("Șterge clipul de pe track-ul selectat")
                .clicked()
            {
                self.clear_selected_clip();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Click: seek · Split: taie la playhead · Drag clip: mută liber")
                        .small()
                        .color(theme::TEXT_SECONDARY),
                );
            });
        });

        ui.add_space(6.0);

        let mut gain_changed = false;
        let mut toggled_enabled: Option<(TrackId, bool)> = None;
        let mut toggled_kind: Option<(TrackId, TrackKind)> = None;
        let mut timeline_x_range: Option<(f32, f32)> = None;
        let mut timeline_y_range: Option<(f32, f32)> = None;
        let mut lane_rects: Vec<(usize, Rect)> = Vec::with_capacity(self.tracks.len());
        let track_count = self.tracks.len();
        let px_per_sec = 48.0 * self.timeline_zoom;
        let max_clip_dur = self
            .tracks
            .iter()
            .map(|t| {
                let clips_end = t
                    .clips
                    .iter()
                    .map(|c| c.start_sec + c.dur_sec)
                    .fold(0.0_f32, f32::max);
                t.clip_dur_sec.max(clips_end)
            })
            .fold(0.0_f32, f32::max);
        let timeline_dur_sec = max_clip_dur.max(meters.playhead_sec + 10.0).max(30.0);
        const TRACK_HEADER_W: f32 = 340.0;
        let min_lane_w = (ui.available_width() - TRACK_HEADER_W - 28.0).max(260.0);
        let lane_w = (timeline_dur_sec * px_per_sec).max(min_lane_w);
        let scroll_h = (ui.available_height() - 34.0).max(160.0);

        egui::ScrollArea::vertical()
            .id_salt("playlist_tracks_vscroll")
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    // Left column: pinned track headers (never scroll horizontally)
                    ui.vertical(|ui| {
                        ui.set_min_width(TRACK_HEADER_W);
                        ui.set_max_width(TRACK_HEADER_W);
                        for idx in 0..track_count {
                            let is_selected = self.selected_track == idx;
                            let (peak_l, peak_r) =
                                track_meter_peaks(meters, self.track_id_at(idx));
                            let track = &mut self.tracks[idx];
                            let row_fill = if is_selected {
                                Color32::from_rgba_premultiplied(0x28, 0x20, 0x3D, 0xEC)
                            } else {
                                theme::BG_PANEL
                            };
                            let row_stroke = if is_selected {
                                Stroke::new(1.0_f32, theme::ACCENT_LILAC)
                            } else {
                                Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                            };

                            let frame_resp = Frame::new()
                                .fill(row_fill)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(6, 6))
                                .stroke(row_stroke)
                                .show(ui, |ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(TRACK_HEADER_W - 14.0, 44.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            let en_label = if track.enabled {
                                                egui_phosphor::regular::RECORD
                                            } else {
                                                egui_phosphor::regular::CIRCLE
                                            };
                                            let en_color = if track.enabled {
                                                theme::METER_SAFE
                                            } else {
                                                theme::TEXT_SECONDARY
                                            };
                                            if ui
                                                .button(RichText::new(en_label).color(en_color))
                                                .on_hover_text("Activ / Inactiv")
                                                .clicked()
                                            {
                                                track.enabled = !track.enabled;
                                                toggled_enabled =
                                                    Some((track.engine_id, track.enabled));
                                                gain_changed = true;
                                            }

                                            let kind_btn = egui::Button::new(
                                                RichText::new(track_kind_label(track.kind))
                                                    .small()
                                                    .strong()
                                                    .color(if track.kind == TrackKind::Vocal {
                                                        theme::ACCENT_LILAC
                                                    } else {
                                                        theme::TEXT_SECONDARY
                                                    }),
                                            );
                                            if ui
                                                .add(kind_btn)
                                                .on_hover_text(
                                                    "Tip track: Vocal (VOC) / Audio (AUD)",
                                                )
                                                .clicked()
                                            {
                                                track.kind = match track.kind {
                                                    TrackKind::Audio => TrackKind::Vocal,
                                                    TrackKind::Vocal => TrackKind::Audio,
                                                };
                                                toggled_kind = Some((track.engine_id, track.kind));
                                            }

                                            ui.allocate_ui_with_layout(
                                                Vec2::new(92.0, 24.0),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.set_min_width(92.0);
                                                    ui.set_max_width(92.0);
                                                    if self.renaming_track == Some(idx) {
                                                        let resp = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut self.rename_buf,
                                                            )
                                                            .desired_width(88.0),
                                                        );
                                                        let commit = resp.lost_focus()
                                                            || ui.input(|i| {
                                                                i.key_pressed(egui::Key::Enter)
                                                            });
                                                        let cancel = ui.input(|i| {
                                                            i.key_pressed(egui::Key::Escape)
                                                        });
                                                        if cancel {
                                                            self.renaming_track = None;
                                                        } else if commit {
                                                            let trimmed = self.rename_buf.trim();
                                                            if !trimmed.is_empty() {
                                                                track.name = trimmed.to_owned();
                                                            }
                                                            self.renaming_track = None;
                                                        }
                                                    } else {
                                                        let name_resp = ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(&track.name)
                                                                        .strong()
                                                                        .color(if track.enabled {
                                                                            theme::TEXT_PRIMARY
                                                                        } else {
                                                                            theme::TEXT_SECONDARY
                                                                        }),
                                                                )
                                                                .selected(is_selected)
                                                                .frame(is_selected)
                                                                .truncate(),
                                                            )
                                                            .on_hover_text(
                                                                "Click: selectează · Dublu-click: redenumește",
                                                            );
                                                        if name_resp.double_clicked() {
                                                            self.renaming_track = Some(idx);
                                                            self.rename_buf = track.name.clone();
                                                        } else if name_resp.clicked() {
                                                            self.selected_track = idx;
                                                        }
                                                    }
                                                },
                                            );

                                            if ui.toggle_value(&mut track.muted, "M").changed() {
                                                gain_changed = true;
                                            }
                                            if ui.toggle_value(&mut track.solo, "S").changed() {
                                                gain_changed = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut track.gain_db)
                                                        .range(-48.0..=12.0)
                                                        .speed(0.2)
                                                        .suffix("dB"),
                                                )
                                                .changed()
                                            {
                                                gain_changed = true;
                                            }
                                            render_stereo_meter(ui, peak_l, peak_r);
                                        },
                                    );
                                });
                            if frame_resp.response.clicked() {
                                self.selected_track = idx;
                            }
                            ui.add_space(4.0);
                        }
                    });

                    // Right column: horizontal-only ScrollArea for inner timeline lanes + playhead
                    let scroll_out = egui::ScrollArea::horizontal()
                        .id_salt("playlist_lanes_hscroll")
                        .horizontal_scroll_offset(self.timeline_scroll_x)
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                for idx in 0..track_count {
                                    let is_selected = self.selected_track == idx;
                                    let track = &self.tracks[idx];
                                    let row_fill = if is_selected {
                                        Color32::from_rgba_premultiplied(0x28, 0x20, 0x3D, 0xEC)
                                    } else {
                                        theme::BG_PANEL
                                    };
                                    let row_stroke = if is_selected {
                                        Stroke::new(1.0_f32, theme::ACCENT_LILAC)
                                    } else {
                                        Stroke::new(1.0_f32, theme::BORDER_SUBTLE)
                                    };

                                    let mut seek_to: Option<f32> = None;
                                    Frame::new()
                                        .fill(row_fill)
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(egui::Margin::symmetric(6, 6))
                                        .stroke(row_stroke)
                                        .show(ui, |ui| {
                                            let (rect, lane_resp) = ui.allocate_exact_size(
                                                Vec2::new(lane_w, 44.0),
                                                Sense::click_and_drag(),
                                            );
                                            if lane_resp.clicked() {
                                                self.selected_track = idx;
                                                self.clip_selection = None;
                                                if let Some(pos) = lane_resp.interact_pointer_pos() {
                                                    let t = ((pos.x - rect.left()) / px_per_sec)
                                                        .max(0.0);
                                                    seek_to = Some(t);
                                                }
                                            }
                                            if lane_resp.drag_started() {
                                                self.selected_track = idx;
                                                if let Some(pos) = lane_resp.interact_pointer_pos() {
                                                    let t = ((pos.x - rect.left()) / px_per_sec)
                                                        .max(0.0);
                                                    if let Some(hit) = track.clips.iter().find(|c| {
                                                        t >= c.start_sec
                                                            && t <= c.start_sec + c.dur_sec
                                                    }) {
                                                        self.dragging_clip = Some(DraggingClip {
                                                            clip_id: hit.id,
                                                            source_track_idx: idx,
                                                            grab_offset_sec: (t - hit.start_sec)
                                                                .max(0.0),
                                                            current_track_idx: idx,
                                                            current_start_sec: hit.start_sec,
                                                        });
                                                        self.clip_selection = None;
                                                        self.drag_anchor = None;
                                                    } else {
                                                        self.drag_anchor = Some((idx, t));
                                                        self.clip_selection = Some((idx, t, t));
                                                    }
                                                }
                                            }
                                            if lane_resp.dragged() && self.dragging_clip.is_none() {
                                                if let (Some((a_idx, a_t)), Some(pos)) =
                                                    (self.drag_anchor, lane_resp.interact_pointer_pos())
                                                {
                                                    if a_idx == idx {
                                                        let b_t = ((pos.x - rect.left())
                                                            / px_per_sec)
                                                            .max(0.0);
                                                        self.clip_selection = Some((
                                                            idx,
                                                            a_t.min(b_t),
                                                            a_t.max(b_t),
                                                        ));
                                                    }
                                                }
                                            }
                                            if lane_resp.drag_stopped() {
                                                self.drag_anchor = None;
                                            }
                                            lane_rects.push((idx, rect));
                                            timeline_x_range = Some((rect.left(), rect.right()));
                                            timeline_y_range = Some(match timeline_y_range {
                                                Some((y0, y1)) => {
                                                    (y0.min(rect.top()), y1.max(rect.bottom()))
                                                }
                                                None => (rect.top(), rect.bottom()),
                                            });
                                            paint_timeline_lane(
                                                ui,
                                                rect,
                                                track,
                                                meters.playhead_sec,
                                                self.timeline_zoom,
                                                self.bpm,
                                                self.snap_mode,
                                                meters.is_recording
                                                    && track.kind == TrackKind::Vocal
                                                    && idx == self.selected_track,
                                                self.dragging_clip.map(|d| d.clip_id),
                                            );
                                            if let Some((sel_idx, a, b)) = self.clip_selection {
                                                if sel_idx == idx && b - a > 0.01 {
                                                    let sx0 = (rect.left() + a * px_per_sec)
                                                        .clamp(rect.left(), rect.right());
                                                    let sx1 = (rect.left() + b * px_per_sec)
                                                        .clamp(rect.left(), rect.right());
                                                    let sel_rect = Rect::from_min_max(
                                                        Pos2::new(sx0, rect.top()),
                                                        Pos2::new(sx1, rect.bottom()),
                                                    );
                                                    ui.painter().rect_filled(
                                                        sel_rect,
                                                        2.0,
                                                        theme::ACCENT_LILAC.gamma_multiply(0.28),
                                                    );
                                                    ui.painter().rect_stroke(
                                                        sel_rect,
                                                        2.0,
                                                        Stroke::new(1.0_f32, theme::ACCENT_LILAC),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                }
                                            }
                                        });
                                    if let Some(t) = seek_to {
                                        self.send_engine(
                                            EngineCommand::Seek(t),
                                            Some(format!("Seek la {t:.2}s")),
                                        );
                                    }
                                    ui.add_space(4.0);
                                }

                                // Update & paint active clip drag across tracks
                                if let Some(mut drag) = self.dragging_clip {
                                    let primary_down = ui.input(|i| i.pointer.primary_down());
                                    if let (Some((x0, _)), Some(pos)) = (
                                        timeline_x_range,
                                        ui.input(|i| i.pointer.interact_pos()),
                                    ) {
                                        let raw_start =
                                            ((pos.x - x0) / px_per_sec - drag.grab_offset_sec)
                                                .max(0.0);
                                        let bypass_snap = ui.input(|i| i.modifiers.alt);
                                        drag.current_start_sec = if bypass_snap {
                                            raw_start
                                        } else {
                                            self.snap_mode.snap_sec(raw_start, self.bpm)
                                        };
                                        if let Some((hit_idx, _)) = lane_rects
                                            .iter()
                                            .find(|(_, r)| pos.y >= r.top() && pos.y <= r.bottom())
                                        {
                                            drag.current_track_idx = *hit_idx;
                                        }
                                    }
                                    if let Some((_, target_rect)) = lane_rects
                                        .iter()
                                        .find(|(i, _)| *i == drag.current_track_idx)
                                    {
                                        if let Some(clip) = self
                                            .tracks
                                            .get(drag.source_track_idx)
                                            .and_then(|t| {
                                                t.clips.iter().find(|c| c.id == drag.clip_id)
                                            })
                                        {
                                            paint_clip_block(
                                                ui.painter_at(*target_rect),
                                                *target_rect,
                                                clip,
                                                drag.current_start_sec,
                                                px_per_sec,
                                                theme::METER_SAFE,
                                                true,
                                            );
                                        }
                                    }
                                    if primary_down {
                                        self.dragging_clip = Some(drag);
                                    } else {
                                        self.dragging_clip = None;
                                        self.move_clip_to_track(
                                            drag.clip_id,
                                            drag.source_track_idx,
                                            drag.current_track_idx,
                                            drag.current_start_sec,
                                        );
                                    }
                                }

                                // Global FL Studio-style vertical playhead line across all track lanes
                                if let (Some((x0, x1)), Some((y0, y1))) =
                                    (timeline_x_range, timeline_y_range)
                                {
                                    let ph_x =
                                        (x0 + meters.playhead_sec * px_per_sec).clamp(x0, x1);
                                    let painter = ui.painter();
                                    painter.line_segment(
                                        [Pos2::new(ph_x, y0 - 4.0), Pos2::new(ph_x, y1)],
                                        Stroke::new(2.0_f32, theme::METER_SAFE),
                                    );
                                    painter.add(Shape::convex_polygon(
                                        vec![
                                            Pos2::new(ph_x - 5.0, y0 - 8.0),
                                            Pos2::new(ph_x + 5.0, y0 - 8.0),
                                            Pos2::new(ph_x, y0 - 1.0),
                                        ],
                                        theme::METER_SAFE,
                                        Stroke::NONE,
                                    ));
                                    if self.follow_playhead && meters.is_playing {
                                        ui.scroll_to_rect(
                                            Rect::from_center_size(
                                                Pos2::new(ph_x, y0),
                                                Vec2::new(80.0, 20.0),
                                            ),
                                            None,
                                        );
                                    }
                                }
                            });
                        });

                    self.timeline_scroll_x = scroll_out.state.offset.x;
                    let viewport = scroll_out.inner_rect;
                    let (ctrl_scroll_y, pointer_pos) = ui.input(|i| {
                        let scroll_y = if i.modifiers.ctrl {
                            i.raw_scroll_delta.y
                        } else {
                            0.0
                        };
                        (scroll_y, i.pointer.hover_pos())
                    });
                    if ctrl_scroll_y.abs() > 0.1 {
                        if let Some(pos) = pointer_pos.filter(|p| viewport.contains(*p)) {
                            let old_zoom = self.timeline_zoom;
                            let factor = if ctrl_scroll_y > 0.0 { 1.15 } else { 1.0 / 1.15 };
                            let new_zoom = (old_zoom * factor).clamp(0.5, 8.0);
                            let cursor_rel_x = (pos.x - viewport.left()).max(0.0);
                            self.timeline_scroll_x = zoom_scroll_offset(
                                old_zoom,
                                new_zoom,
                                self.timeline_scroll_x,
                                cursor_rel_x,
                            );
                            self.timeline_zoom = new_zoom;
                        }
                    }
                });
            });

        ui.add_space(4.0);
        let can_add = self.tracks.len() < MAX_TRACKS;
        if ui
            .add_enabled(can_add, egui::Button::new("+ Add Track"))
            .on_disabled_hover_text(format!("Limită maximă de {MAX_TRACKS} track-uri atinsă"))
            .clicked()
            && can_add
        {
            self.add_audio_track();
        }

        if let Some((tid, en)) = toggled_enabled {
            self.send_engine(EngineCommand::SetTrackEnabled(tid, en), None);
        }

        if let Some((tid, kind)) = toggled_kind {
            self.send_engine(EngineCommand::SetTrackKind(tid, kind), None);
        }

        if gain_changed {
            self.sync_track_gains();
        }
    }

}

fn paint_clip_block(
    painter: egui::Painter,
    lane_rect: Rect,
    clip: &UiClip,
    start_sec: f32,
    px_per_sec: f32,
    wave_color: Color32,
    is_dragging: bool,
) {
    let x0 = lane_rect.left() + start_sec * px_per_sec;
    let w = (clip.dur_sec * px_per_sec).max(8.0);
    let clip_rect = Rect::from_min_max(
        Pos2::new(x0, lane_rect.top() + 2.0),
        Pos2::new((x0 + w).min(lane_rect.right()), lane_rect.bottom() - 2.0),
    );
    if clip_rect.width() <= 1.0 {
        return;
    }
    let fill = if is_dragging {
        theme::METER_SAFE.gamma_multiply(0.22)
    } else {
        theme::ACCENT_LILAC.gamma_multiply(0.14)
    };
    let border = if is_dragging {
        theme::METER_SAFE
    } else {
        theme::ACCENT_LILAC.gamma_multiply(0.65)
    };
    painter.rect_filled(clip_rect, 4.0, fill);
    painter.rect_stroke(
        clip_rect,
        4.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let mid_y = clip_rect.center().y;
    let n = clip.peaks.len().max(1) as f32;
    for (i, &amp) in clip.peaks.iter().enumerate() {
        let x = x0 + (i as f32 / n) * w;
        if x < clip_rect.left() || x > clip_rect.right() - 1.0 {
            continue;
        }
        let h = amp.clamp(0.02, 1.0) * clip_rect.height() * 0.42;
        painter.line_segment(
            [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
            Stroke::new(1.5_f32, wave_color),
        );
    }
}

pub(super) fn zoom_scroll_offset(
    old_zoom: f32,
    new_zoom: f32,
    old_scroll_x: f32,
    cursor_rel_x: f32,
) -> f32 {
    let old_px = (48.0 * old_zoom).max(1.0);
    let new_px = (48.0 * new_zoom).max(1.0);
    let t_under_cursor = (old_scroll_x + cursor_rel_x) / old_px;
    (t_under_cursor * new_px - cursor_rel_x).max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn paint_timeline_lane(
    ui: &Ui,
    rect: Rect,
    track: &TrackView,
    _playhead_sec: f32,
    zoom: f32,
    bpm: f32,
    snap_mode: SnapMode,
    is_recording_here: bool,
    dragging_clip_id: Option<u64>,
) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, theme::BG_GLASS_DEEP);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(
            1.0_f32,
            if is_recording_here {
                theme::METER_HOT
            } else {
                theme::BORDER_SUBTLE
            },
        ),
        egui::StrokeKind::Inside,
    );

    let px_per_sec = 48.0 * zoom;
    let beat_sec = 60.0 / bpm.clamp(40.0, 240.0);
    let sub_step = snap_mode.step_sec(bpm).unwrap_or(beat_sec);
    let sub_px = sub_step * px_per_sec;
    if sub_px >= 6.0 {
        let mut t = sub_step;
        while rect.left() + t * px_per_sec < rect.right() {
            let x = rect.left() + t * px_per_sec;
            let beat_idx = (t / beat_sec).round();
            let is_beat = ((t / beat_sec) - beat_idx).abs() < 1e-3;
            let is_bar = is_beat && (beat_idx as i32) % 4 == 0;
            let (width, alpha) = if is_bar {
                (1.2_f32, 0.45)
            } else if is_beat {
                (1.0_f32, 0.22)
            } else {
                (0.75_f32, 0.10)
            };
            painter.line_segment(
                [Pos2::new(x, rect.top() + 1.0), Pos2::new(x, rect.bottom() - 1.0)],
                Stroke::new(width, theme::BORDER_SUBTLE.gamma_multiply(alpha)),
            );
            t += sub_step;
        }
    }

    let mid_y = rect.center().y;
    painter.line_segment(
        [Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
        Stroke::new(1.0_f32, theme::BORDER_SUBTLE.gamma_multiply(0.5)),
    );

    let wave_color = if is_recording_here {
        theme::METER_HOT
    } else if track.enabled {
        theme::ACCENT_LILAC
    } else {
        theme::TEXT_SECONDARY
    };

    if !is_recording_here && !track.clips.is_empty() {
        for clip in &track.clips {
            if dragging_clip_id == Some(clip.id) {
                continue;
            }
            paint_clip_block(
                ui.painter_at(rect),
                rect,
                clip,
                clip.start_sec,
                px_per_sec,
                wave_color,
                false,
            );
        }
        return;
    }

    // Draw waveform if clip loaded or recording
    if !track.waveform.is_empty() {
        let clip_w = if track.clip_dur_sec > 0.0 {
            track.clip_dur_sec * px_per_sec
        } else {
            track.waveform.len() as f32 * (3.0 * zoom).clamp(1.5, 10.0)
        };
        let n = track.waveform.len().max(1) as f32;
        for (i, &amp) in track.waveform.iter().enumerate() {
            let x = rect.left() + (i as f32 / n) * clip_w;
            if x > rect.right() - 2.0 {
                break;
            }
            let h = amp.clamp(0.02, 1.0) * rect.height() * 0.44;
            painter.line_segment(
                [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
                Stroke::new(1.5_f32, wave_color),
            );
        }
    }
}

