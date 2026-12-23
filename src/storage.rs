//! Private file storage on local disk. Files are never served by path: every download goes
//! through a handler that loads the owning record and checks access first.

use crate::error::{AppError, AppResult};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;
/// Larger photos are refused (not shrunk for the sender); accepted ones are still recompressed.
pub const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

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

/// Accepts only JPG/PNG/PDF whose extension and content signature agree: PDF up to 10 MB, images up to 2 MB.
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
    if kind != Kind::Pdf && bytes.len() > MAX_IMAGE_BYTES {
        return Err("Images must be at most 2 MB.".into());
    }
    Ok(kind)
}

/// Identity documents are photos; company documents are PDF only.
pub fn check_doc_kind(doc_type: &str, kind: Kind) -> Result<(), String> {
    let photo = matches!(doc_type, "KTP" | "KTP_DIRECTOR" | "NPWP");
    match (photo, kind) {
        (true, Kind::Pdf) => Err("KTP and NPWP must be PNG or JPG photos.".into()),
        (false, Kind::Png | Kind::Jpeg) => Err("Deeds, SK Kemenkumham and NIB must be PDF files.".into()),
        _ => Ok(()),
    }
}

/// A PDF carrying a digital signature or e-Meterai: rewriting it would break the signature.
pub fn pdf_is_signed(bytes: &[u8]) -> bool {
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    has(b"/ByteRange") || has(b"/Type /Sig") || has(b"/Type/Sig") || has(b"/FT /Sig") || has(b"/FT/Sig")
}

/// Shrinks a PDF with Ghostscript (`/ebook`, about 150 dpi images). Keeps the original when Ghostscript is
/// missing, fails, takes too long, the file is signed, or the result is not at least 10% smaller.
pub async fn compress_pdf(bytes: &[u8]) -> Vec<u8> {
    if pdf_is_signed(bytes) {
        return bytes.to_vec();
    }
    let dir = std::env::temp_dir().join(format!("wz-pdf-{}", Uuid::new_v4()));
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return bytes.to_vec();
    }
    let (inp, out) = (dir.join("in.pdf"), dir.join("out.pdf"));
    let mut result = bytes.to_vec();
    if tokio::fs::write(&inp, bytes).await.is_ok() {
        let run = tokio::process::Command::new("gs")
            .args(["-sDEVICE=pdfwrite", "-dCompatibilityLevel=1.5", "-dPDFSETTINGS=/ebook", "-dNOPAUSE", "-dQUIET", "-dBATCH", "-dSAFER"])
            .arg(format!("-sOutputFile={}", out.display()))
            .arg(&inp)
            .kill_on_drop(true)
            .status();
        if let Ok(Ok(st)) = tokio::time::timeout(std::time::Duration::from_secs(60), run).await {
            if st.success() {
                if let Ok(small) = tokio::fs::read(&out).await {
                    if small.starts_with(b"%PDF-") && small.len() * 10 < bytes.len() * 9 {
                        result = small;
                    }
                }
            }
        }
    }
    let _ = tokio::fs::remove_dir_all(&dir).await;
    result
}

/// Recompresses a photo (long side at most 2400 px so ID cards and deeds stay readable). Keeps the original when
/// the result is not smaller, the image cannot be decoded, or it is absurdly large.
pub fn compress_image(bytes: &[u8], kind: Kind) -> Vec<u8> {
    use image::{codecs::jpeg::JpegEncoder, codecs::png, ImageDecoder, ImageReader};
    let run = || -> Option<Vec<u8>> {
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = decoder.orientation().ok()?;
        let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
        img.apply_orientation(orientation);
        if img.width().max(img.height()) > 2400 {
            img = img.resize(2400, 2400, image::imageops::FilterType::Lanczos3);
        }
        let mut out = Vec::new();
        match kind {
            Kind::Jpeg => JpegEncoder::new_with_quality(&mut out, 82).encode_image(&img.to_rgb8()).ok()?,
            _ => img.write_with_encoder(png::PngEncoder::new_with_quality(&mut out, png::CompressionType::Best, png::FilterType::Adaptive)).ok()?,
        }
        Some(out)
    };
    match run() {
        Some(out) if out.len() < bytes.len() => out,
        _ => bytes.to_vec(),
    }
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
        // Only the smaller version is kept (signed PDFs stay untouched).
        let data = match kind {
            Kind::Pdf => compress_pdf(&upload.bytes).await,
            _ => {
                let bytes = upload.bytes.clone();
                tokio::task::spawn_blocking(move || compress_image(&bytes, kind)).await.map_err(|_| "Upload failed.".to_string())?
            }
        };
        tokio::fs::write(&full, &data).await.map_err(|_| "Upload failed.".to_string())?;
        Ok(Stored { path: rel, size: data.len() as i64, kind })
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
    fn images_limited_to_2mb() {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        png.resize(MAX_IMAGE_BYTES + 1, 0);
        assert!(validate("a.png", &png).is_err());
        png.truncate(MAX_IMAGE_BYTES);
        assert!(validate("a.png", &png).is_ok());
    }
    #[test]
    fn detects_signed_pdf() {
        assert!(pdf_is_signed(b"%PDF-1.7 << /Type /Sig /ByteRange [0 1 2 3] >>"));
        assert!(!pdf_is_signed(b"%PDF-1.7 plain"));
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
