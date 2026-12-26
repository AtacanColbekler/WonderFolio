//! Local diagnostics for the reader and image generation.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui;

use crate::{Lang, reading_store};

static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub fn path() -> Result<PathBuf, String> {
    Ok(reading_store::data_root()?.join("reader.log"))
}

/// Log stages and extracted scene descriptions. Never pass API keys or raw book text.
pub fn event(message: &str) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let line = format!("[unix {seconds}] {message}\n");
    eprint!("{line}");
    let _guard = LOG_LOCK.get_or_init(|| Mutex::new(())).lock().ok();
    let result = (|| -> Result<(), String> {
        let path = path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        file.write_all(line.as_bytes()).map_err(|e| e.to_string())
    })();
    if let Err(error) = result {
        eprintln!("Could not write reader log: {error}");
    }
}

fn tail() -> String {
    let result = (|| -> Result<String, String> {
        let mut file = std::fs::File::open(path()?).map_err(|e| e.to_string())?;
        let length = file.metadata().map_err(|e| e.to_string())?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(16384)))
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    })();
    result.unwrap_or_else(|e| format!("Log unavailable: {e}"))
}

pub fn ui(ctx: &egui::Context, open: &mut bool, lang: Lang) {
    if !*open {
        return;
    }
    let label = |en: &'static str, tr: &'static str| if lang == Lang::Tr { tr } else { en };
    let location = path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|e| e);
    let mut contents = tail();
    egui::Window::new(label("Reader debug log", "Okuyucu hata günlüğü"))
        .open(open)
        .default_width(620.0)
        .show(ctx, |ui| {
            ui.label(&location);
            ui.horizontal(|ui| {
                if ui
                    .button(label("Copy log path", "Günlük yolunu kopyala"))
                    .clicked()
                {
                    ctx.copy_text(location.clone());
                }
                if ui
                    .button(label("Copy recent log", "Son kayıtları kopyala"))
                    .clicked()
                {
                    ctx.copy_text(contents.clone());
                }
            });
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut contents)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
        });
}
