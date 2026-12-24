use sonic_rs::{JsonContainerTrait as _, JsonValueTrait as _, Value};

use crate::{
    Result, fail,
    http::{Web, field},
};

fn items(data: &Value) -> Result<&[Value]> {
    let list = data
        .get("items")
        .ok_or_else(|| fail("No Stack Exchange results"))?;
    let array = list
        .as_array()
        .ok_or_else(|| fail("Invalid Stack Exchange response"))?;
    Ok(array)
}

pub(super) async fn question(web: &Web, path: &[&str]) -> Result<String> {
    let &["questions" | "q" | "a" | "answers", id, ..] = path else {
        return Err(fail("Expected a Stack Overflow question or answer"));
    };
    let base = "https://api.stackexchange.com/2.3";
    let args = "site=stackoverflow&filter=-tJeXxg%29%2Ac%2ARTwl1LeJd";
    if matches!(path, ["a" | "answers", ..]) {
        let data = web.lookup(&format!("{base}/answers/{id}?{args}")).await?;
        let answer = items(&data)?
            .first()
            .ok_or_else(|| fail("Unknown answer"))?;
        return field(answer, "body_markdown").map(str::to_owned);
    }
    let root = format!("{base}/questions/{id}");
    let (question, answers) = tokio::try_join!(
        async { web.lookup(&format!("{root}?{args}")).await },
        async {
            web.lookup(&format!("{root}/answers?{args}&order=desc&sort=votes"))
                .await
        }
    )?;
    let post = items(&question)?
        .first()
        .ok_or_else(|| fail("Unknown question"))?;
    let title = field(post, "title")?;
    let body = field(post, "body_markdown")?;
    let mut sections = vec![format!("# {title}\n\n{body}")];
    let mut ranked = items(&answers)?.iter().collect::<Vec<_>>();
    ranked.sort_by_key(|answer| answer.get("is_accepted").as_bool() != Some(true));
    for answer in ranked {
        let label = if answer.get("is_accepted").as_bool() == Some(true) {
            "Accepted answer"
        } else {
            "Answer"
        };
        let score = answer
            .get("score")
            .as_i64()
            .ok_or_else(|| fail("Missing answer score"))?;
        let content = field(answer, "body_markdown")?;
        sections.push(format!("## {label} ({score})\n\n{content}"));
    }
    Ok(sections.join("\n\n"))
}
