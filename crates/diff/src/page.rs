//! Generated blocks in a hand-written markdown page. A block is delimited by
//!
//! ```text
//! <!-- generated:begin NAME -->
//! ...
//! <!-- generated:end NAME -->
//! ```
//!
//! and only its inside is replaced, so the prose around it stays authored.

fn markers(name: &str) -> (String, String) {
    (
        format!("<!-- generated:begin {name} -->"),
        format!("<!-- generated:end {name} -->"),
    )
}

/// Replaces the inside of block `name` with `content`. Fails when the block
/// is missing, duplicated or unterminated.
pub fn fill_block(markdown: &str, name: &str, content: &str) -> Result<String, String> {
    let (begin, end) = markers(name);
    let start = markdown
        .find(&begin)
        .ok_or_else(|| format!("no `{begin}` in the page"))?;
    if markdown[start + begin.len()..].contains(&begin) {
        return Err(format!("`{begin}` appears twice"));
    }
    let inner_start = start + begin.len();
    let stop = markdown[inner_start..]
        .find(&end)
        .map(|i| inner_start + i)
        .ok_or_else(|| format!("`{begin}` has no `{end}`"))?;
    let content = content.trim_matches('\n');
    Ok(format!(
        "{}\n{content}\n{}",
        &markdown[..inner_start],
        &markdown[stop..]
    ))
}

/// The names of every generated block in the page, in order.
pub fn block_names(markdown: &str) -> Vec<String> {
    markdown
        .match_indices("<!-- generated:begin ")
        .filter_map(|(i, m)| {
            let rest = &markdown[i + m.len()..];
            rest.find(" -->").map(|e| rest[..e].to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_only_the_named_block() {
        let page = "intro\n<!-- generated:begin a -->\nold\n<!-- generated:end a -->\nmid\n<!-- generated:begin b -->\n<!-- generated:end b -->\n";
        let filled = fill_block(page, "a", "new\n").unwrap();
        assert_eq!(
            filled,
            "intro\n<!-- generated:begin a -->\nnew\n<!-- generated:end a -->\nmid\n<!-- generated:begin b -->\n<!-- generated:end b -->\n"
        );
        assert_eq!(
            fill_block(&filled, "a", "new").unwrap(),
            filled,
            "idempotent"
        );
        assert_eq!(block_names(page), ["a", "b"]);
        assert!(fill_block(page, "c", "x").is_err());
        let twice = format!("{page}<!-- generated:begin a -->");
        assert!(fill_block(&twice, "a", "x").is_err());
    }
}
