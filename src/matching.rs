use skim::fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) candidate: usize,
    score: i64,
    tie_break_score: u8,
    candidate_length: usize,
    pub(crate) indices: Vec<usize>,
}

pub(crate) fn parse_candidate_bytes(
    input: &[u8],
    separator: char,
    escape_newlines: bool,
) -> Vec<Candidate> {
    parse_candidates(&String::from_utf8_lossy(input), separator, escape_newlines)
}

pub(crate) fn parse_candidates(
    input: &str,
    separator: char,
    escape_newlines: bool,
) -> Vec<Candidate> {
    if escape_newlines && separator == '\n' {
        return parse_candidates_with_escaped_newlines(input);
    }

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

fn parse_candidates_with_escaped_newlines(input: &str) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let mut candidate = String::new();
    let mut candidate_is_open = false;
    let mut start = 0;

    for (newline, _) in input.match_indices('\n') {
        let mut line = &input[start..newline];
        if let Some(without_carriage_return) = line.strip_suffix('\r') {
            line = without_carriage_return;
        }

        if let Some(without_escape) = line.strip_suffix('\\') {
            candidate.push_str(without_escape);
            candidate.push('\n');
            candidate_is_open = true;
        } else {
            candidate.push_str(line);
            candidates.push(Candidate {
                text: std::mem::take(&mut candidate),
            });
            candidate_is_open = false;
        }
        start = newline + 1;
    }

    if start < input.len() {
        candidate.push_str(&input[start..]);
        candidate_is_open = true;
    }
    if candidate_is_open {
        candidates.push(Candidate { text: candidate });
    }
    candidates
}

pub(crate) fn fuzzy_matches(candidates: &[Candidate], query: &str, reverse: bool) -> Vec<Match> {
    let patterns: Vec<_> = query.split_whitespace().collect();
    if patterns.is_empty() {
        let mut matches: Vec<_> = candidates
            .iter()
            .enumerate()
            .map(|(candidate, _)| Match {
                candidate,
                score: 0,
                tie_break_score: 0,
                candidate_length: 0,
                indices: Vec::new(),
            })
            .collect();
        if reverse {
            matches.reverse();
        }
        return matches;
    }

    let matcher = SkimMatcherV2::default().smart_case();
    let mut matches: Vec<_> = candidates
        .iter()
        .enumerate()
        .filter_map(|(candidate, item)| {
            let mut total_score = 0i64;
            let mut all_indices = Vec::new();
            let mut pattern_spans = Vec::with_capacity(patterns.len());
            let mut starts_at_beginning = false;
            let mut ends_at_end = false;
            let candidate_length = item.text.chars().count();

            for (pattern_index, pattern) in patterns.iter().enumerate() {
                let (score, mut indices) = matcher.fuzzy_indices(&item.text, pattern)?;
                let first_index = indices.first().copied()?;
                let last_index = indices.last().copied()?;
                total_score = total_score.saturating_add(score);
                if pattern_index == 0 {
                    starts_at_beginning = first_index == 0;
                }
                if pattern_index + 1 == patterns.len() {
                    ends_at_end = Some(last_index) == candidate_length.checked_sub(1);
                }
                pattern_spans.push((first_index, last_index));
                all_indices.append(&mut indices);
            }

            pattern_spans.sort_unstable();
            let patterns_do_not_overlap = pattern_spans
                .windows(2)
                .all(|adjacent| adjacent[0].1 < adjacent[1].0);
            let tie_break_score =
                starts_at_beginning as u8 + ends_at_end as u8 + patterns_do_not_overlap as u8;
            all_indices.sort_unstable();
            all_indices.dedup();
            Some(Match {
                candidate,
                score: total_score,
                tie_break_score,
                candidate_length,
                indices: all_indices,
            })
        })
        .collect();

    sort_matches(&mut matches, reverse);
    matches
}

fn sort_matches(matches: &mut [Match], reverse: bool) {
    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.tie_break_score.cmp(&a.tie_break_score))
            .then_with(|| a.candidate_length.cmp(&b.candidate_length))
            .then_with(|| {
                if reverse {
                    b.candidate.cmp(&a.candidate)
                } else {
                    a.candidate.cmp(&b.candidate)
                }
            })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lf_and_crlf_without_inventing_a_final_candidate() {
        assert_eq!(
            parse_candidates("alpha\r\nbeta\n", '\n', false),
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
        let candidates = parse_candidates("alpha|beta\nline|gamma", '|', false);
        let texts: Vec<_> = candidates
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect();
        assert_eq!(texts, ["alpha", "beta\nline", "gamma"]);
    }

    #[test]
    fn empty_input_has_no_candidates() {
        assert!(parse_candidates("", '\n', false).is_empty());
    }

    #[test]
    fn escaped_newlines_join_physical_lines_into_candidates() {
        let candidates = parse_candidates(
            "first line\\\nsecond line\nnext\\\r\nrow\ntrailing\\\n",
            '\n',
            true,
        );

        assert_eq!(
            candidates,
            [
                Candidate {
                    text: "first line\nsecond line".into(),
                },
                Candidate {
                    text: "next\nrow".into(),
                },
                Candidate {
                    text: "trailing\n".into(),
                },
            ]
        );
    }

    #[test]
    fn escaped_newlines_are_opt_in() {
        assert_eq!(
            parse_candidates("first\\\nsecond\n", '\n', false),
            [
                Candidate {
                    text: "first\\".into(),
                },
                Candidate {
                    text: "second".into(),
                },
            ]
        );
    }

    #[test]
    fn invalid_utf8_is_replaced_during_candidate_parsing() {
        assert_eq!(
            parse_candidate_bytes(b"valid\ninv\x80alid\n", '\n', false),
            [
                Candidate {
                    text: "valid".into(),
                },
                Candidate {
                    text: "inv\u{fffd}alid".into(),
                },
            ]
        );
    }

    #[test]
    fn empty_query_preserves_input_order() {
        let candidates = parse_candidates("zeta\nalpha\nbeta\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "", false);
        let texts: Vec<_> = matches
            .iter()
            .map(|item| &candidates[item.candidate].text)
            .collect();
        assert_eq!(texts, ["zeta", "alpha", "beta"]);
    }

    #[test]
    fn empty_query_can_reverse_input_order() {
        let candidates = parse_candidates("zeta\nalpha\nbeta\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "", true);
        let texts: Vec<_> = matches
            .iter()
            .map(|item| &candidates[item.candidate].text)
            .collect();
        assert_eq!(texts, ["beta", "alpha", "zeta"]);
    }

    #[test]
    fn fuzzy_query_filters_and_returns_highlights() {
        let candidates = parse_candidates("Firefox\nFile Explorer\nTerminal\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "fx", false);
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
        let candidates = parse_candidates("alphabet\nalpha\nbeta\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "alp   bet", false);

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "alphabet");
        assert_eq!(matches[0].indices, [0, 1, 2, 5, 6, 7]);
    }

    #[test]
    fn every_space_separated_pattern_must_match() {
        let candidates = parse_candidates("red green blue\nred green\ngreen blue\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "red blue", false);

        assert_eq!(matches.len(), 1);
        assert_eq!(candidates[matches[0].candidate].text, "red green blue");
    }

    #[test]
    fn derives_boundary_and_overlap_tie_breakers_from_each_pattern() {
        let candidates = parse_candidates("abc\nabbc\nzabbcz\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "ab bc", false);
        let find = |text: &str| {
            matches
                .iter()
                .find(|found| candidates[found.candidate].text == text)
                .unwrap()
        };

        let overlapping = find("abc");
        assert_eq!(overlapping.tie_break_score, 2);

        let separated = find("abbc");
        assert_eq!(separated.tie_break_score, 3);

        let unaligned = find("zabbcz");
        assert_eq!(unaligned.tie_break_score, 1);
    }

    #[test]
    fn treats_interleaved_fuzzy_match_spans_as_overlapping() {
        let candidates = parse_candidates("abc\nacb\n", '\n', false);
        let matches = fuzzy_matches(&candidates, "ac b", false);
        let find = |text: &str| {
            matches
                .iter()
                .find(|found| candidates[found.candidate].text == text)
                .unwrap()
        };

        assert_eq!(find("abc").tie_break_score, 1);
        assert_eq!(find("acb").tie_break_score, 3);
    }

    #[test]
    fn uses_tie_break_bonuses_then_length_then_input_order() {
        let ranked = |candidate,
                      score,
                      starts_at_beginning,
                      ends_at_end,
                      patterns_do_not_overlap,
                      candidate_length| Match {
            candidate,
            score,
            tie_break_score: starts_at_beginning as u8
                + ends_at_end as u8
                + patterns_do_not_overlap as u8,
            candidate_length,
            indices: Vec::new(),
        };
        let mut matches = vec![
            ranked(0, 99, true, true, true, 1),
            ranked(1, 100, false, false, false, 100),
            ranked(2, 100, true, false, false, 2),
            ranked(3, 100, true, true, false, 20),
            ranked(4, 100, true, false, true, 10),
            ranked(5, 100, true, true, false, 10),
        ];

        sort_matches(&mut matches, false);

        assert_eq!(
            matches
                .iter()
                .map(|found| found.candidate)
                .collect::<Vec<_>>(),
            [4, 5, 3, 2, 1, 0]
        );
    }

    #[test]
    fn reverse_order_is_only_the_final_filter_tie_breaker() {
        let ranked = |candidate, score| Match {
            candidate,
            score,
            tie_break_score: 0,
            candidate_length: 10,
            indices: Vec::new(),
        };
        let mut matches = vec![ranked(0, 100), ranked(1, 99), ranked(2, 100)];

        sort_matches(&mut matches, true);

        assert_eq!(
            matches
                .iter()
                .map(|found| found.candidate)
                .collect::<Vec<_>>(),
            [2, 0, 1]
        );
    }
}
