//! The AI reader port ([ADR-0010], [ADR-0021]): turns one uploaded file into raw trade
//! lines.
//!
//! The output is untrusted. It is validated by `pfl_domain::import` (lock 2) and
//! confirmed by a person (lock 3) before anything reaches the ledger. Adapters get the
//! file and nothing else: no user id, no name, no other holdings (data minimisation).
//!
//! Wave 1 has no adapter: the Claude reader arrives in wave 2 behind this trait.
//!
//! [ADR-0010]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0010-hexagonal-ports-and-adapters.md
//! [ADR-0021]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0021-ai-file-reading-claude-opt-in.md

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use axum::body::Bytes;
use pfl_domain::ExtractedLine;
use serde::Serialize;

/// A file type the reader accepts, recognised by its leading bytes ("magic numbers").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// PNG screenshot.
    Png,
    /// JPEG photo or screenshot.
    Jpeg,
    /// WebP screenshot.
    Webp,
    /// PDF, such as a trade confirmation.
    Pdf,
}

impl FileKind {
    /// Every accepted kind.
    pub const ALL: [Self; 4] = [Self::Png, Self::Jpeg, Self::Webp, Self::Pdf];

    /// Recognises a file from its first bytes, whatever its name or declared type says.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Self::Jpeg)
        } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else if bytes.starts_with(b"%PDF-") {
            Some(Self::Pdf)
        } else {
            None
        }
    }

    /// The IANA media type, as sent in `Content-Type`.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Pdf => "application/pdf",
        }
    }

    /// The kind a `Content-Type` value declares, ignoring parameters and case.
    pub fn from_content_type(value: &str) -> Option<Self> {
        let essence = value.split(';').next().unwrap_or_default().trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.media_type().eq_ignore_ascii_case(essence))
    }
}

/// An uploaded file whose declared type matches its content.
///
/// Its `Debug` output shows the kind and size only, never the content.
#[derive(Clone)]
pub struct UploadedFile {
    kind: FileKind,
    bytes: Bytes,
}

impl UploadedFile {
    /// Accepts `bytes` only if they really are a file of the `declared` kind: a PDF sent
    /// as `image/png`, or anything unrecognised, is refused.
    pub fn new(declared: FileKind, bytes: Bytes) -> Option<Self> {
        (FileKind::sniff(&bytes) == Some(declared)).then_some(Self {
            kind: declared,
            bytes,
        })
    }

    /// The file's kind.
    pub fn kind(&self) -> FileKind {
        self.kind
    }

    /// The file's content.
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }
}

impl fmt::Debug for UploadedFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UploadedFile")
            .field("kind", &self.kind)
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// What the reader found: raw, unvalidated trade lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtractionOutput {
    /// One entry per trade line, in document order.
    pub lines: Vec<ExtractedLine>,
}

/// Why a file could not be read. Neither case is ever turned into a guess (ADR-0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// The file was read but yielded nothing usable: a refusal, an invalid schema, an
    /// unreadable scan. The user enters the trades by hand.
    #[error("the file could not be read")]
    Unreadable,
    /// The AI provider could not be reached or failed. Trying again later may work.
    #[error("the AI reader is unavailable")]
    Unavailable,
}

/// A boxed, sendable future, as returned by [`AiReader::extract`].
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Reads trade lines from a file.
pub trait AiReader: Send + Sync + 'static {
    /// Extracts the trade lines of `file`.
    fn extract<'a>(
        &'a self,
        file: &'a UploadedFile,
    ) -> BoxFuture<'a, Result<ExtractionOutput, ReadError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F'];
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";
    const PDF: &[u8] = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n";

    #[test]
    fn files_are_recognised_by_their_content() {
        assert_eq!(FileKind::sniff(PNG), Some(FileKind::Png));
        assert_eq!(FileKind::sniff(JPEG), Some(FileKind::Jpeg));
        assert_eq!(FileKind::sniff(WEBP), Some(FileKind::Webp));
        assert_eq!(FileKind::sniff(PDF), Some(FileKind::Pdf));
    }

    #[test]
    fn anything_else_is_refused() {
        for bytes in [
            &b""[..],
            b"ticker,isin,side\n",
            b"PK\x03\x04", // ZIP, and so XLSX
            b"<html>",
            b"RIFF\x24\0\0\0WAVEfmt ",
            b"RIFF",
            b"\x89PN",
            b"%PD",
        ] {
            assert_eq!(FileKind::sniff(bytes), None, "{bytes:?}");
        }
    }

    #[test]
    fn content_type_parameters_and_case_are_ignored() {
        assert_eq!(
            FileKind::from_content_type("image/png"),
            Some(FileKind::Png)
        );
        assert_eq!(
            FileKind::from_content_type("Application/PDF; name=\"trade.pdf\""),
            Some(FileKind::Pdf)
        );
        assert_eq!(FileKind::from_content_type("text/csv"), None);
        assert_eq!(FileKind::from_content_type(""), None);
    }

    #[test]
    fn the_declared_type_must_match_the_content() {
        assert!(UploadedFile::new(FileKind::Pdf, Bytes::from_static(PDF)).is_some());
        assert!(UploadedFile::new(FileKind::Png, Bytes::from_static(PDF)).is_none());
        assert!(UploadedFile::new(FileKind::Jpeg, Bytes::from_static(b"not an image")).is_none());
    }

    #[test]
    fn debug_output_never_shows_the_content() {
        let file = UploadedFile::new(FileKind::Pdf, Bytes::from_static(PDF)).unwrap();
        let rendered = format!("{file:?}");
        assert!(rendered.contains("Pdf") && rendered.contains("len"));
        assert!(!rendered.contains("PDF-1.7"));
    }
}
