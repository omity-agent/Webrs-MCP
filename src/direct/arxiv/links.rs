use crate::config::ArxivConfig;
use percent_encoding::percent_decode_str;
use url::Url;
pub(crate) struct Paper {
    id: String,
}
impl Paper {
    pub(crate) fn parse(url: &str, config: &ArxivConfig) -> Option<Self> {
        let parsed = Url::parse(url).ok()?;
        if !matches!(parsed.scheme(), "http" | "https")
            || !config.hosts.iter().any(|host| {
                parsed
                    .host_str()
                    .is_some_and(|actual| actual.eq_ignore_ascii_case(host))
            })
        {
            return None;
        }
        let (format, suffix) = parsed.path().trim_matches('/').split_once('/')?;
        if !matches!(format, "abs" | "pdf" | "html" | "src" | "e-print") {
            return None;
        }
        let decoded = percent_decode_str(suffix).decode_utf8().ok()?;
        let id = if format == "pdf" {
            decoded.strip_suffix(".pdf").unwrap_or(&decoded)
        } else {
            &decoded
        };
        valid_id(id).then(|| Self { id: id.to_owned() })
    }
    pub(crate) fn source_url(&self, config: &ArxivConfig) -> String {
        format!("{}{}", config.source_url_prefix, self.id)
    }
    pub(crate) fn html_url(&self, config: &ArxivConfig) -> String {
        format!("{}{}", config.html_url_prefix, self.id)
    }
}
fn valid_id(id: &str) -> bool {
    let identifier = match id.rsplit_once('v') {
        Some((base, version)) if !version.is_empty() && digits(version) => {
            if version.starts_with('0') {
                return false;
            }
            base
        }
        _ => id,
    };
    if let Some((date, number)) = identifier.split_once('.')
        && date.len() == 4
        && digits(date)
        && matches!(number.len(), 4 | 5)
        && digits(number)
    {
        return true;
    }
    identifier
        .split_once('/')
        .is_some_and(|(category, number)| {
            !category.is_empty()
                && category
                    .bytes()
                    .all(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'-' | b'.'))
                && number.len() == 7
                && digits(number)
        })
}
fn digits(value: &str) -> bool {
    value.bytes().all(|byte| byte.is_ascii_digit())
}
