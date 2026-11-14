use crate::{Result, config::ArxivConfig, error::AppError};
use alloc::collections::BTreeMap;
use fancy_regex::Regex;
use std::sync::LazyLock;
static INPUT: LazyLock<Result<Regex>> = LazyLock::new(|| {
    Regex::new(
        concat!(
            r"(?ms)(?<!\\)%[^\r\n]*",
            r"|\\begin\{(?P<environment>verbatim\*?|Verbatim|lstlisting|minted)\}.*?\\end\{(?P=environment)\}",
            r"|\\verb\*?(?P<delimiter>[^\r\n]).*?(?P=delimiter)",
            r"|(?<!\\)\\(?:input|include|subfile)(?![A-Za-z@])\s*(?:\{(?P<braced>[^{}\r\n]+)\}|(?P<bare>[^\s{}%]+))",
        ),
    )
    .map_err(|error| AppError::internal(format!("Invalid LaTeX include pattern: {error}")))
});
pub(super) fn flatten(
    main: &str,
    files: &BTreeMap<String, String>,
    config: &ArxivConfig,
) -> Result<String> {
    let mut output = String::new();
    expand(main, files, config, &mut Vec::new(), &mut output)?;
    Ok(output)
}
fn expand(
    name: &str,
    files: &BTreeMap<String, String>,
    config: &ArxivConfig,
    stack: &mut Vec<String>,
    output: &mut String,
) -> Result<()> {
    if stack.len() >= config.max_include_depth || stack.iter().any(|active| active == name) {
        return Err(AppError::upstream(
            "arXiv source has cyclic or deeply nested LaTeX includes.",
        ));
    }
    let text = files
        .get(name)
        .ok_or_else(|| AppError::upstream(format!("Missing arXiv source file: {name}")))?;
    stack.push(name.to_owned());
    let pattern = INPUT.as_ref().map_err(Clone::clone)?;
    let mut cursor = 0;
    for result in pattern.captures_iter(text) {
        let captures = result
            .map_err(|error| AppError::upstream(format!("Invalid LaTeX includes: {error}")))?;
        let matched = captures
            .get(0)
            .ok_or_else(|| AppError::internal("LaTeX include match was empty"))?;
        append(
            output,
            text.get(cursor..matched.start()).unwrap_or_default(),
            config,
        )?;
        if let Some(path) = captures.name("braced").or_else(|| captures.name("bare")) {
            let included = include_path(name, path.as_str().trim(), files)?;
            append(output, "\n", config)?;
            expand(&included, files, config, stack, output)?;
            append(output, "\n", config)?;
        } else {
            append(output, matched.as_str(), config)?;
        }
        cursor = matched.end();
    }
    append(output, text.get(cursor..).unwrap_or_default(), config)?;
    stack.pop();
    Ok(())
}
fn include_path(parent: &str, include: &str, files: &BTreeMap<String, String>) -> Result<String> {
    let directory = parent.rsplit_once('/').map_or("", |pair| pair.0);
    for candidate in [format!("{directory}/{include}"), include.to_owned()] {
        let mut parts = Vec::new();
        for part in candidate.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if parts.pop().is_none() {
                        return Err(AppError::upstream(
                            "LaTeX include escapes the source archive.",
                        ));
                    }
                }
                _ => parts.push(part),
            }
        }
        let normalized = parts.join("/");
        for path in [normalized.clone(), format!("{normalized}.tex")] {
            if files.contains_key(&path) {
                return Ok(path);
            }
        }
    }
    Err(AppError::upstream(format!(
        "Missing arXiv LaTeX include: {include}"
    )))
}
fn append(output: &mut String, text: &str, config: &ArxivConfig) -> Result<()> {
    if text.len() > config.max_unpacked_bytes.saturating_sub(output.len()) {
        return Err(AppError::upstream(
            "Expanded arXiv LaTeX exceeds the byte limit.",
        ));
    }
    output.push_str(text);
    Ok(())
}
