//! Local book copies, reading positions, and page images.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::json;
use sha2::{Digest, Sha256};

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
        Ok(Self {
            source,
            title: title.to_owned(),
            directory,
            root,
        })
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
