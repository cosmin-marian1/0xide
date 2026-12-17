use shared::{EngineCommand, MeterSnapshot};

use super::state::OxideApp;

impl OxideApp {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context, meters: MeterSnapshot) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (save, open, undo, redo, space, rec, mute, solo, bypass, esc, del) = ctx.input(|i| {
            let cmd = i.modifiers.command || i.modifiers.ctrl;
            let z = i.key_pressed(egui::Key::Z);
            let y = i.key_pressed(egui::Key::Y);
            (
                cmd && i.key_pressed(egui::Key::S),
                cmd && i.key_pressed(egui::Key::O),
                cmd && z && !i.modifiers.shift,
                (cmd && z && i.modifiers.shift) || (cmd && y),
                i.key_pressed(egui::Key::Space),
                !cmd && i.key_pressed(egui::Key::R),
                !cmd && i.key_pressed(egui::Key::M),
                !cmd && i.key_pressed(egui::Key::S),
                !cmd && i.key_pressed(egui::Key::B),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
            )
        });
        if save {
            let path = std::path::PathBuf::from(self.project_path.trim());
            self.save_project_to(&path);
            return;
        }
        if open {
            let path = std::path::PathBuf::from(self.project_path.trim());
            self.load_project_from(&path);
            return;
        }
        if undo {
            self.undo();
            return;
        }
        if redo {
            self.redo();
            return;
        }
        if del {
            if self.clip_selection.is_some() {
                self.delete_selected_range();
            } else {
                self.clear_selected_clip();
            }
        }
        if space {
            if meters.is_playing {
                self.send_engine(EngineCommand::Stop, Some("Oprit (Space)".to_owned()));
            } else {
                self.send_engine(EngineCommand::Play, Some("Redare pornită (Space)".to_owned()));
            }
        }
        if rec {
            self.toggle_record(meters.is_recording);
        }
        if mute {
            if let Some(t) = self.tracks.get_mut(self.selected_track) {
                t.muted = !t.muted;
                let name = t.name.clone();
                let m = t.muted;
                self.sync_track_gains();
                self.status_line = format!("{name}: Mute {}", if m { "ON" } else { "OFF" });
            }
        }
        if solo {
            if let Some(t) = self.tracks.get_mut(self.selected_track) {
                t.solo = !t.solo;
                let name = t.name.clone();
                let s = t.solo;
                self.sync_track_gains();
                self.status_line = format!("{name}: Solo {}", if s { "ON" } else { "OFF" });
            }
        }
        if bypass {
            let idx = self.selected_track.min(self.tracks.len().saturating_sub(1));
            if let Some(t) = self.tracks.get_mut(idx) {
                t.params.bypass = !t.params.bypass;
                let b = t.params.bypass;
                let name = t.name.clone();
                self.push_track_params(idx);
                self.status_line = format!("{name}: A/B Bypass {}", if b { "ON" } else { "OFF" });
            }
        }
        if esc {
            self.ai_drawer_open = false;
            self.sidebar_open = false;
        }
    }

}
