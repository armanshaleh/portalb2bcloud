//! Private file storage on local disk. Files are never served by path: every download goes
//! through a handler that loads the owning record and checks access first.

use crate::error::{AppError, AppResult};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Upload {
    pub field: String,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// Detected, trusted file kind (from magic bytes + extension, never from the client's MIME header).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Png,
    Jpeg,
}

impl Kind {
    pub fn mime(self) -> &'static str {
        match self {
            Kind::Pdf => "application/pdf",
            Kind::Png => "image/png",
            Kind::Jpeg => "image/jpeg",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Pdf => "pdf",
            Kind::Png => "png",
            Kind::Jpeg => "jpg",
        }
    }
}

/// Accepts only JPG/PNG/PDF whose extension and content signature agree, max 10 MB.
pub fn validate(file_name: &str, bytes: &[u8]) -> Result<Kind, String> {
    if bytes.is_empty() || bytes.len() > MAX_UPLOAD_BYTES {
        return Err("Invalid file size; maximum is 10 MB.".into());
    }
    let ext = file_name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let kind = match ext.as_str() {
        "pdf" if bytes.starts_with(b"%PDF-") => Kind::Pdf,
        "png" if bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]) => Kind::Png,
        "jpg" | "jpeg" if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) => Kind::Jpeg,
        _ => return Err("File content does not match an allowed JPG, PNG or PDF.".into()),
    };
    Ok(kind)
}

pub fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base.chars().filter(|c| !c.is_control()).take(200).collect();
    if cleaned.trim().is_empty() { "file".into() } else { cleaned }
}

#[derive(Clone)]
pub struct Storage {
    root: PathBuf,
}

pub struct Stored {
    pub path: String,
    pub size: i64,
    pub kind: Kind,
}

impl Storage {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn resolve(&self, rel: &str) -> AppResult<PathBuf> {
        let p = Path::new(rel);
        if p.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(AppError::NotFound);
        }
        Ok(self.root.join(p))
    }

    /// Validates and writes the file to `{owner}/{uuid}.{ext}`.
    pub async fn save(&self, owner: Uuid, upload: &Upload) -> Result<Stored, String> {
        let kind = validate(&upload.file_name, &upload.bytes)?;
        let rel = format!("{owner}/{}.{}", Uuid::new_v4(), kind.ext());
        let full = self.root.join(&rel);
        if let Some(dir) = full.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(|_| "Upload failed.".to_string())?;
        }
        tokio::fs::write(&full, &upload.bytes).await.map_err(|_| "Upload failed.".to_string())?;
        Ok(Stored { path: rel, size: upload.bytes.len() as i64, kind })
    }

    pub async fn read(&self, rel: &str) -> AppResult<Vec<u8>> {
        tokio::fs::read(self.resolve(rel)?).await.map_err(|_| AppError::NotFound)
    }

    pub async fn remove(&self, rel: &str) {
        if let Ok(p) = self.resolve(rel) {
            if let Err(e) = tokio::fs::remove_file(&p).await {
                tracing::warn!(path = %rel, error = %e, "could not remove stored file");
            }
        }
    }

    pub async fn remove_all(&self, rels: &[String]) {
        for r in rels {
            self.remove(r).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_matching_pdf() {
        assert_eq!(validate("test.pdf", b"%PDF-1.7"), Ok(Kind::Pdf));
    }
    #[test]
    fn rejects_renamed_executable() {
        assert!(validate("test.exe", b"%PDF-1.7").is_err());
    }
    #[test]
    fn rejects_forged_pdf() {
        assert!(validate("test.pdf", b"notapdf!").is_err());
    }
    #[test]
    fn enforces_size_limit() {
        assert_eq!(MAX_UPLOAD_BYTES, 10_485_760);
        let mut data = b"%PDF-".to_vec();
        data.resize(MAX_UPLOAD_BYTES + 1, b'a');
        assert!(validate("big.pdf", &data).is_err());
    }
    #[test]
    fn png_and_jpeg() {
        assert_eq!(validate("a.PNG", &[137, 80, 78, 71, 13, 10, 26, 10, 0]), Ok(Kind::Png));
        assert_eq!(validate("a.jpeg", &[0xFF, 0xD8, 0xFF, 0xE0]), Ok(Kind::Jpeg));
    }
    #[test]
    fn path_traversal_blocked() {
        let s = Storage::new(PathBuf::from("/tmp/x"));
        assert!(s.resolve("../etc/passwd").is_err());
        assert!(s.resolve("/etc/passwd").is_err());
        assert!(s.resolve("abc/def.pdf").is_ok());
    }
}
