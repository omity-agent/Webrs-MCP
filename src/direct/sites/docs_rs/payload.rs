use crate::{Result, error::AppError};
use alloc::borrow::Cow;
use flate2::read::MultiGzDecoder;
use std::io::Read as _;
pub(super) fn decode<'body>(
    content_type: &str,
    body: &'body [u8],
    max_bytes: usize,
) -> Result<Cow<'body, [u8]>> {
    if body.len() > max_bytes {
        return Err(limit_error(max_bytes));
    }
    let media_type = content_type.parse::<mime::Mime>().map_err(|error| {
        AppError::client(format!(
            "Rustdoc JSON returned invalid Content-Type: {error}"
        ))
    })?;
    match media_type.essence_str() {
        "application/json" => Ok(Cow::Borrowed(body)),
        "application/gzip" => {
            let limit = u64::try_from(max_bytes)
                .map_err(|error| AppError::config(format!("Rustdoc JSON limit is invalid: {error}")))?
                .checked_add(1)
                .ok_or_else(|| AppError::config("Rustdoc JSON limit is too large."))?;
            let mut decoded = Vec::new();
            MultiGzDecoder::new(body).take(limit).read_to_end(&mut decoded).map_err(|error| {
                AppError::client(format!("Rustdoc JSON gzip is malformed: {error}"))
            })?;
            if decoded.len() > max_bytes {
                return Err(limit_error(max_bytes));
            }
            Ok(Cow::Owned(decoded))
        }
        "application/zstd" => zstd::bulk::decompress(body, max_bytes)
            .map(Cow::Owned)
            .map_err(|error| AppError::client(format!(
                "Rustdoc JSON zstd is malformed or exceeded the configured {max_bytes} byte limit: {error}"
            ))),
        _ => Err(AppError::client(format!(
            "Rustdoc JSON returned unsupported Content-Type {content_type}."
        ))),
    }
}
fn limit_error(max_bytes: usize) -> AppError {
    AppError::client(format!(
        "Rustdoc JSON exceeded the configured {max_bytes} byte limit after decompression."
    ))
}
