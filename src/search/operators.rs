use super::filters;
use crate::{Result, error::AppError};
use fancy_regex::Regex;
use std::sync::LazyLock;
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)-?site:(?:"[^"]*"|'[^']*'|[^\s()]+)|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[()]|[^\s()]+"#).unwrap()
});
pub(super) struct QueryFilters {
    pub query: String,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}
impl QueryFilters {
    pub(super) fn plain(query: &str) -> Self {
        Self {
            query: query.to_owned(),
            include: Vec::new(),
            exclude: Vec::new(),
        }
    }
    pub(super) fn parse(query: &str) -> Result<Self> {
        let tokens = TOKENS
            .find_iter(query)
            .map(|found| found.map(|token| token.as_str()))
            .collect::<core::result::Result<Vec<_>, _>>()
            .map_err(|error| {
                AppError::internal(format!("Could not parse search operators: {error}"))
            })?;
        if !convertible(&tokens) {
            return Ok(Self::plain(query));
        }
        let mut filters = Self::plain(query);
        let mut words = Vec::new();
        let mut pending = tokens.iter();
        while let Some(&token) = pending.next() {
            if matches!(token, "(" | ")") || token.eq_ignore_ascii_case("OR") {
                continue;
            }
            let negated = token.eq_ignore_ascii_case("NOT");
            let term = if negated {
                pending
                    .next()
                    .copied()
                    .ok_or_else(|| AppError::internal("Missing NOT operand"))?
            } else {
                token
            };
            if let Some((negative, domain)) = site(term) {
                let normalized = filters::domain(domain)?;
                let targets = if negative || negated {
                    &mut filters.exclude
                } else {
                    &mut filters.include
                };
                if !targets.contains(&normalized) {
                    targets.push(normalized);
                }
            } else {
                words.push(term);
            }
        }
        let alternatives = tokens
            .iter()
            .filter(|token| token.eq_ignore_ascii_case("OR"))
            .count();
        if alternatives != filters.include.len().saturating_sub(1) {
            return Ok(Self::plain(query));
        }
        if !words.is_empty() && (!filters.include.is_empty() || !filters.exclude.is_empty()) {
            filters.query = words.join(" ");
        }
        Ok(filters)
    }
}
fn convertible(tokens: &[&str]) -> bool {
    let mut depth = 0_usize;
    for (index, &token) in tokens.iter().enumerate() {
        match token {
            "(" => depth += 1,
            ")" if depth > 0 => depth -= 1,
            ")" => return false,
            _ if token.eq_ignore_ascii_case("OR") => {
                let valid_previous = index.checked_sub(1).is_some_and(|previous| {
                    tokens
                        .get(previous)
                        .is_some_and(|value| positive_site(value))
                });
                if !valid_previous
                    || !tokens
                        .get(index + 1)
                        .is_some_and(|value| positive_site(value))
                {
                    return false;
                }
            }
            _ if token.eq_ignore_ascii_case("NOT") => {
                if !tokens
                    .get(index + 1)
                    .is_some_and(|value| positive_site(value))
                {
                    return false;
                }
            }
            _ if token.eq_ignore_ascii_case("AND") => return false,
            _ if depth > 0 && site(token).is_none() => return false,
            _ => {}
        }
    }
    depth == 0
}
fn positive_site(token: &str) -> bool {
    site(token).is_some_and(|(negative, _domain)| !negative)
}
fn site(token: &str) -> Option<(bool, &str)> {
    let negative = token.starts_with('-');
    let term = token.strip_prefix('-').unwrap_or(token);
    if term.get(..5)?.eq_ignore_ascii_case("site:") {
        let domain = term.get(5..)?;
        return (!domain.is_empty()).then_some((negative, domain));
    }
    None
}
