//! The page shown after sign-in: choose or drop a book.

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};

use crate::ai::Connection;
use crate::file_browser::{Action, FileBrowser};
use crate::reader::ReaderView;
use crate::reading_store::{BookStore, CachedBook};
use crate::{AMBER, APP_NAME, CREAM, ERROR, Lang, MUTED, book, primary_button, text_button};

const EXTENSIONS: [&str; 3] = ["epub", "pdf", "txt"];

struct Texts {
    sign_out: &'static str,
    title: &'static str,
    subtitle: &'static str,
    drop_here: &'static str,
    release: &'static str,
    or_click: &'static str,
    formats: &'static str,
    remove: &'static str,
    shelf: &'static str,
    no_books: &'static str,
    read: &'static str,
    bad_type: &'static str,
    unreadable: &'static str,
    empty: &'static str,
}

const TR: Texts = Texts {
    sign_out: "Çıkış yap",
    title: "Kitabınızı yükleyin",
    subtitle: "Hikâyenizdeki sahneler görsellere dönüşsün.",
    drop_here: "Kitabınızı buraya sürükleyin",
    release: "Yüklemek için bırakın",
    or_click: "veya dosya seçmek için tıklayın",
    formats: "EPUB, PDF veya TXT",
    remove: "Kaldır",
    shelf: "Kitaplığım",
    no_books: "Henüz kayıtlı kitap yok.",
    read: "Oku",
    bad_type: "Bu dosya türü desteklenmiyor. EPUB, PDF veya TXT seçin.",
    unreadable: "Dosya okunamadı.",
    empty: "Dosya boş.",
};

const EN: Texts = Texts {
    sign_out: "Sign out",
    title: "Upload your book",
    subtitle: "Turn the scenes in your story into images.",
    drop_here: "Drag your book here",
    release: "Release to upload",
    or_click: "or click to choose a file",
    formats: "EPUB, PDF or TXT",
    remove: "Remove",
    shelf: "My books",
    no_books: "No saved books yet.",
    read: "Read",
    bad_type: "This file type isn't supported. Choose EPUB, PDF or TXT.",
    unreadable: "The file couldn't be read.",
    empty: "The file is empty.",
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum FileError {
    BadType,
    Unreadable,
    Empty,
}

/// The chosen file. Pass `path` to your image pipeline.
#[derive(Debug)]
pub struct Book {
    pub path: PathBuf,
    name: String,
}

impl Book {
    fn open(path: &Path) -> Result<Self, FileError> {
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|e| EXTENSIONS.contains(&e.as_str()))
            .ok_or(FileError::BadType)?;
        let meta = std::fs::metadata(path).map_err(|_| FileError::Unreadable)?;
        if !meta.is_file() {
            return Err(FileError::Unreadable);
        }
        if meta.len() == 0 {
            return Err(FileError::Empty);
        }
        Ok(Self {
            path: path.to_owned(),
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        })
    }
}

#[derive(Default)]
pub struct Library {
    selected: Option<Book>,
    error: Option<FileError>,
    reader: Option<ReaderView>,
    browser: Option<FileBrowser>,
    connection: Connection,
    cached: Option<Vec<CachedBook>>,
    cache_error: Option<String>,
}

impl Library {
    /// Resume the last locally saved book after sign-in.
    pub fn restore() -> Self {
        let mut library = Self::default();
        if let Some((path, title)) = BookStore::last_book() {
            if let Ok(mut chosen) = Book::open(&path) {
                chosen.name = title;
                library.reader = Some(ReaderView::open(&chosen.path, &chosen.name));
                library.selected = Some(chosen);
            }
        }
        library
    }

    /// Draws the page. Returns `true` when the user signs out.
    pub fn ui(&mut self, ui: &mut Ui, screen: Rect, lang: &mut Lang) -> bool {
        if let Some(reader) = &mut self.reader {
            let title = self
                .selected
                .as_ref()
                .map(|b| b.name.as_str())
                .unwrap_or("");
            if reader.ui(ui, screen, *lang, title, &mut self.connection) {
                self.reader = None;
            }
            return false;
        }
        let t = match lang {
            Lang::Tr => &TR,
            Lang::En => &EN,
        };
        let mut sign_out = false;

        let dropped = ui.input(|i| {
            i.raw
                .dropped_files
                .first()
                .map(|file| file.path().to_owned())
        });
        if let Some(path) = dropped {
            self.select(&path);
        }

        // Header
        ui.painter().text(
            screen.min + vec2(36.0, 26.0),
            Align2::LEFT_TOP,
            APP_NAME,
            book(30.0),
            CREAM,
        );
        let area = Rect::from_min_max(
            pos2(screen.right() - 320.0, screen.top() + 30.0),
            pos2(screen.right() - 30.0, screen.top() + 56.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                sign_out = text_button(ui, t.sign_out, CREAM).clicked();
                ui.add_space(16.0);
                for (option, code) in [(Lang::En, "EN"), (Lang::Tr, "TR")] {
                    let color = if *lang == option { AMBER } else { MUTED };
                    if text_button(ui, code, color).clicked() {
                        *lang = option;
                    }
                }
            });
        });

        // Upload section
        let width = (screen.width() - 72.0).min(640.0);
        let column = Rect::from_min_max(
            pos2(screen.center().x - width / 2.0, screen.top() + 100.0),
            pos2(screen.center().x + width / 2.0, screen.bottom() - 20.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t.title).font(book(32.0)).color(CREAM));
                ui.label(RichText::new(t.subtitle).color(MUTED));
                ui.add_space(18.0);

                if drop_zone(ui, t).clicked() {
                    self.browser = Some(FileBrowser::default());
                }

                if let Some(error) = self.error {
                    let message = match error {
                        FileError::BadType => t.bad_type,
                        FileError::Unreadable => t.unreadable,
                        FileError::Empty => t.empty,
                    };
                    ui.add_space(8.0);
                    ui.label(RichText::new(message).color(ERROR));
                }

                ui.add_space(12.0);
                self.shelf(ui, t, (screen.height() - 430.0).max(110.0));
            });
        });

        if let Some(browser) = &mut self.browser {
            match browser.ui(ui.ctx(), *lang) {
                Action::Continue => {}
                Action::Cancel => self.browser = None,
                Action::Open(path) => {
                    self.browser = None;
                    self.select(&path);
                }
            }
        }
        sign_out
    }

    /// Copy an imported book into application storage before opening it.
    fn select(&mut self, path: &Path) {
        match Book::open(path) {
            Ok(chosen) => match BookStore::open(&chosen.path, &chosen.name) {
                Ok(store) => {
                    self.cached = None;
                    self.cache_error = None;
                    self.open_cached(&store.source, &store.title);
                    self.error = None;
                }
                Err(error) => self.cache_error = Some(error),
            },
            Err(error) => self.error = Some(error),
        }
    }

    fn open_cached(&mut self, path: &Path, title: &str) {
        match Book::open(path) {
            Ok(mut chosen) => {
                chosen.name = title.to_owned();
                self.reader = Some(ReaderView::open(&chosen.path, &chosen.name));
                self.selected = Some(chosen);
                self.cache_error = None;
            }
            Err(_) => self.cache_error = Some("The saved book could not be opened.".into()),
        }
    }

    fn shelf(&mut self, ui: &mut Ui, t: &Texts, height: f32) {
        if self.cached.is_none() {
            match BookStore::list() {
                Ok(books) => self.cached = Some(books),
                Err(error) => {
                    self.cache_error = Some(error);
                    self.cached = Some(Vec::new());
                }
            }
        }
        ui.label(RichText::new(t.shelf).font(book(22.0)).color(CREAM));
        if let Some(error) = &self.cache_error {
            ui.label(RichText::new(error).color(ERROR));
        }
        let books = self.cached.as_ref().cloned().unwrap_or_default();
        if books.is_empty() {
            ui.label(RichText::new(t.no_books).color(MUTED));
            return;
        }
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("saved_books")
            .max_height(height)
            .show(ui, |ui| {
                for saved in &books {
                    Frame::new()
                        .fill(Color32::from_black_alpha(190))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(104, 82, 60)))
                        .corner_radius(14)
                        .inner_margin(Margin::symmetric(18, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let size = (ui.available_width() - 230.0).max(80.0);
                                ui.allocate_ui(vec2(size, 40.0), |ui| {
                                    ui.set_width(size);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&saved.title)
                                                .font(book(17.0))
                                                .color(CREAM),
                                        )
                                        .truncate(),
                                    );
                                    let kind = saved
                                        .source
                                        .extension()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .to_uppercase();
                                    ui.label(
                                        RichText::new(format!(
                                            "{kind} · {}",
                                            file_size(saved.bytes)
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    if primary_button(ui, t.read) {
                                        open = Some(saved.clone());
                                    }
                                    ui.add_enabled_ui(false, |ui| {
                                        text_button(ui, t.remove, MUTED);
                                    });
                                });
                            });
                        });
                    ui.add_space(6.0);
                }
            });
        if let Some(saved) = open {
            self.open_cached(&saved.source, &saved.title);
        }
    }
}

/// A large dashed area that accepts a drop or a click.
fn drop_zone(ui: &mut Ui, t: &Texts) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 230.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t.drop_here));

    let dragging = ui.input(|i| !i.raw.hovered_files.is_empty());
    let active = dragging || response.hovered() || response.has_focus();
    let line = if active {
        AMBER
    } else {
        Color32::from_rgb(130, 104, 76)
    };

    let painter = ui.painter();
    let fill = Color32::from_black_alpha(if active { 210 } else { 160 });
    painter.rect(rect, 18.0, fill, Stroke::NONE, StrokeKind::Inside);

    let inner = rect.shrink(8.0);
    let corners = [
        inner.left_top(),
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
        inner.left_top(),
    ];
    painter.extend(Shape::dashed_line(
        &corners,
        Stroke::new(1.5, line),
        9.0,
        7.0,
    ));

    open_book(painter, pos2(rect.center().x, rect.top() + 66.0), line);

    let text = |y: f32, value: &str, font: FontId, color: Color32| {
        painter.text(
            pos2(rect.center().x, rect.top() + y),
            Align2::CENTER_CENTER,
            value,
            font,
            color,
        );
    };
    let heading = if dragging { t.release } else { t.drop_here };
    text(126.0, heading, book(20.0), CREAM);
    text(156.0, t.or_click, FontId::proportional(14.0), MUTED);
    text(190.0, t.formats, FontId::proportional(12.0), AMBER);

    response
}

/// A small line drawing of an open book.
fn open_book(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let at = |x: f32, y: f32| center + vec2(x, y);
    for side in [-1.0, 1.0] {
        painter.add(Shape::line(
            vec![
                at(0.0, -18.0),
                at(side * 14.0, -25.0),
                at(side * 36.0, -22.0),
                at(side * 36.0, 20.0),
                at(side * 14.0, 17.0),
                at(0.0, 24.0),
            ],
            stroke,
        ));
    }
    painter.line_segment([at(0.0, -18.0), at(0.0, 24.0)], stroke);
}

fn file_size(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{} KB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_books_and_rejects_the_rest() {
        let dir = std::env::temp_dir().join("folio_library_test");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, content: &str| {
            let path = dir.join(name);
            std::fs::write(&path, content).unwrap();
            path
        };

        let good = Book::open(&write("Story.EPUB", "text")).unwrap();
        assert_eq!(good.name, "Story");
        assert_eq!(good.path.extension().unwrap(), "EPUB");
        let error = |path: PathBuf| Book::open(&path).unwrap_err();
        assert_eq!(error(write("photo.png", "x")), FileError::BadType);
        assert_eq!(error(write("empty.txt", "")), FileError::Empty);
        assert_eq!(error(dir.join("missing.pdf")), FileError::Unreadable);

        std::fs::remove_dir_all(dir).unwrap();
    }
}
