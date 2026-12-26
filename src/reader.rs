//! Extracted book text and the page reader.

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};

use eframe::egui::{
    self, Align, Align2, FontId, Frame, Key, Margin, Rect, RichText, Ui, UiBuilder, pos2, vec2,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::ai::{self, Connection};
use crate::reading_store::BookStore;
use crate::{AMBER, CREAM, DARK, ERROR, Lang, MUTED, book, text_button};

#[derive(Debug)]
pub struct BookText {
    pub pages: Vec<String>,
}

impl BookText {
    fn load(path: &Path) -> Result<Self, String> {
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let pages = match extension.as_str() {
            "pdf" => {
                let mut doc = lopdf::Document::load(path).map_err(|e| format!("PDF: {e}"))?;
                if doc.is_encrypted() {
                    doc.decrypt("").map_err(|_| "PASSWORD".to_owned())?;
                }
                let mut pages = Vec::new();
                for number in doc.get_pages().keys() {
                    let text = doc
                        .extract_text(&[*number])
                        .map_err(|e| format!("PDF page {number}: {e}"))?;
                    pages.push(text.trim().to_owned());
                }
                pages
            }
            "txt" => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("TXT: {e}"))?;
                text_pages(text.trim_start_matches('\u{feff}'))
            }
            "epub" => epub_pages(path)?,
            _ => return Err("Unsupported format".into()),
        };
        if pages.is_empty() {
            return Err("No pages found".into());
        }
        Ok(Self { pages })
    }
}

/// Extraction runs off the UI thread.
pub struct ReaderView {
    receiver: Option<Receiver<Result<BookText, String>>>,
    content: Option<BookText>,
    error: Option<String>,
    page: usize,
    store: Option<BookStore>,
    saved_page: Option<usize>,
    texture: Option<egui::TextureHandle>,
    texture_page: Option<usize>,
    generation: Option<(usize, Receiver<Result<(), String>>, std::time::Instant)>,
    generate_after_connect: bool,
    status: Option<String>,
    debug_open: bool,
    image_only: bool,
    translator: crate::deepl::Translator,
}

impl ReaderView {
    pub fn open(path: &Path, title: &str) -> Self {
        let store_result = BookStore::open(path, title);
        let (store, status) = match store_result {
            Ok(store) => (Some(store), None),
            Err(error) => (
                None,
                Some(format!("Couldn't save reading progress: {error}")),
            ),
        };
        let source = store
            .as_ref()
            .map(|s| s.source.clone())
            .unwrap_or_else(|| path.to_owned());
        let page = store.as_ref().map(BookStore::position).unwrap_or(0);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(BookText::load(&source));
        });
        Self {
            receiver: Some(receiver),
            content: None,
            error: None,
            page,
            store,
            saved_page: None,
            texture: None,
            texture_page: None,
            generation: None,
            generate_after_connect: false,
            status,
            debug_open: false,
            image_only: false,
            translator: Default::default(),
        }
    }

    fn generate(&mut self, connection: &Connection) {
        crate::diagnostics::event(&format!(
            "Generate requested: page={}, storage={}",
            self.page + 1,
            self.store.is_some()
        ));
        let Some(store) = &self.store else {
            crate::diagnostics::event("Image generation blocked: local storage unavailable");
            self.status = Some("Local storage is required to save images.".into());
            return;
        };
        let Some(content) = &self.content else {
            return;
        };
        let page = content.pages[self.page].clone();
        if page.trim().is_empty() {
            self.status = Some("This page has no text to illustrate.".into());
            return;
        }
        let destination = store.image_path(self.page);
        let book_title = store.title.clone();
        let config = connection.request();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            crate::diagnostics::event("Image worker started");
            let result = ai::generate(&config, &book_title, &page, &destination);
            match &result {
                Ok(()) => crate::diagnostics::event(&format!(
                    "Image saved in {:.1}s",
                    start.elapsed().as_secs_f64()
                )),
                Err(error) => crate::diagnostics::event(&format!(
                    "Image generation failed after {:.1}s: {error}",
                    start.elapsed().as_secs_f64()
                )),
            }
            let _ = sender.send(result);
        });
        self.generation = Some((self.page, receiver, std::time::Instant::now()));
        self.status = None;
    }

    fn update_image(&mut self, ui: &Ui) {
        if let Some((page, receiver, _)) = &self.generation {
            let page = *page;
            match receiver.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(()) => {
                            self.status = Some(format!("Image saved for page {}.", page + 1));
                            if self.page == page {
                                self.texture_page = None;
                            }
                        }
                        Err(error) => self.status = Some(error),
                    }
                    self.generation = None;
                }
                Err(mpsc::TryRecvError::Empty) => ui.ctx().request_repaint(),
                Err(mpsc::TryRecvError::Disconnected) => {
                    crate::diagnostics::event("Image worker disconnected unexpectedly");
                    self.status = Some("Image generation stopped. Check the debug log.".into());
                    self.generation = None;
                }
            }
        }
        if self.texture_page != Some(self.page) {
            self.texture = self.store.as_ref().and_then(|store| {
                let bytes = std::fs::read(store.image_path(self.page)).ok()?;
                let image = image::load_from_memory(&bytes).ok()?.into_rgba8();
                let size = [image.width() as usize, image.height() as usize];
                Some(ui.ctx().load_texture(
                    format!("page-background-{}", self.page),
                    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
                    egui::TextureOptions::LINEAR,
                ))
            });
            self.texture_page = Some(self.page);
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        screen: Rect,
        lang: Lang,
        title: &str,
        connection: &mut Connection,
    ) -> bool {
        if let Some(receiver) = &self.receiver {
            match receiver.try_recv() {
                Ok(Ok(content)) => {
                    self.page = self.page.min(content.pages.len() - 1);
                    self.content = Some(content);
                    self.receiver = None;
                }
                Ok(Err(error)) => {
                    self.error = Some(error);
                    self.receiver = None;
                }
                Err(mpsc::TryRecvError::Empty) => ui.ctx().request_repaint(),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = Some("Extraction stopped".into());
                    self.receiver = None;
                }
            }
        }
        self.update_image(ui);
        if let Some(result) = self.translator.poll(ui.ctx()) {
            self.status = Some(match result {
                Ok(()) => "DeepL translation ready.".into(),
                Err(error) => error,
            });
        }
        // Disable the entire reader UI while the worker owns a generation request.
        if self.generation.is_some() || self.translator.is_busy() {
            ui.disable();
        }
        if let Some(texture) = &self.texture {
            let size = texture.resolution_vec2();
            let scale = (screen.width() / size.x).max(screen.height() / size.y);
            let rect = Rect::from_center_size(screen.center(), size * scale);
            ui.painter_at(screen).image(
                texture.id(),
                rect,
                Rect::from_min_max(egui::Pos2::ZERO, pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            if !self.image_only {
                ui.painter_at(screen)
                    .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(55));
            }
        }
        if self.content.is_some() && self.saved_page != Some(self.page) {
            if let Some(store) = &self.store {
                if let Err(error) = store.save_position(self.page) {
                    self.status = Some(format!("Couldn't save reading progress: {error}"));
                }
            }
            self.saved_page = Some(self.page);
        }
        let tr = lang == Lang::Tr;
        let label = |en: &'static str, turkish: &'static str| if tr { turkish } else { en };
        if self.texture.is_none() {
            self.image_only = false;
        }
        if self.image_only {
            let mut show_reader = ui.input(|i| i.key_pressed(Key::Escape));
            egui::Area::new(egui::Id::unique("show_reader_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_TOP, vec2(-24.0, 24.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(DARK)
                        .corner_radius(12)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            if ui
                                .button(label("Show reader · Esc", "Okuyucuyu göster · Esc"))
                                .clicked()
                            {
                                show_reader = true;
                            }
                        });
                });
            if show_reader {
                self.image_only = false;
            }
            return false;
        }
        let header = Rect::from_min_max(
            screen.min + vec2(36.0, 24.0),
            pos2(screen.right() - 36.0, screen.top() + 65.0),
        );
        let mut back = false;
        ui.scope_builder(UiBuilder::new().max_rect(header), |ui| {
            ui.horizontal(|ui| {
                back = text_button(ui, label("← Library", "← Kütüphane"), AMBER).clicked();
                ui.add_space(16.0);
                ui.add(
                    egui::Label::new(RichText::new(title).font(book(23.0)).color(CREAM)).truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if self.texture.is_some()
                        && self.generation.is_none()
                        && text_button(ui, label("Show image", "Görseli göster"), AMBER).clicked()
                    {
                        self.image_only = true;
                    }
                    if self.content.is_some()
                        && text_button(ui, label("AI settings", "Yapay zekâ ayarları"), AMBER)
                            .clicked()
                    {
                        connection.prompt();
                    }
                    if text_button(ui, label("Debug log", "Hata günlüğü"), AMBER).clicked() {
                        self.debug_open = !self.debug_open;
                    }
                });
            });
        });
        let Some(content) = &self.content else {
            let message = match self.error.as_deref() {
                Some("PASSWORD") => label(
                    "This PDF requires a password. Open an unlocked copy.",
                    "Bu PDF şifre gerektiriyor. Şifresiz bir kopya açın.",
                )
                .to_owned(),
                Some(error) => format!(
                    "{} {error}",
                    label("Couldn't open this book.", "Kitap açılamadı.")
                ),
                None => label("Extracting book text…", "Kitap metni çıkarılıyor…").to_owned(),
            };
            ui.painter().text(
                screen.center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(18.0),
                if self.error.is_some() { ERROR } else { MUTED },
            );
            crate::diagnostics::ui(ui.ctx(), &mut self.debug_open, lang);
            return back;
        };
        let count = content.pages.len();
        let (previous, next) = if connection.prompt_open()
            || self.generation.is_some()
            || self.translator.is_open()
            || self.translator.is_busy()
        {
            (false, false)
        } else {
            ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                )
            })
        };
        if previous {
            self.page = self.page.saturating_sub(1);
        }
        if next {
            self.page = (self.page + 1).min(count - 1);
        }

        let width = (screen.width() - 80.0).min(800.0);
        let panel = Rect::from_min_max(
            pos2(screen.center().x - width / 2.0, screen.top() + 84.0),
            pos2(screen.center().x + width / 2.0, screen.bottom() - 78.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| {
            Frame::new().fill(if self.texture.is_some() { egui::Color32::from_rgba_unmultiplied(20, 13, 8, 205) } else { DARK }).corner_radius(16).inner_margin(Margin::same(24)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height((panel.height() - 48.0).max(20.0));
                egui::ScrollArea::vertical().id_salt(("book_page", self.page)).show(ui, |ui| {
                    ui.label(RichText::new(format!("{} {}", label("Page", "Sayfa"), self.page + 1)).size(14.0).color(AMBER));
                    if self.generation.is_some() {
                        ui.label(RichText::new(label("Generating image…", "Görsel oluşturuluyor…")).color(AMBER));
                    } else if self.translator.is_busy() {
                        ui.label(RichText::new(label("Translating with DeepL…", "DeepL ile çevriliyor…")).color(AMBER));
                    } else if let Some(status) = &self.status {
                        ui.label(RichText::new(status).color(AMBER));
                    }
                    ui.add_space(16.0);
                    let text = self.translator.displayed(self.page).unwrap_or(&content.pages[self.page]);
                    if text.trim().is_empty() {
                        ui.label(RichText::new(label("No selectable text on this page. Scanned pages need OCR.", "Bu sayfada seçilebilir metin yok. Taranmış sayfalar OCR gerektirir.")).color(MUTED));
                    } else {
                        ui.add(egui::Label::new(RichText::new(text).font(book(20.0)).color(CREAM)).wrap());
                    }
                });
            });
        });
        let footer = Rect::from_min_max(
            pos2(panel.left(), screen.bottom() - 60.0),
            pos2(panel.right(), screen.bottom() - 15.0),
        );
        let has_page_text = !content.pages[self.page].trim().is_empty();
        ui.scope_builder(UiBuilder::new().max_rect(footer), |ui| {
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.page > 0,
                        egui::Button::new(label("← Previous", "← Önceki")),
                    )
                    .clicked()
                {
                    self.page = self.page.saturating_sub(1);
                }
                ui.label(RichText::new(format!("{} / {count}", self.page + 1)).color(CREAM));
                if ui
                    .add_enabled(
                        self.page + 1 < count,
                        egui::Button::new(label("Next →", "Sonraki →")),
                    )
                    .clicked()
                {
                    self.page = (self.page + 1).min(count - 1);
                }
                if connection.connected() {
                    ui.label(RichText::new(connection.provider().name()).color(AMBER));
                    connection.model_ui(ui);
                }
                if ui
                    .add_enabled(
                        self.generation.is_none(),
                        egui::Button::new(label("Re-imagine", "Yeniden hayal et")),
                    )
                    .clicked()
                {
                    crate::diagnostics::event(&format!(
                        "Re-imagine clicked: page={}, key_present={}",
                        self.page + 1,
                        connection.connected()
                    ));
                    if self.store.is_none() || connection.connected() {
                        self.generate(connection);
                    } else {
                        self.generate_after_connect = true;
                        crate::diagnostics::event("Waiting for selected image provider connection");
                        connection.prompt();
                    }
                }
                if self.translator.displayed(self.page).is_some()
                    && ui.button(label("Original", "Orijinal")).clicked()
                {
                    self.translator.original(self.page);
                    self.status = None;
                }
                if ui
                    .add_enabled(
                        has_page_text,
                        egui::Button::new(label("Translate · DeepL", "Çevir · DeepL")),
                    )
                    .clicked()
                {
                    self.translator.open();
                }
            });
        });
        if self.translator.dialog(ui.ctx(), lang) {
            let cache = self
                .store
                .as_ref()
                .map(|s| s.translation_path(self.page, self.translator.language()));
            if let Some(content) = &self.content {
                self.translator
                    .start(self.page, content.pages[self.page].clone(), cache);
            }
            self.status = None;
        }
        let connected = connection.ui(ui.ctx(), lang);
        if connected {
            crate::diagnostics::event("Image provider selected for this session");
        }
        if connected && self.generate_after_connect && self.generation.is_none() {
            self.generate(connection);
        }
        if !connection.prompt_open() {
            self.generate_after_connect = false;
        }
        if let Some((_, _, started)) = &self.generation {
            // The modal consumes pointer input and deliberately has no dismiss action.
            egui::Modal::new(egui::Id::unique("image_generation_loading"))
                .backdrop_color(egui::Color32::from_black_alpha(185))
                .show(ui.ctx(), |ui| {
                    ui.set_width(360.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(12.0);
                        ui.add(egui::Spinner::new().size(42.0).color(AMBER));
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(label(
                                "Re-imagining this page",
                                "Bu sayfa yeniden hayal ediliyor",
                            ))
                            .font(book(22.0))
                            .color(CREAM),
                        );
                        ui.label(
                            RichText::new(label(
                                "Please wait while the image is generated and saved.",
                                "Görsel oluşturulup kaydedilirken lütfen bekleyin.",
                            ))
                            .color(MUTED),
                        );
                        let local_progress = crate::local_ai::progress();
                        if !local_progress.is_empty() {
                            ui.label(RichText::new(local_progress).color(AMBER));
                        }
                        ui.label(
                            RichText::new(format!("{:.0}s", started.elapsed().as_secs_f64()))
                                .color(AMBER),
                        );
                        ui.add_space(12.0);
                    });
                });
            ui.ctx().request_repaint();
            return false;
        }
        crate::diagnostics::ui(ui.ctx(), &mut self.debug_open, lang);
        back
    }
}

// Text files have no fixed pages. Split on form feeds and then into readable chunks.
fn text_pages(text: &str) -> Vec<String> {
    let mut pages = Vec::new();
    for section in text.split('\u{000c}') {
        let mut chunk = String::new();
        let mut chars = 0;
        for word in section.split_inclusive(char::is_whitespace) {
            let length = word.chars().count();
            if chars + length > 2400 && !chunk.trim().is_empty() {
                pages.push(chunk.trim().to_owned());
                chunk.clear();
                chars = 0;
            }
            chunk.push_str(word);
            chars += length;
        }
        pages.push(chunk.trim().to_owned());
    }
    pages
}

fn attribute(tag: &BytesStart<'_>, key: &str) -> Result<Option<String>, String> {
    for attr in tag.attributes() {
        let attr = attr.map_err(|e| e.to_string())?;
        if attr.key.as_ref() == key {
            return attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| Some(v.into_owned()))
                .map_err(|e| e.to_string());
        }
    }
    Ok(None)
}

fn zip_text<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<String, String> {
    let file = archive.by_name(name).map_err(|e| e.to_string())?;
    // Bound individual EPUB entries before decompression.
    if file.size() > 32 * 1024 * 1024 {
        return Err("EPUB entry is too large".into());
    }
    let mut text = String::new();
    file.take(32 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}

fn epub_pages(path: &Path) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let container = zip_text(&mut archive, "META-INF/container.xml")?;
    let mut xml = Reader::from_str(&container);
    let mut package = None;
    loop {
        match xml.read_event().map_err(|e| e.to_string())? {
            Event::Start(tag) | Event::Empty(tag) if tag.local_name().as_ref() == "rootfile" => {
                package = attribute(&tag, "full-path")?;
                break;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let package = package.ok_or("EPUB package missing")?;
    let opf = zip_text(&mut archive, &package)?;
    let mut xml = Reader::from_str(&opf);
    let mut manifest = HashMap::new();
    let mut spine = Vec::new();
    loop {
        match xml.read_event().map_err(|e| e.to_string())? {
            Event::Start(tag) | Event::Empty(tag) => match tag.local_name().as_ref() {
                "item" => {
                    if let (Some(id), Some(href)) =
                        (attribute(&tag, "id")?, attribute(&tag, "href")?)
                    {
                        manifest.insert(id, href);
                    }
                }
                "itemref" => {
                    if let Some(id) = attribute(&tag, "idref")? {
                        spine.push(id);
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    let base = Path::new(&package).parent().unwrap_or(Path::new(""));
    let mut pages = Vec::new();
    for id in spine {
        let href = manifest.get(&id).ok_or("EPUB spine item missing")?;
        let path = base.join(href.split('#').next().unwrap_or(""));
        let mut parts = Vec::new();
        for component in path.components() {
            match component {
                std::path::Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    parts.pop().ok_or("Invalid EPUB path")?;
                }
                _ => return Err("Invalid EPUB path".into()),
            }
        }
        let chapter = zip_text(&mut archive, &parts.join("/"))?;
        pages.push(xhtml_text(&chapter)?);
    }
    Ok(pages)
}

fn xhtml_text(source: &str) -> Result<String, String> {
    let mut xml = Reader::from_str(source);
    let mut text = String::new();
    let mut in_body = false;
    let mut hidden = 0usize;
    loop {
        match xml.read_event().map_err(|e| e.to_string())? {
            Event::Start(tag) => match tag.local_name().as_ref() {
                "body" => in_body = true,
                "script" | "style" => hidden += 1,
                _ => {}
            },
            Event::End(tag) => match tag.local_name().as_ref() {
                "body" => in_body = false,
                "script" | "style" => hidden = hidden.saturating_sub(1),
                "p" | "div" | "li" | "h1" | "h2" | "h3" | "blockquote"
                    if in_body && hidden == 0 =>
                {
                    text.push_str("\n\n")
                }
                _ => {}
            },
            Event::Empty(tag) if in_body && hidden == 0 && tag.local_name().as_ref() == "br" => {
                text.push('\n')
            }
            Event::Text(value) if in_body && hidden == 0 => {
                text.push_str(&value.xml_content(quick_xml::XmlVersion::Implicit1_0))
            }
            Event::GeneralRef(value) if in_body && hidden == 0 => {
                if let Some(ch) = value.resolve_char_ref().map_err(|e| e.to_string())? {
                    text.push(ch);
                } else {
                    let name = value.as_ref();
                    match name {
                        "nbsp" => text.push(' '),
                        _ => {
                            let entity = format!("&{name};");
                            let decoded =
                                quick_xml::escape::unescape(&entity).map_err(|e| e.to_string())?;
                            text.push_str(&decoded);
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{
        Document, Object, Stream,
        content::{Content, Operation},
        dictionary,
    };

    #[test]
    fn extracts_pdf_in_page_order_and_preserves_blank_pages() {
        let path =
            std::env::temp_dir().join(format!("wonderfolio-pages-{}.pdf", std::process::id()));
        let mut doc = Document::with_version("1.5");
        let tree = doc.new_object_id();
        let font = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let mut kids = Vec::new();
        for text in ["First page", "", "Third page"] {
            let content = if text.is_empty() {
                Content { operations: vec![] }
            } else {
                Content {
                    operations: vec![
                        Operation::new("BT", vec![]),
                        Operation::new("Tf", vec!["F1".into(), 12.into()]),
                        Operation::new("Tj", vec![Object::string_literal(text)]),
                        Operation::new("ET", vec![]),
                    ],
                }
            };
            let stream = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => tree, "Contents" => stream,
            });
            kids.push(page.into());
        }
        doc.objects.insert(
            tree,
            dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => 3,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            }
            .into(),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", catalog);
        doc.save(&path).unwrap();
        let book = BookText::load(&path).unwrap();
        assert_eq!(book.pages, ["First page", "", "Third page"]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_epub_spine_order_and_ignores_markup() {
        use std::io::Write;
        let path =
            std::env::temp_dir().join(format!("wonderfolio-spine-{}.epub", std::process::id()));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let files = [
            (
                "META-INF/container.xml",
                r#"<container><rootfiles><rootfile full-path="OEBPS/book.opf"/></rootfiles></container>"#,
            ),
            (
                "OEBPS/book.opf",
                r#"<package><manifest><item id="b" href="b.xhtml"/><item id="a" href="a.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#,
            ),
            (
                "OEBPS/a.xhtml",
                "<html><head><title>Hidden</title></head><body><p>Hello &amp; welcome</p></body></html>",
            ),
            (
                "OEBPS/b.xhtml",
                "<html><body><p>Second chapter</p></body></html>",
            ),
        ];
        for (name, text) in files {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        assert_eq!(
            BookText::load(&path).unwrap().pages,
            ["Hello & welcome", "Second chapter"]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn splits_text_on_form_feeds_and_word_boundaries() {
        assert_eq!(text_pages("one\u{000c}two"), ["one", "two"]);
        let pages = text_pages(&"word ".repeat(1000));
        assert!(pages.len() > 1);
        assert!(pages.iter().all(|p| p.len() <= 2400));
    }
}
