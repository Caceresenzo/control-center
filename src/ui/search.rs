//! Typo-tolerant search.

/// To show in empty search fields.
pub const HINT: &str = "Search (typos allowed)";

/// How well `query` matches some part of `name`, from 0 (excluded) to 1 (exactly).
/// One typo is tolerated for every three characters.
pub fn score(query: &str, name: &str) -> f32 {
    let query: Vec<char> = query.trim().to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    if query.is_empty() {
        return 1.0;
    }
    let typos = typos(&query, &name);
    if typos > query.len() / 3 {
        return 0.0;
    }
    1.0 - typos as f32 / query.len() as f32
}

/// Keeps the items with a score, best first. Equal ones stay in the same order.
pub fn filter<T>(items: Vec<T>, score: impl Fn(&T) -> f32) -> Vec<T> {
    let mut scored: Vec<(f32, T)> = items.into_iter().map(|item| (score(&item), item)).collect();
    scored.retain(|(score, _)| *score > 0.0);
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().map(|(_, item)| item).collect()
}

/// Fewest insertions, deletions, substitutions and swaps of neighbours turning `query` into
/// any substring of `name`.
fn typos(query: &[char], name: &[char]) -> usize {
    // One row per character of the query. The first is all zeros: a match may start anywhere.
    let mut before_previous = Vec::new();
    let mut previous = vec![0; name.len() + 1];
    for (i, &wanted) in query.iter().enumerate() {
        let mut current = vec![i + 1; name.len() + 1];
        for (j, &found) in name.iter().enumerate() {
            let substituted = previous[j] + usize::from(wanted != found);
            current[j + 1] = substituted.min(previous[j + 1] + 1).min(current[j] + 1);
            if i > 0 && j > 0 && wanted == name[j - 1] && query[i - 1] == found {
                let swapped: usize = before_previous[j - 1];
                current[j + 1] = current[j + 1].min(swapped + 1);
            }
        }
        before_previous = std::mem::replace(&mut previous, current);
    }
    // And end anywhere.
    previous.into_iter().min().unwrap_or(query.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_parts_match_fully() {
        for query in ["", "chrome", "CHROME", "rom", " chrome.exe "] {
            assert_eq!(score(query, "chrome.exe"), 1.0, "{query}");
        }
    }

    #[test]
    fn typos_are_found_with_a_lower_score() {
        for query in ["chorme", "chrme", "chroome", "chrone", "firfeox", "discrod"] {
            let name = ["chrome.exe", "firefox.exe", "Discord.exe"]
                .into_iter()
                .max_by(|a, b| score(query, a).total_cmp(&score(query, b)))
                .unwrap();
            let score = score(query, name);
            assert!(score > 0.5 && score < 1.0, "{query} scored {score}");
            assert_eq!(name.to_lowercase().chars().next(), query.chars().next());
        }
    }

    #[test]
    fn unrelated_names_are_excluded() {
        assert_eq!(score("chrome", "explorer.exe"), 0.0);
        assert_eq!(score("firefox", "svchost.exe"), 0.0);
        // Too short to guess.
        assert_eq!(score("xy", "chrome.exe"), 0.0);
    }

    #[test]
    fn best_matches_come_first() {
        let names = vec!["cherry.exe", "b-chrome.exe", "explorer.exe", "chrome.exe"];
        let found = |query: &str| filter(names.clone(), |name| score(query, name));
        assert_eq!(found("chrome"), ["b-chrome.exe", "chrome.exe"]);
        assert_eq!(found("cherry"), ["cherry.exe"]);
        assert_eq!(found(""), names);
    }
}
