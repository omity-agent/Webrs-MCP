mod dispatch;
mod exa;
mod filters;
mod keenable;
mod octen;
mod operators;
mod throttling;
pub type SearchBatch = dispatch::SearchBatch;
pub type SearchClient = dispatch::SearchClient;
fn normalize_highlight(highlight: &str) -> String {
    let mut normalized = String::with_capacity(highlight.len());
    let mut consecutive_line_feeds: u8 = 0;
    for character in highlight.chars() {
        if character == '\n' {
            if consecutive_line_feeds < 2 {
                consecutive_line_feeds += 1;
                normalized.push(character);
            }
        } else {
            consecutive_line_feeds = 0;
            normalized.push(character);
        }
    }
    normalized
}
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SearchCredentials {
    Exa(String),
    Octen(String),
    Keenable(Option<String>),
}
impl Default for SearchCredentials {
    #[inline]
    fn default() -> Self {
        Self::Keenable(None)
    }
}
impl SearchCredentials {
    #[inline]
    #[must_use]
    pub const fn supports_category(&self) -> bool {
        matches!(self, Self::Exa(_))
    }
    pub(crate) fn from_api_keys(
        exa: Option<String>,
        octen: Option<String>,
        keenable: Option<String>,
    ) -> crate::Result<Option<Self>> {
        match (exa, octen, keenable) {
            (Some(key), None, None) => Ok(Some(Self::Exa(key))),
            (None, Some(key), None) => Ok(Some(Self::Octen(key))),
            (None, None, Some(key)) => Ok(Some(Self::Keenable(Some(key)))),
            (None, None, None) => Ok(None),
            _ => Err(crate::error::AppError::client(
                "Provide at most one search API key (Exa, Octen or Keenable).",
            )),
        }
    }
    #[inline]
    #[must_use]
    pub const fn provider_name(&self) -> &'static str {
        match *self {
            Self::Exa(_) => "Exa",
            Self::Octen(_) => "Octen",
            Self::Keenable(_) => "Keenable",
        }
    }
    #[inline]
    #[must_use]
    #[expect(
        clippy::pattern_type_mismatch,
        reason = "Borrowing the enum variants keeps API keys owned by the credentials."
    )]
    pub fn api_key(&self) -> Option<&str> {
        match self {
            Self::Exa(key) | Self::Octen(key) => Some(key),
            Self::Keenable(key) => key.as_deref(),
        }
    }
}
