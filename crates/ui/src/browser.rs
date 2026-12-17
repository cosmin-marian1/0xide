use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use egui::{RichText, Ui};

use crate::theme;

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

pub struct FileBrowser {
    pub working_dir: PathBuf,
    pub dir_input: String,
    pub search_query: String,
    pub entries: Vec<FileEntry>,
    pub new_folder_name: String,
    pub show_new_folder: bool,
    pub status: Option<String>,
}

impl Default for FileBrowser {
    fn default() -> Self {
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut browser = Self {
            dir_input: dir.display().to_string(),
            search_query: String::new(),
            working_dir: dir,
            entries: Vec::new(),
            new_folder_name: String::new(),
            show_new_folder: false,
            status: None,
        };
        browser.refresh();
        browser
    }
}

impl FileBrowser {
    pub fn refresh(&mut self) {
        self.entries.clear();
        let Ok(read_dir) = fs::read_dir(&self.working_dir) else {
            self.status = Some("Nu pot citi directorul.".to_owned());
            return;
        };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                dirs.push(FileEntry {
                    name,
                    path,
                    is_dir: true,
                });
            } else if is_audio_file(&path) {
                files.push(FileEntry {
                    name,
                    path,
                    is_dir: false,
                });
            }
        }
        dirs.sort_by_key(|a| a.name.to_lowercase());
        files.sort_by_key(|a| a.name.to_lowercase());
        self.entries.extend(dirs);
        self.entries.extend(files);
        self.status = None;
    }

    pub fn open_dir(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.dir_input = path.display().to_string();
            self.working_dir = path;
            self.refresh();
        } else {
            self.status = Some("Calea nu este un director valid.".to_owned());
        }
    }

    pub fn reveal_in_file_manager(&mut self) {
        let Ok(canon) = self.working_dir.canonicalize() else {
            self.status = Some("Director invalid pentru reveal.".to_owned());
            return;
        };
        match Command::new("xdg-open").arg(&canon).spawn() {
            Ok(_) => self.status = Some("Deschis în file manager.".to_owned()),
            Err(err) => self.status = Some(format!("xdg-open eșuat: {err}")),
        }
    }

    /// Renders the sidebar browser and returns a WAV path if the user clicked an audio file.
    pub fn ui(&mut self, ui: &mut Ui, open: &mut bool) -> Option<PathBuf> {
        let mut selected_audio = None;
        ui.set_max_width(ui.available_width());

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Project Files")
                    .strong()
                    .color(theme::ACCENT_LILAC),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(egui_phosphor::regular::X)
                    .on_hover_text("Închide Project Files")
                    .clicked()
                {
                    *open = false;
                }
                if ui
                    .small_button("Reveal")
                    .on_hover_text("Deschide în file manager (xdg-open)")
                    .clicked()
                {
                    self.reveal_in_file_manager();
                }
                if ui
                    .small_button("+Dir")
                    .on_hover_text("Creează folder nou")
                    .clicked()
                {
                    self.show_new_folder = !self.show_new_folder;
                }
                if ui
                    .small_button(egui_phosphor::regular::ARROW_CLOCKWISE)
                    .on_hover_text("Reîncarcă directorul")
                    .clicked()
                {
                    self.refresh();
                }
            });
        });

        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.dir_input)
                    .desired_width((ui.available_width() - 52.0).max(80.0))
                    .hint_text("/cale/director"),
            );
            if ui.small_button("Open").clicked()
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                let target = PathBuf::from(self.dir_input.trim());
                self.open_dir(target);
            }
        });

        ui.horizontal(|ui| {
            let clear_w = if self.search_query.is_empty() { 0.0 } else { 24.0 };
            ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width((ui.available_width() - clear_w).max(80.0))
                    .hint_text("Caută fișiere / foldere..."),
            );
            if !self.search_query.is_empty()
                && ui
                    .small_button("x")
                    .on_hover_text("Șterge căutarea")
                    .clicked()
            {
                self.search_query.clear();
            }
        });

        if self.show_new_folder {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_folder_name)
                        .desired_width(ui.available_width() - 56.0)
                        .hint_text("nume folder"),
                );
                if ui.small_button("Create").clicked() {
                    let name = self.new_folder_name.trim();
                    if !name.is_empty() && !name.contains('/') && !name.contains("..") {
                        let new_path = self.working_dir.join(name);
                        match fs::create_dir(&new_path) {
                            Ok(()) => {
                                self.new_folder_name.clear();
                                self.show_new_folder = false;
                                self.refresh();
                            }
                            Err(err) => {
                                self.status = Some(format!("Eroare creare folder: {err}"));
                            }
                        }
                    }
                }
            });
        }

        if let Some(parent) = self.working_dir.parent().map(Path::to_path_buf) {
            if ui
                .selectable_label(false, RichText::new(".. (sus)").color(theme::TEXT_SECONDARY))
                .clicked()
            {
                self.open_dir(parent);
            }
        }

        ui.separator();

        let mut nav_target = None;
        let query = self.search_query.trim().to_owned();
        egui::ScrollArea::vertical()
            .id_salt("browser_file_tree")
            .show(ui, |ui| {
                if self.entries.is_empty() {
                    ui.label(
                        RichText::new("Niciun fișier audio (.wav, .mp3) aici.")
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    );
                }
                let mut shown = 0usize;
                for entry in &self.entries {
                    if !matches_query(&entry.name, &query) {
                        continue;
                    }
                    shown += 1;
                    let label = if entry.is_dir {
                        format!("{} {}/", egui_phosphor::regular::FOLDER, entry.name)
                    } else {
                        format!("{} {}", egui_phosphor::regular::MUSIC_NOTE, entry.name)
                    };
                    let color = if entry.is_dir {
                        theme::TEXT_SECONDARY
                    } else {
                        theme::TEXT_PRIMARY
                    };
                    if ui
                        .selectable_label(false, RichText::new(label).color(color))
                        .clicked()
                    {
                        if entry.is_dir {
                            nav_target = Some(entry.path.clone());
                        } else {
                            selected_audio = Some(entry.path.clone());
                        }
                    }
                }
                if !self.entries.is_empty() && shown == 0 {
                    ui.label(
                        RichText::new(format!("Niciun rezultat pentru \"{query}\"."))
                            .small()
                            .color(theme::TEXT_SECONDARY),
                    );
                }
            });

        if let Some(dir) = nav_target {
            self.open_dir(dir);
        }

        if let Some(msg) = &self.status {
            ui.add_space(4.0);
            ui.label(RichText::new(msg).small().color(theme::TEXT_SECONDARY));
        }

        selected_audio
    }
}

fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("mp3"))
}

fn normalize_for_search(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        for lc in ch.to_lowercase() {
            let mapped = match lc {
                'á' | 'à' | 'â' | 'ä' | 'ã' | 'ă' | 'å' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ñ' => 'n',
                'ș' | 'ş' => 's',
                'ț' | 'ţ' => 't',
                'ç' => 'c',
                '-' | '_' | '–' | '—' | '.' => ' ',
                other => other,
            };
            out.push(mapped);
        }
    }
    out
}

pub fn matches_query(name: &str, query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let norm_name = normalize_for_search(name);
    let norm_query = normalize_for_search(trimmed);
    norm_query
        .split_whitespace()
        .all(|token| norm_name.contains(token))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_audio_file, matches_query};

    #[test]
    fn matches_artist_and_title_with_diacritics() {
        let name = "Tego Calderon - Cosa Buena Instrumental.mp3";
        assert!(matches_query(name, ""));
        assert!(matches_query(name, "tego calderon cosa buena"));
        assert!(matches_query(name, "Tego Calderón – Cosa Buena"));
        assert!(matches_query(name, "cosa tego"));
        assert!(!matches_query(name, "tego remix"));
    }

    #[test]
    fn accepts_wav_and_mp3_extensions() {
        assert!(is_audio_file(Path::new("beat.wav")));
        assert!(is_audio_file(Path::new("BEAT.WAV")));
        assert!(is_audio_file(Path::new(
            "Tego Calderon - Cosa Buena Instrumental.mp3"
        )));
        assert!(is_audio_file(Path::new("track.MP3")));
        assert!(!is_audio_file(Path::new("notes.txt")));
    }
}
