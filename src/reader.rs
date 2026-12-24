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
}

impl ReaderView {
    pub fn open(path: &Path) -> Self {
        let path = path.to_owned();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(BookText::load(&path));
        });
        Self {
            receiver: Some(receiver),
            content: None,
            error: None,
            page: 0,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, screen: Rect, lang: Lang, title: &str) -> bool {
        if let Some(receiver) = &self.receiver {
            match receiver.try_recv() {
                Ok(Ok(content)) => {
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
        let tr = lang == Lang::Tr;
        let label = |en: &'static str, turkish: &'static str| if tr { turkish } else { en };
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
            return back;
        };
        let count = content.pages.len();
        let (previous, next) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
            )
        });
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
            Frame::new().fill(DARK).corner_radius(16).inner_margin(Margin::same(24)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height((panel.height() - 48.0).max(20.0));
                egui::ScrollArea::vertical().id_salt(("book_page", self.page)).show(ui, |ui| {
                    ui.label(RichText::new(format!("{} {}", label("Page", "Sayfa"), self.page + 1)).size(14.0).color(AMBER));
                    ui.add_space(16.0);
                    let text = &content.pages[self.page];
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
            });
        });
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
