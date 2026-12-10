//! SQL `LIKE` matching for the in-memory filter evaluator.

/// SQL `LIKE`: `%` any run of characters, `_` exactly one.
pub(super) fn like(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern: Vec<char> = pattern.chars().collect();
    // `reachable[j]`: the first `i` text characters can match the first `j`
    // pattern characters.
    let mut reachable = vec![false; pattern.len() + 1];
    reachable[0] = true;
    for j in 1..=pattern.len() {
        reachable[j] = reachable[j - 1] && pattern[j - 1] == '%';
    }
    for character in &text {
        let mut next = vec![false; pattern.len() + 1];
        for j in 1..=pattern.len() {
            next[j] = match pattern[j - 1] {
                '%' => next[j - 1] || reachable[j],
                '_' => reachable[j - 1],
                literal => reachable[j - 1] && literal == *character,
            };
        }
        reachable = next;
    }
    reachable[pattern.len()]
}
