mod authorization;
pub(crate) mod backoff;
use crate::config::KeyNames;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
pub type Credentials = authorization::Credentials;
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Provider {
    Exa,
    Octen,
    Keenable,
    Jina,
    Tinyfish,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderSelection {
    pub search: Provider,
    pub fetch: Provider,
}
impl Provider {
    pub(crate) const ALL: [Self; 5] = [
        Self::Exa,
        Self::Octen,
        Self::Keenable,
        Self::Jina,
        Self::Tinyfish,
    ];
    #[inline]
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Exa => "Exa",
            Self::Octen => "Octen",
            Self::Keenable => "Keenable",
            Self::Jina => "Jina",
            Self::Tinyfish => "TinyFish",
        }
    }
    #[inline]
    #[must_use]
    pub const fn supports_category(self) -> bool {
        matches!(self, Self::Exa | Self::Jina | Self::Tinyfish)
    }
    #[inline]
    #[must_use]
    pub const fn accepts_category(self, category: &crate::models::SearchCategory) -> bool {
        use crate::models::SearchCategory;
        match self {
            Self::Exa => true,
            Self::Jina => matches!(category, SearchCategory::News),
            Self::Tinyfish => matches!(
                category,
                SearchCategory::News | SearchCategory::ResearchPaper
            ),
            Self::Octen | Self::Keenable => false,
        }
    }
    #[inline]
    #[must_use]
    pub fn key_name(self, config: &KeyNames) -> &str {
        match self {
            Self::Exa => &config.exa,
            Self::Octen => &config.octen,
            Self::Keenable => &config.keenable,
            Self::Jina => &config.jina,
            Self::Tinyfish => &config.tinyfish,
        }
    }
}
