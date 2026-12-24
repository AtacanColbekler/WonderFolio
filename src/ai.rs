//! OpenAI Image API connection and generation.

use std::path::Path;

use base64::Engine;
use eframe::egui;
use serde_json::{Value, json};

use crate::{CREAM, Lang, MUTED, diagnostics};

pub struct Connection {
    key: String,
    input: String,
    show_prompt: bool,
}

impl Default for Connection {
    fn default() -> Self {
        Self {
            key: std::env::var("OPENAI_API_KEY")
                .unwrap_or_default()
                .trim()
                .to_owned(),
            input: String::new(),
            show_prompt: false,
        }
    }
}

impl Connection {
    pub fn connected(&self) -> bool {
        !self.key.is_empty()
    }
    pub fn key(&self) -> String {
        self.key.clone()
    }
    pub fn prompt_open(&self) -> bool {
        self.show_prompt
    }
    pub fn prompt(&mut self) {
        if !self.show_prompt {
            diagnostics::event("OpenAI connection dialog opened");
        }
        self.show_prompt = true;
    }

    pub fn ui(&mut self, ctx: &egui::Context, lang: Lang) -> bool {
        if !self.show_prompt {
            return false;
        }
        let label = |en: &'static str, tr: &'static str| if lang == Lang::Tr { tr } else { en };
        let mut connected = false;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("openai_connection")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.heading(label("Connect OpenAI", "OpenAI bağlantısı"));
            ui.label(egui::RichText::new(label(
                "Use an OpenAI API key to generate page illustrations. ChatGPT subscriptions and API billing are separate.",
                "Sayfa görselleri için OpenAI API anahtarı kullanın. ChatGPT aboneliği ve API ücretlendirmesi ayrıdır."
            )).color(CREAM));
            ui.label(label("Re-imagine sends the full page text to OpenAI and may incur API charges.",
                "Yeniden hayal et, sayfanın tüm metnini OpenAI'a gönderir ve API ücreti doğurabilir."));
            ui.hyperlink_to(label("Create an API key ↗", "API anahtarı oluştur ↗"), "https://platform.openai.com/api-keys");
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.input).password(true).hint_text("OpenAI API key"));
            ui.label(egui::RichText::new(label("Kept in memory for this session only.", "Yalnızca bu oturum boyunca bellekte tutulur.")).color(MUTED));
            ui.horizontal(|ui| {
                if ui.button(label("Cancel", "İptal")).clicked() { close = true; }
                if ui.add_enabled(!self.input.trim().is_empty(), egui::Button::new(label("Connect", "Bağlan"))).clicked() {
                    self.key = self.input.trim().to_owned();
                    self.input.clear();
                    connected = true;
                    close = true;
                }
                if self.connected() && ui.button(label("Disconnect", "Bağlantıyı kes")).clicked() {
                    self.key.clear();
                    self.input.clear();
                    close = true;
                }
            });
        });
        if response.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if close {
            diagnostics::event(if connected {
                "OpenAI connection dialog completed"
            } else {
                "OpenAI connection dialog closed"
            });
            self.show_prompt = false;
            self.input.clear();
        }
        connected
    }
}

/// Generate and persist one page image. Called on a worker thread after a user click.
pub fn generate(key: &str, page: &str, destination: &Path) -> Result<(), String> {
    let prompt = format!(
        "Create a cinematic, landscape-format illustration for the following book page. Depict the scene described, with no lettering or captions. Compose for use as a full-screen reading background.\n\n{page}"
    );
    if prompt.chars().count() > 32000 {
        return Err("Page exceeds the image API prompt limit.".into());
    }
    let body =
        json!({"model": "gpt-image-2.6-flare", "prompt": prompt, "size": "1536x1024", "n": 1});
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    diagnostics::event(&format!(
        "Sending image request: model=gpt-image-2.6-flare, page_chars={}",
        page.chars().count()
    ));
    let mut response = agent
        .post("https://api.openai.com/v1/images/generations")
        .header("Authorization", &format!("Bearer {key}"))
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|e| format!("OpenAI transport failed: {e}"))?;
    let status = response.status().as_u16();
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(safe_label)
        .unwrap_or_else(|| "unavailable".into());
    diagnostics::event(&format!(
        "OpenAI response: HTTP {status}, request_id={request_id}"
    ));
    if !(200..300).contains(&status) {
        let body = response
            .body_mut()
            .with_config()
            .limit(65536)
            .read_to_string()
            .unwrap_or_default();
        let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let code = value["error"]["code"]
            .as_str()
            .map(safe_label)
            .unwrap_or_else(|| "unknown".into());
        let advice = match status {
            401 => "Check the API key in OpenAI settings.",
            403 => "Check project access to the image model.",
            429 => "Check API billing, quota, or rate limits.",
            _ => "Check the request ID in the debug log.",
        };
        return Err(format!("OpenAI HTTP {status} ({code}). {advice}"));
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Reading image response failed: {e}"))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid image response JSON: {e}"))?;
    let encoded = value["data"][0]["b64_json"]
        .as_str()
        .ok_or("OpenAI returned no image")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|e| format!("Image base64 decode failed: {e}"))?;
    diagnostics::event(&format!("Image response decoded: {} bytes", bytes.len()));
    let image = image::load_from_memory(&bytes).map_err(|e| format!("Invalid image data: {e}"))?;
    let temp = destination.with_extension("tmp");
    image
        .save_with_format(&temp, image::ImageFormat::Png)
        .map_err(|e| format!("Saving PNG failed: {e}"))?;
    std::fs::rename(temp, destination).map_err(|e| format!("Moving PNG into place failed: {e}"))
}

fn safe_label(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect()
}
