use crate::{Result, error::AppError};
use charset_normalizer_rs::{entity::NormalizerSettings, from_bytes};

pub(super) fn text(bytes: &[u8], name: &str, max_bytes: usize) -> Result<String> {
    let mut decoded = if let Ok(utf8) = core::str::from_utf8(bytes) {
        utf8.to_owned()
    } else {
        let settings = NormalizerSettings {
            enable_fallback: false,
            ..NormalizerSettings::default()
        };
        let matches = from_bytes(bytes, Some(settings)).map_err(|error| {
            AppError::upstream(format!(
                "Could not detect arXiv source encoding for {name}: {error}"
            ))
        })?;
        let best = matches.get_best().ok_or_else(|| {
            AppError::upstream(format!(
                "Could not detect arXiv source encoding for {name}."
            ))
        })?;
        tracing::debug!(
            file = name,
            encoding = best.encoding(),
            "Decoding arXiv source"
        );
        best.decoded_payload()
            .ok_or_else(|| {
                AppError::upstream(format!("Could not decode arXiv source file: {name}"))
            })?
            .to_owned()
    };
    if decoded.starts_with('\u{feff}') {
        decoded.remove(0);
    }
    if decoded.len() > max_bytes {
        return Err(AppError::upstream(
            "Decoded arXiv source exceeds the byte limit.",
        ));
    }
    if decoded.contains('\0') || !content_inspector::inspect(decoded.as_bytes()).is_text() {
        return Err(AppError::upstream(format!(
            "arXiv source file contains binary content: {name}"
        )));
    }
    Ok(decoded)
}
