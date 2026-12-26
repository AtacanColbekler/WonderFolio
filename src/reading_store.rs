//! Local book copies, reading positions, and page images.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::json;
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct CachedBook {
    pub source: PathBuf,
    pub title: String,
    pub bytes: u64,
}

#[derive(Clone)]
pub struct BookStore {
    pub source: PathBuf,
    pub title: String,
    directory: PathBuf,
    root: PathBuf,
}

pub(crate) fn data_root() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("WONDERFOLIO_DATA_DIR") {
        return Ok(path.into());
    }
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    base.map(|p| p.join("WonderFolio"))
        .ok_or_else(|| "Cannot locate application data folder".into())
}

fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, value.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(temp, path).map_err(|e| e.to_string())
}

impl BookStore {
    pub fn translation_path(&self, page: usize, language: &str) -> PathBuf {
        // Language codes come from the application's fixed list.
        self.directory
            .join(format!("translation-{page}-{language}.txt"))
    }
    pub fn open(path: &Path, title: &str) -> Result<Self, String> {
        Self::open_in(data_root()?, path, title)
    }

    fn open_in(root: PathBuf, path: &Path, title: &str) -> Result<Self, String> {
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !["pdf", "epub", "txt"].contains(&extension.as_str()) {
            return Err("Unsupported book format".into());
        }
        let mut input = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        let id: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let directory = root.join("books").join(id);
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let source = directory.join(format!("book.{extension}"));
        if !source.exists() {
            let temp = directory.join("book.tmp");
            std::fs::copy(path, &temp).map_err(|e| e.to_string())?;
            std::fs::rename(temp, &source).map_err(|e| e.to_string())?;
        }
        // Keep the display name with the copied book so the shelf survives restarts
        // and can be restored on another computer.
        let metadata = directory.join("metadata.json");
        let saved_title = std::fs::read(&metadata)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|value| value["title"].as_str().map(str::to_owned))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| title.to_owned());
        if !metadata.exists() {
            write_json(
                &metadata,
                &json!({"title": saved_title, "extension": extension}),
            )?;
        }
        Ok(Self {
            source,
            title: saved_title,
            directory,
            root,
        })
    }

    /// Discover all locally copied books, including copies made by older versions.
    pub fn list() -> Result<Vec<CachedBook>, String> {
        Self::list_in(&data_root()?)
    }

    fn list_in(root: &Path) -> Result<Vec<CachedBook>, String> {
        let books_dir = root.join("books");
        let entries = match std::fs::read_dir(&books_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.to_string()),
        };
        let last: serde_json::Value = std::fs::read(root.join("last.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut books = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let id = entry.file_name().to_string_lossy().into_owned();
            if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let directory = entry.path();
            let metadata: serde_json::Value = std::fs::read(directory.join("metadata.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let title = metadata["title"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    if last["id"].as_str() == Some(id.as_str()) {
                        last["title"].as_str()
                    } else {
                        None
                    }
                })
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Book {}", &id[..8]));
            for extension in ["pdf", "epub", "txt"] {
                let source = directory.join(format!("book.{extension}"));
                if source.is_file() {
                    let bytes = std::fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
                    books.push(CachedBook {
                        source,
                        title: title.clone(),
                        bytes,
                    });
                    break;
                }
            }
        }
        books.sort_by_key(|book| book.title.to_lowercase());
        Ok(books)
    }

    pub fn position(&self) -> usize {
        std::fs::read_to_string(self.directory.join("position.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<usize>(&s).ok())
            .unwrap_or(0)
    }

    pub fn save_position(&self, page: usize) -> Result<(), String> {
        write_json(&self.directory.join("position.json"), &json!(page))?;
        let id = self
            .directory
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid book directory")?;
        let extension = self
            .source
            .extension()
            .and_then(|s| s.to_str())
            .ok_or("Invalid book format")?;
        write_json(
            &self.root.join("last.json"),
            &json!({"id": id, "extension": extension, "title": self.title}),
        )
    }

    pub fn image_path(&self, page: usize) -> PathBuf {
        self.directory.join(format!("page-{}.png", page + 1))
    }

    pub fn last_book() -> Option<(PathBuf, String)> {
        let root = data_root().ok()?;
        let data: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("last.json")).ok()?).ok()?;
        let id = data["id"].as_str()?;
        let ext = data["extension"].as_str()?;
        if id.len() != 64
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || !["pdf", "epub", "txt"].contains(&ext)
        {
            return None;
        }
        let source = root.join("books").join(id).join(format!("book.{ext}"));
        source
            .is_file()
            .then(|| (source, data["title"].as_str().unwrap_or("Book").to_owned()))
    }

    pub fn forget_last() {
        if let Ok(root) = data_root() {
            let _ = std::fs::remove_file(root.join("last.json"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_survives_removal_of_original_files() {
        let temp = std::env::temp_dir().join(format!("wonderfolio-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let root = temp.join("data");
        for (filename, title, content) in
            [("one.pdf", "One", "first"), ("two.txt", "Two", "second")]
        {
            let original = temp.join(filename);
            std::fs::write(&original, content).unwrap();
            let store = BookStore::open_in(root.clone(), &original, title).unwrap();
            store.save_position(2).unwrap();
            std::fs::remove_file(original).unwrap();
        }
        let books = BookStore::list_in(&root).unwrap();
        assert_eq!(books.len(), 2);
        assert_eq!(books[0].title, "One");
        assert_eq!(books[1].title, "Two");
        for book in books {
            assert!(book.source.is_file());
        }
        std::fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn stores_book_position_and_page_images() {
        let temp = std::env::temp_dir().join(format!("wonderfolio-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let original = temp.join("story.pdf");
        std::fs::write(&original, b"example book").unwrap();
        let root = temp.join("data");
        let store = BookStore::open_in(root.clone(), &original, "Story").unwrap();
        assert!(store.source.is_file());
        assert_eq!(store.position(), 0);
        store.save_position(4).unwrap();
        let image_path = store.image_path(4);
        std::fs::write(&image_path, b"image").unwrap();
        std::fs::remove_file(original).unwrap();
        let reopened = BookStore::open_in(root.clone(), &store.source, "Story").unwrap();
        assert_eq!(reopened.position(), 4);
        assert_eq!(reopened.image_path(4), image_path);
        let last: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("last.json")).unwrap()).unwrap();
        assert_eq!(last["title"], "Story");
        std::fs::remove_dir_all(temp).unwrap();
    }
}
