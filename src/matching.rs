use skim::fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) candidate: usize,
    score: i64,
    pub(crate) indices: Vec<usize>,
}

pub(crate) fn parse_candidates(input: &str, separator: char) -> Vec<Candidate> {
    input
        .split_terminator(separator)
        .map(|line| Candidate {
            text: if separator == '\n' {
                line.strip_suffix('\r').unwrap_or(line)
            } else {
                line
            }
            .to_owned(),
        })
        .collect()
}

pub(crate) fn fuzzy_matches(candidates: &[Candidate], query: &str) -> Vec<Match> {
    let patterns: Vec<_> = query.split_whitespace().collect();
    if patterns.is_empty() {
        return candidates
            .iter()
            .enumerate()
            .map(|(candidate, _)| Match {
                candidate,
                score: 0,
                indices: Vec::new(),
            })
            .collect();
    }

    let matcher = SkimMatcherV2::default().smart_case();
    let mut matches: Vec<_> = candidates
        .iter()
        .enumerate()
        .filter_map(|(candidate, item)| {
            let mut total_score = 0i64;
            let mut all_indices = Vec::new();

            for pattern in &patterns {
                let (score, mut indices) = matcher.fuzzy_indices(&item.text, pattern)?;
                total_score = total_score.saturating_add(score);
                all_indices.append(&mut indices);
            }

            all_indices.sort_unstable();
            all_indices.dedup();
            Some(Match {
                candidate,
                score: total_score,
                indices: all_indices,
            })
        })
        .collect();

    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.candidate.cmp(&b.candidate))
    });
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lf_and_crlf_without_inventing_a_final_candidate() {
        assert_eq!(
            parse_candidates("alpha\r\nbeta\n", '\n'),
            vec![
                Candidate {
                    text: "alpha".into()
                },
                Candidate {
                    text: "beta".into()
                },
            ]
        );
    }

    #[test]
    fn parses_candidates_with_a_custom_separator() {
        let candidates = parse_candidates("alpha|beta\nline|gamma", '|');
        let texts: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect();
        assert_eq!(texts, ["alpha", "beta\nline", "gamma"]);
    }

    #[test]
    fn empty_input_has_no_candidates() {
        assert!(parse_candidates("", '\n').is_empty());
    }

    #[test]
    fn empty_query_preserves_input_order() {
        let candidates = parse_candidates("zeta\nalpha\nbeta\n", '\n');
        let matches = fuzzy_matches(&candidates, "");
        let texts: Vec<_> = matches
            .iter()
            .map(|item| &candidates[item.candidate].text)
            .collect();
        assert_eq!(texts, ["zeta", "alpha", "beta"]);
    }

    #[test]
    fn fuzzy_query_filters_and_returns_highlights() {
        let candidates = parse_candidates("Firefox\nFile Explorer\nTerminal\n", '\n');
        let matches = fuzzy_matches(&candidates, "fx");
        assert!(!matches.is_empty());
        assert!(matches.iter().all(|item| !item.indices.is_empty()));
        assert!(
            matches
                .iter()
                .all(|item| candidates[item.candidate].text.to_lowercase().contains('f'))
        );
    }

    #[test]
    fn space_separated_patterns_match_independently() {
        let candidates = parse_candidates("alphabet\nalpha\nbeta\n", '\n');
        let matches = fuzzy_matches(&candidates, "alp   bet");

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "alphabet");
        assert_eq!(matches[0].indices, [0, 1, 2, 5, 6, 7]);
    }

    #[test]
    fn every_space_separated_pattern_must_match() {
        let candidates = parse_candidates("red green blue\nred green\ngreen blue\n", '\n');
        let matches = fuzzy_matches(&candidates, "red blue");

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "red green blue");
    }
}
