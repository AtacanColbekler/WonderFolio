//! Optional per-page DeepL translation. Keys stay in memory for this reader.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use eframe::egui;
use serde_json::{Value, json};

use crate::{Lang, MUTED};

const LANGUAGES: &[(&str, &str)] = &[
    ("TR", "Turkish"),
    ("EN-US", "English (US)"),
    ("EN-GB", "English (UK)"),
    ("DE", "German"),
    ("FR", "French"),
    ("ES", "Spanish"),
    ("IT", "Italian"),
    ("PT-PT", "Portuguese"),
    ("PT-BR", "Portuguese (Brazil)"),
    ("NL", "Dutch"),
    ("RU", "Russian"),
    ("JA", "Japanese"),
    ("ZH", "Chinese (simplified)"),
    ("KO", "Korean"),
    ("PL", "Polish"),
    ("UK", "Ukrainian"),
    ("AR", "Arabic"),
];

pub struct Translator {
    key: String,
    language: usize,
    dialog: bool,
    pending: Option<(usize, String, Receiver<Result<String, String>>)>,
    active: HashMap<usize, (String, String)>,
}

impl Default for Translator {
    fn default() -> Self {
        Self {
            key: String::new(),
            language: 0,
            dialog: false,
            pending: None,
            active: HashMap::new(),
        }
    }
}

impl Translator {
    pub fn open(&mut self) {
        self.dialog = true;
    }
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn is_open(&self) -> bool {
        self.dialog
    }
    pub fn language(&self) -> &'static str {
        LANGUAGES[self.language].0
    }
    pub fn displayed(&self, page: usize) -> Option<&str> {
        self.active.get(&page).map(|(_, text)| text.as_str())
    }
    pub fn original(&mut self, page: usize) {
        self.active.remove(&page);
    }

    pub fn dialog(&mut self, ctx: &egui::Context, lang: Lang) -> bool {
        if !self.dialog {
            return false;
        }
        let tr = lang == Lang::Tr;
        let label = |en: &'static str, turkish: &'static str| if tr { turkish } else { en };
        let mut submit = false;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("deepl_dialog")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(label("Translate page with DeepL", "DeepL ile sayfayı çevir"));
            ui.label(label("The current page is sent to DeepL. API usage limits and charges may apply.",
                "Geçerli sayfa DeepL'e gönderilir. API kullanım sınırları ve ücretler geçerli olabilir."));
            ui.add_space(8.0);
            ui.hyperlink_to(label("Get a DeepL API key ↗", "DeepL API anahtarı al ↗"), "https://www.deepl.com/pro-api");
            ui.label(label("DeepL API key (this session only)", "DeepL API anahtarı (yalnızca bu oturum)"));
            ui.add(egui::TextEdit::singleline(&mut self.key).password(true));
            ui.label(label("Translate into", "Hedef dil"));
            egui::ComboBox::from_id_salt("deepl_language")
                .selected_text(LANGUAGES[self.language].1)
                .show_ui(ui, |ui| {
                    for (i, (_, name)) in LANGUAGES.iter().enumerate() {
                        ui.selectable_value(&mut self.language, i, *name);
                    }
                });
            ui.label(egui::RichText::new(label("Free keys ending in :fx are detected automatically.",
                ":fx ile biten ücretsiz anahtarlar otomatik tanınır.")).color(MUTED));
            ui.horizontal(|ui| {
                if ui.button(label("Cancel", "İptal")).clicked() { close = true; }
                if ui.add_enabled(!self.key.trim().is_empty(), egui::Button::new(label("Translate", "Çevir"))).clicked() {
                    submit = true;
                }
            });
        });
        if response.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if close || submit {
            self.dialog = false;
        }
        submit
    }

    pub fn start(&mut self, page: usize, text: String, cache: Option<PathBuf>) {
        if self.pending.is_some() || text.trim().is_empty() {
            return;
        }
        let (code, _) = LANGUAGES[self.language];
        let code = code.to_owned();
        let key = self.key.trim().to_owned();
        let (tx, rx) = mpsc::channel();
        let worker_code = code.clone();
        std::thread::spawn(move || {
            let result = (|| {
                if let Some(path) = &cache {
                    if let Ok(saved) = std::fs::read_to_string(path) {
                        if !saved.trim().is_empty() {
                            return Ok(saved);
                        }
                    }
                }
                let translated = request(&key, &worker_code, &text)?;
                if let Some(path) = cache {
                    let _ = std::fs::write(path, &translated);
                }
                Ok(translated)
            })();
            let _ = tx.send(result);
        });
        self.pending = Some((page, code, rx));
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> Option<Result<(), String>> {
        let (page, code, rx) = self.pending.as_ref()?;
        match rx.try_recv() {
            Ok(result) => {
                let page = *page;
                let code = code.clone();
                self.pending = None;
                Some(result.map(|text| {
                    self.active.insert(page, (code, text));
                }))
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint();
                None
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                Some(Err("Translation worker stopped.".into()))
            }
        }
    }
}

fn request(key: &str, target: &str, text: &str) -> Result<String, String> {
    let url = if key.ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    };
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .build(),
    );
    let mut response = agent
        .post(url)
        .header("Authorization", &format!("DeepL-Auth-Key {key}"))
        .header("Content-Type", "application/json")
        .send(json!({"text": [text], "target_lang": target}).to_string())
        .map_err(|_| "Could not connect to DeepL. Check your connection.".to_owned())?;
    let status = response.status().as_u16();
    if status != 200 {
        let advice = match status {
            403 => "Check the API key and whether it is a Free or Pro key.",
            456 => "DeepL character quota exceeded.",
            429 => "Too many requests. Try again later.",
            413 => "This page exceeds the DeepL request size limit.",
            _ => "Check the API key and target language.",
        };
        return Err(format!("DeepL HTTP {status}. {advice}"));
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| "Could not read DeepL response.".to_owned())?;
    let value: Value =
        serde_json::from_str(&body).map_err(|_| "Invalid DeepL response.".to_owned())?;
    value["translations"][0]["text"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "DeepL returned no translation.".into())
}
