//! In-app book picker, independent of desktop file portal availability.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, RichText};

use crate::{AMBER, CREAM, DARK, ERROR, Lang, MUTED};

struct Entry {
    path: PathBuf,
    directory: bool,
}

pub struct FileBrowser {
    directory: PathBuf,
    address: String,
    entries: Vec<Entry>,
    selected: Option<PathBuf>,
    error: Option<String>,
}

pub enum Action {
    Continue,
    Cancel,
    Open(PathBuf),
}

fn supported(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        ["pdf", "epub", "txt"]
            .iter()
            .any(|ext| s.eq_ignore_ascii_case(ext))
    })
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Default for FileBrowser {
    fn default() -> Self {
        let home = home();
        let downloads = home.join("Downloads");
        let mut browser = Self {
            directory: home.clone(),
            address: String::new(),
            entries: Vec::new(),
            selected: None,
            error: None,
        };
        browser.navigate(if downloads.is_dir() { downloads } else { home });
        browser
    }
}

impl FileBrowser {
    fn navigate(&mut self, path: PathBuf) {
        match std::fs::read_dir(&path) {
            Ok(entries) => {
                let mut entries: Vec<_> = entries
                    .filter_map(Result::ok)
                    .filter_map(|entry| {
                        let path = entry.path();
                        let directory = path.is_dir();
                        (directory || (path.is_file() && supported(&path)))
                            .then_some(Entry { path, directory })
                    })
                    .collect();
                entries.sort_by_key(|e| {
                    (
                        !e.directory,
                        e.path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_lowercase(),
                    )
                });
                self.directory = path;
                self.address = self.directory.display().to_string();
                self.entries = entries;
                self.selected = None;
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    /// Accepts a directory or a full book path typed into the address field.
    fn go(&mut self) -> Action {
        let path = PathBuf::from(self.address.trim().trim_matches('"'));
        let path = if path.is_absolute() {
            path
        } else {
            self.directory.join(path)
        };
        if path.is_file() && supported(&path) {
            return Action::Open(path);
        }
        if path.is_dir() {
            self.navigate(path);
        } else {
            self.error = Some("Path does not exist or is not a supported book.".into());
        }
        Action::Continue
    }

    pub fn ui(&mut self, ctx: &egui::Context, lang: Lang) -> Action {
        let tr = lang == Lang::Tr;
        let label = |en: &'static str, turkish: &'static str| if tr { turkish } else { en };
        let mut action = Action::Continue;
        let mut navigate = None;
        let mut go = false;
        let response = egui::Modal::new(egui::Id::unique("book_file_browser"))
            .frame(
                egui::Frame::new()
                    .fill(DARK)
                    .stroke(egui::Stroke::new(1.0, MUTED))
                    .corner_radius(16)
                    .inner_margin(20),
            )
            .show(ctx, |ui| {
                ui.set_width(560.0);
                ui.label(
                    RichText::new(label("Choose a book", "Kitap seçin"))
                        .size(24.0)
                        .color(CREAM),
                );
                ui.label(
                    RichText::new(label(
                        "Browse folders or paste a full file path.",
                        "Klasörlere göz atın veya tam dosya yolunu yapıştırın.",
                    ))
                    .color(MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let response = ui.add_sized(
                        [ui.available_width() - 62.0, 30.0],
                        egui::TextEdit::singleline(&mut self.address),
                    );
                    go = ui.button(label("Go", "Git")).clicked()
                        || (response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                });
                ui.horizontal(|ui| {
                    if ui.button(label("Home", "Ev")).clicked() {
                        navigate = Some(home());
                    }
                    if ui
                        .add_enabled(
                            self.directory.parent().is_some(),
                            egui::Button::new(label("Up", "Üst")),
                        )
                        .clicked()
                    {
                        navigate = self.directory.parent().map(Path::to_owned);
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("book_files")
                    .max_height(260.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if self.entries.is_empty() {
                            ui.label(
                                RichText::new(label(
                                    "No folders or supported books here.",
                                    "Burada klasör veya desteklenen kitap yok.",
                                ))
                                .color(MUTED),
                            );
                        }
                        for entry in &self.entries {
                            let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
                            let name = if entry.directory {
                                format!("▸  {name}")
                            } else {
                                name.into_owned()
                            };
                            let selected = self.selected.as_ref() == Some(&entry.path);
                            let response = ui.selectable_label(selected, name);
                            if response.clicked() {
                                if entry.directory {
                                    navigate = Some(entry.path.clone());
                                } else {
                                    self.selected = Some(entry.path.clone());
                                    self.error = None;
                                }
                            }
                            if response.double_clicked() && !entry.directory {
                                action = Action::Open(entry.path.clone());
                            }
                        }
                    });
                if let Some(error) = &self.error {
                    ui.label(RichText::new(error).color(ERROR));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(label("Cancel", "İptal")).clicked() {
                        action = Action::Cancel;
                    }
                    let open = egui::Button::new(
                        RichText::new(label("Open book", "Kitabı aç")).color(CREAM),
                    )
                    .fill(Color32::from_rgb(110, 69, 31));
                    if ui.add_enabled(self.selected.is_some(), open).clicked() {
                        if let Some(path) = &self.selected {
                            action = Action::Open(path.clone());
                        }
                    }
                    ui.label(RichText::new("PDF · EPUB · TXT").color(AMBER));
                });
            });
        if response.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Action::Cancel;
        }
        if let Some(path) = navigate {
            self.navigate(path);
        }
        if go {
            return self.go();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_supported_extensions() {
        assert!(supported(Path::new("Story.PDF")));
        assert!(supported(Path::new("Story.epub")));
        assert!(!supported(Path::new("image.jpg")));
    }

    #[test]
    fn typed_book_path_opens() {
        let path =
            std::env::temp_dir().join(format!("wonderfolio-picker-{}.txt", std::process::id()));
        std::fs::write(&path, "Book").unwrap();
        let mut browser = FileBrowser::default();
        browser.address = path.display().to_string();
        assert!(matches!(browser.go(), Action::Open(p) if p == path));
        std::fs::remove_file(path).unwrap();
    }
}
