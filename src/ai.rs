//! Image provider connections and generation.

use std::path::Path;

use base64::Engine;
use eframe::egui;
use serde_json::{Value, json};

use crate::{CREAM, Lang, MUTED, diagnostics};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
    Gemini,
    Local,
    Meta,
}

impl Provider {
    fn index(self) -> usize {
        match self {
            Self::OpenAi => 0,
            Self::Gemini => 1,
            Self::Local => 2,
            Self::Meta => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Gemini => "Gemini",
            Self::Local => "Local AI",
            Self::Meta => "Meta Muse",
        }
    }

    fn models(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::OpenAi => &[
                ("GPT Image 2.6 Flare", "gpt-image-2.6-flare"),
                ("GPT Image 2.6 Sunburst", "gpt-image-2.6-sunburst"),
            ],
            Self::Gemini => &[
                ("Nano Banana 3", "gemini-nano-banana-3"),
                ("Nano Banana 2.1", "gemini-nano-banana-2.1"),
                ("Nano Banana 2 Lite", "gemini-3.1-flash-lite-image"),
            ],
            Self::Local => &[
                ("SD Turbo Q4 · scene AI · CPU", "cpu"),
                ("SD Turbo Q4 · scene AI · GPU auto", "auto"),
                ("FLUX.3 Klein Q4 · scene AI · CPU", "flux3-cpu"),
                ("FLUX.3 Klein Q4 · scene AI · GPU auto", "flux3-auto"),
            ],
            Self::Meta => &[
                ("Muse Image 2", "muse-image-2.0"),
                ("Muse Image 1", "muse-image-1.0"),
            ],
        }
    }
}

pub struct RequestConfig {
    pub provider: Provider,
    pub model: &'static str,
    key: String,
}

pub struct Connection {
    provider: Provider,
    keys: [String; 4],
    models: [usize; 4],
    input: String,
    show_prompt: bool,
    flux_approved: bool,
}

impl Default for Connection {
    fn default() -> Self {
        let env_key = |name| std::env::var(name).unwrap_or_default().trim().to_owned();
        let keys = [
            env_key("OPENAI_API_KEY"),
            env_key("GEMINI_API_KEY"),
            String::new(),
            env_key("META_MODEL_API_KEY"),
        ];
        let provider = if keys[0].is_empty() && !keys[1].is_empty() {
            Provider::Gemini
        } else {
            Provider::OpenAi
        };
        Self {
            provider,
            keys,
            models: [0, 0, 0, 0],
            input: String::new(),
            show_prompt: false,
            flux_approved: false,
        }
    }
}

impl Connection {
    pub fn connected(&self) -> bool {
        !self.keys[self.provider.index()].is_empty()
            && (!self.flux_selected() || self.flux_approved)
    }
    fn flux_selected(&self) -> bool {
        self.provider == Provider::Local && self.models[2] >= 2
    }
    pub fn provider(&self) -> Provider {
        self.provider
    }
    pub fn request(&self) -> RequestConfig {
        let index = self.provider.index();
        RequestConfig {
            provider: self.provider,
            model: self.provider.models()[self.models[index]].1,
            key: self.keys[index].clone(),
        }
    }
    pub fn prompt_open(&self) -> bool {
        self.show_prompt
    }
    pub fn prompt(&mut self) {
        if !self.show_prompt {
            diagnostics::event("AI connection dialog opened");
        }
        self.show_prompt = true;
    }

    pub fn model_ui(&mut self, ui: &mut egui::Ui) {
        let index = self.provider.index();
        let models = self.provider.models();
        egui::ComboBox::from_id_salt(("image_model", index))
            .selected_text(models[self.models[index]].0)
            .show_ui(ui, |ui| {
                for (i, (name, _)) in models.iter().enumerate() {
                    ui.selectable_value(&mut self.models[index], i, *name);
                }
            });
    }

    pub fn ui(&mut self, ctx: &egui::Context, lang: Lang) -> bool {
        if !self.show_prompt {
            return false;
        }
        let label = |en: &'static str, tr: &'static str| if lang == Lang::Tr { tr } else { en };
        let mut ready = false;
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("ai_connection")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(label("AI connections", "Yapay zekâ bağlantıları"));
            ui.label(egui::RichText::new(label(
                "Choose a cloud provider or generate images locally. Cloud API billing is separate from chat subscriptions.",
                "Bir bulut sağlayıcısı seçin veya görselleri yerelde oluşturun. Bulut API ücretleri sohbet aboneliklerinden ayrıdır."
            )).color(CREAM));
            ui.horizontal(|ui| {
                ui.label(label("Provider", "Sağlayıcı"));
                let previous = self.provider;
                egui::ComboBox::from_id_salt("ai_provider")
                    .selected_text(self.provider.name()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.provider, Provider::OpenAi, "OpenAI");
                        ui.selectable_value(&mut self.provider, Provider::Gemini, "Gemini");
                        ui.selectable_value(&mut self.provider, Provider::Meta, "Meta Muse");
                        ui.selectable_value(&mut self.provider, Provider::Local, "Local AI");
                    });
                if previous != self.provider { self.input.clear(); }
            });
            ui.horizontal(|ui| {
                ui.label(label("Image model", "Görsel modeli"));
                self.model_ui(ui);
            });
            if self.provider == Provider::Local {
                ui.label(label(
                    "Runs llama.cpp and stable-diffusion.cpp locally. The native runtimes, scene model and selected image model download on first use. No Ollama is required.",
                    "llama.cpp ve stable-diffusion.cpp yerelde çalışır. Yerel çalışma zamanları, sahne modeli ve seçilen görsel modeli ilk kullanımda indirilir. Ollama gerekmez."
                ));
                if !self.flux_selected() {
                    ui.hyperlink_to(label("SD Turbo model license and details ↗", "SD Turbo lisansı ve ayrıntıları ↗"),
                        "https://huggingface.co/samoudi/sd-turbo-gguf");
                }
                if self.flux_selected() {
                    ui.label(label(
                        "FLUX.3 downloads about 6.35 GB of additional weights. Review the FLUX Kommunity License and your eligibility before using it.",
                        "FLUX.3 yaklaşık 6,35 GB ek model indirir. Kullanmadan önce FLUX Kommunity lisansını ve uygunluğunuzu inceleyin."
                    ));
                    ui.hyperlink_to(label("FLUX Kommunity License ↗", "FLUX Kommunity lisansı ↗"),
                        "https://huggingface.co/black-forest-labs/flux-3-image-klein/blob/main/LICENSE.md");
                    ui.checkbox(&mut self.flux_approved, label(
                        "I have reviewed the license and want to use FLUX.3",
                        "Lisansı inceledim ve FLUX.3 kullanmak istiyorum"
                    ));
                }
            } else {
            ui.label(label("Re-imagine sends the full page text and book title to the selected provider. API charges may apply.",
                "Yeniden hayal et, tüm sayfa metnini ve kitap adını seçilen sağlayıcıya gönderir. API ücreti doğabilir."));
            let url = match self.provider {
                Provider::OpenAi => "https://platform.openai.com/api-keys",
                Provider::Gemini => "https://aistudio.google.com/apikey",
                Provider::Meta => "https://dev.meta.ai/",
                Provider::Local => unreachable!(),
            };
            ui.hyperlink_to(label("Create an API key ↗", "API anahtarı oluştur ↗"), url);
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut self.input).password(true)
                .hint_text(format!("{} API key", self.provider.name())));
            ui.label(egui::RichText::new(if self.connected() {
                label("Key available for this session.", "Bu oturum için anahtar mevcut.")
            } else {
                label("Entered keys are kept in memory for this session.", "Girilen anahtarlar bu oturum boyunca bellekte tutulur.")
            }).color(MUTED));
            }
            ui.horizontal(|ui| {
                if ui.button(label("Cancel", "İptal")).clicked() { close = true; }
                let can_connect = if self.provider == Provider::Local {
                    !self.flux_selected() || self.flux_approved
                } else { self.connected() || !self.input.trim().is_empty() };
                if ui.add_enabled(can_connect,
                    egui::Button::new(label("Connect / Done", "Bağlan / Bitti"))).clicked()
                {
                    if self.provider == Provider::Local {
                        self.keys[2] = "approved".into();
                    } else if !self.input.trim().is_empty() {
                        self.keys[self.provider.index()] = self.input.trim().to_owned();
                    }
                    ready = true;
                    close = true;
                }
                if self.connected() && ui.button(label("Disconnect", "Bağlantıyı kes")).clicked() {
                    self.keys[self.provider.index()].clear();
                    close = true;
                }
            });
        });
        if response.backdrop_response.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if close {
            diagnostics::event(if ready {
                "AI connection selected"
            } else {
                "AI connection dialog closed"
            });
            self.show_prompt = false;
            self.input.clear();
        }
        ready
    }
}

/// Generate and persist one page image on a worker thread.
pub fn generate(
    config: &RequestConfig,
    book_title: &str,
    page: &str,
    destination: &Path,
) -> Result<(), String> {
    let prompt = format!(
        "Create a cinematic, landscape-format illustration for the following book page. Depict the scene described, with no lettering or captions. Compose for use as a full-screen reading background.\n\nBook title: {book_title}\n\nPage text:\n{page}"
    );
    if config.provider == Provider::Local {
        if config.key.is_empty() {
            return Err("Enable Local AI in AI connections first.".into());
        }
        return crate::local_ai::generate(book_title, page, config.model, destination);
    }
    if config.provider == Provider::OpenAi && prompt.chars().count() > 32000 {
        return Err("Page exceeds the OpenAI image API prompt limit.".into());
    }
    if config.key.is_empty() {
        return Err("No API key configured for the selected provider.".into());
    }
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(300)))
            .build(),
    );
    diagnostics::event(&format!(
        "Sending image request: provider={}, model={}, page_chars={}",
        config.provider.name(),
        config.model,
        page.chars().count()
    ));
    let mut response = match config.provider {
        Provider::OpenAi => agent.post("https://api.openai.com/v1/images/generations")
            .header("Authorization", &format!("Bearer {}", config.key))
            .header("Content-Type", "application/json")
            .send(json!({"model": config.model, "prompt": prompt, "size": "1536x1024", "n": 1}).to_string()),
        Provider::Gemini => agent.post("https://generativelanguage.googleapis.com/v1beta/interactions")
            .header("x-goog-api-key", &config.key)
            .header("Api-Revision", "2026-05-20")
            .header("Content-Type", "application/json")
            .send(json!({
                "model": config.model,
                "input": [{"type": "text", "text": prompt}],
                "response_format": {"type": "image", "mime_type": "image/png", "aspect_ratio": "16:9", "image_size": "1K"}
            }).to_string()),
        Provider::Meta => agent.post("https://api.meta.ai/v1/images/generations")
            .header("Authorization", &format!("Bearer {}", config.key))
            .header("Content-Type", "application/json")
            .send(json!({
                "model": config.model, "prompt": prompt, "size": "1280x720",
                "n": 1, "output_format": "png", "response_format": "b64_json"
            }).to_string()),
        Provider::Local => unreachable!(),
    }.map_err(|e| format!("{} transport failed: {e}", config.provider.name()))?;
    let status = response.status().as_u16();
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(safe_label)
        .unwrap_or_else(|| "unavailable".into());
    diagnostics::event(&format!(
        "{} response: HTTP {status}, request_id={request_id}",
        config.provider.name()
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
            .or_else(|| value["error"]["status"].as_str())
            .map(safe_label)
            .unwrap_or_else(|| "unknown".into());
        let advice = match status {
            401 | 400 if config.provider == Provider::Gemini => {
                "Check the API key and model settings."
            }
            401 => "Check the API key in AI settings.",
            403 => "Check project access to the image model.",
            429 => "Check API billing, quota, or rate limits.",
            _ => "Check the debug log and provider settings.",
        };
        return Err(format!(
            "{} HTTP {status} ({code}). {advice}",
            config.provider.name()
        ));
    }
    let text = response
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Reading image response failed: {e}"))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|e| format!("Invalid image response JSON: {e}"))?;
    let encoded = match config.provider {
        Provider::OpenAi => value["data"][0]["b64_json"].as_str(),
        Provider::Gemini => gemini_image(&value),
        Provider::Meta => value["data"][0]["b64_json"].as_str(),
        Provider::Local => unreachable!(),
    }
    .ok_or("Provider returned no image. Check model availability and the debug log.")?;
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

fn gemini_image(value: &Value) -> Option<&str> {
    value["steps"]
        .as_array()
        .and_then(|steps| {
            steps
                .iter()
                .rev()
                .filter(|step| step["type"] == "model_output")
                .filter_map(|step| step["content"].as_array())
                .flatten()
                .rev()
                .find(|block| block["type"] == "image" && block["data"].is_string())
                .and_then(|block| block["data"].as_str())
        })
        .or_else(|| value["output_image"]["data"].as_str())
}

fn safe_label(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_last_gemini_image() {
        let response = json!({"steps": [{"type": "model_output", "content": [
            {"type": "text", "text": "done"}, {"type": "image", "data": "YWJj"}
        ]}]});
        assert_eq!(gemini_image(&response), Some("YWJj"));
    }
}
