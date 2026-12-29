//! Regular-expression search and replacement with the `regex` crate: finite
//! automata, so matching time is linear in the input and there is no catastrophic
//! backtracking. The syntax has no look-around and no backreferences.
//!
//! Bounds: input, pattern and replacement sizes; compiled program and lazy-DFA cache
//! sizes; nesting depth; number of groups; matches returned; output bytes.
use regex::{Captures, Regex, RegexBuilder};
use toolkit_common::{
    check_input, ToolkitError, REGEX_DFA_LIMIT, REGEX_MAX_GROUPS, REGEX_MAX_INPUT,
    REGEX_MAX_MATCHES, REGEX_MAX_OUTPUT, REGEX_MAX_PATTERN, REGEX_MAX_REPLACEMENT,
    REGEX_PROGRAM_LIMIT,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct Flags {
    pub case_insensitive: bool,
    pub multi_line: bool,
    pub dot_matches_new_line: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub group: u32,
    pub name: Option<String>,
    pub start: u32,
    pub end: u32,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub start: u32,
    pub end: u32,
    pub text: String,
    pub captures: Vec<Capture>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchList {
    pub matches: Vec<Match>,
    pub total: u32,
    pub truncated: bool,
    pub groups: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Literal,
    Expand,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    pub text: String,
    pub replacements: u32,
}

pub fn compile(pattern: &str, flags: Flags) -> Result<Regex, ToolkitError> {
    if pattern.len() > REGEX_MAX_PATTERN {
        return Err(ToolkitError::limit(format!(
            "Pattern is longer than {REGEX_MAX_PATTERN} bytes"
        )));
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(flags.case_insensitive)
        .multi_line(flags.multi_line)
        .dot_matches_new_line(flags.dot_matches_new_line)
        .size_limit(REGEX_PROGRAM_LIMIT)
        .dfa_size_limit(REGEX_DFA_LIMIT)
        .nest_limit(100)
        .build()
        .map_err(|e| match e {
            regex::Error::CompiledTooBig(limit) => ToolkitError::limit(format!(
                "Pattern compiles to more than {limit} bytes; simplify it"
            )),
            // The syntax error text points at the problem with a caret; keep it.
            other => ToolkitError::invalid(format!("Invalid pattern: {other}")),
        })?;
    let groups = re.captures_len() - 1;
    if groups > REGEX_MAX_GROUPS {
        return Err(ToolkitError::limit(format!(
            "Pattern has {groups} groups; maximum is {REGEX_MAX_GROUPS}"
        )));
    }
    Ok(re)
}

fn captures_of(re: &Regex, caps: &Captures) -> Vec<Capture> {
    re.capture_names()
        .enumerate()
        .skip(1)
        .filter_map(|(i, name)| {
            caps.get(i).map(|m| Capture {
                group: i as u32,
                name: name.map(String::from),
                start: m.start() as u32,
                end: m.end() as u32,
                text: m.as_str().to_string(),
            })
        })
        .collect()
}

pub fn find(
    input: &str,
    pattern: &str,
    flags: Flags,
    max_matches: u32,
) -> Result<MatchList, ToolkitError> {
    check_input(input.len(), REGEX_MAX_INPUT)?;
    if !(1..=REGEX_MAX_MATCHES).contains(&max_matches) {
        return Err(ToolkitError::invalid(format!(
            "max-matches must be 1..{REGEX_MAX_MATCHES}"
        )));
    }
    let re = compile(pattern, flags)?;
    let mut matches = Vec::new();
    let mut output = 0usize;
    for caps in re.captures_iter(input).take(max_matches as usize) {
        let whole = caps.get(0).expect("group 0 always participates");
        let captures = captures_of(&re, &caps);
        output += whole.len() + captures.iter().map(|c| c.text.len()).sum::<usize>();
        if output > REGEX_MAX_OUTPUT {
            return Err(ToolkitError::limit(format!(
                "Matched text exceeds {REGEX_MAX_OUTPUT} bytes; lower max-matches or use fewer groups"
            )));
        }
        matches.push(Match {
            start: whole.start() as u32,
            end: whole.end() as u32,
            text: whole.as_str().into(),
            captures,
        });
    }
    // When the list is full, count every match with the cheaper find_iter (no
    // capture extraction). One more linear pass; same iteration rules as above.
    let total = if matches.len() < max_matches as usize {
        matches.len()
    } else {
        re.find_iter(input).count()
    };
    Ok(MatchList {
        truncated: total > matches.len(),
        total: total as u32,
        groups: (re.captures_len() - 1) as u32,
        matches,
    })
}

pub fn replace(
    input: &str,
    pattern: &str,
    flags: Flags,
    replacement: &str,
    mode: Mode,
    max_replacements: u32,
) -> Result<Replaced, ToolkitError> {
    check_input(input.len(), REGEX_MAX_INPUT)?;
    if replacement.len() > REGEX_MAX_REPLACEMENT {
        return Err(ToolkitError::limit(format!(
            "Replacement is longer than {REGEX_MAX_REPLACEMENT} bytes"
        )));
    }
    let re = compile(pattern, flags)?;
    let limit = if max_replacements == 0 {
        usize::MAX
    } else {
        max_replacements as usize
    };
    let mut out = String::new();
    let mut last = 0;
    let mut count = 0u32;
    for caps in re.captures_iter(input).take(limit) {
        let m = caps.get(0).expect("group 0 always participates");
        out.push_str(&input[last..m.start()]);
        match mode {
            Mode::Literal => out.push_str(replacement),
            Mode::Expand => caps.expand(replacement, &mut out),
        }
        last = m.end();
        count += 1;
        if out.len() > REGEX_MAX_OUTPUT {
            return Err(ToolkitError::limit(format!(
                "Result exceeds {REGEX_MAX_OUTPUT} bytes"
            )));
        }
    }
    out.push_str(&input[last..]);
    if out.len() > REGEX_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "Result exceeds {REGEX_MAX_OUTPUT} bytes"
        )));
    }
    Ok(Replaced {
        text: out,
        replacements: count,
    })
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "regex" });
    use exports::api::{
        Capture, Guest, MatchList, RegexFlags, RegexMatch, ReplaceOptions, ReplaceResult,
        ReplacementMode, ToolkitError,
    };
    toolkit_common::wit_error!(exports::api);

    fn flags(f: RegexFlags) -> super::Flags {
        super::Flags {
            case_insensitive: f.case_insensitive,
            multi_line: f.multi_line,
            dot_matches_new_line: f.dot_matches_new_line,
        }
    }

    struct Component;
    impl Guest for Component {
        fn find(
            input: String,
            pattern: String,
            f: RegexFlags,
            max_matches: u32,
        ) -> Result<MatchList, ToolkitError> {
            let r = super::find(&input, &pattern, flags(f), max_matches)?;
            Ok(MatchList {
                matches: r
                    .matches
                    .into_iter()
                    .map(|m| RegexMatch {
                        start: m.start,
                        end: m.end,
                        text: m.text,
                        captures: m
                            .captures
                            .into_iter()
                            .map(|c| Capture {
                                group: c.group,
                                name: c.name,
                                start: c.start,
                                end: c.end,
                                text: c.text,
                            })
                            .collect(),
                    })
                    .collect(),
                total: r.total,
                truncated: r.truncated,
                groups: r.groups,
            })
        }
        fn replace(
            input: String,
            pattern: String,
            f: RegexFlags,
            replacement: String,
            options: ReplaceOptions,
        ) -> Result<ReplaceResult, ToolkitError> {
            let mode = match options.mode {
                ReplacementMode::Literal => super::Mode::Literal,
                ReplacementMode::Expand => super::Mode::Expand,
            };
            let r = super::replace(
                &input,
                &pattern,
                flags(f),
                &replacement,
                mode,
                options.max_replacements,
            )?;
            Ok(ReplaceResult {
                text: r.text,
                replacements: r.replacements,
            })
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_common::ErrorCode;

    const NONE: Flags = Flags {
        case_insensitive: false,
        multi_line: false,
        dot_matches_new_line: false,
    };

    #[test]
    fn unicode_byte_offsets_and_captures() {
        let input = "Grüße 2026-12-29, café 2027-01-02";
        let r = find(input, r"(?P<year>\d{4})-(\d{2})-(\d{2})", NONE, 10).unwrap();
        assert_eq!((r.total, r.truncated, r.groups), (2, false, 3));
        let m = &r.matches[0];
        // "Grüße " is 8 bytes (ü and ß are 2 bytes each).
        assert_eq!((m.start, m.end, m.text.as_str()), (8, 18, "2026-12-29"));
        assert_eq!(&input[m.start as usize..m.end as usize], m.text);
        assert_eq!(
            m.captures[0],
            Capture {
                group: 1,
                name: Some("year".into()),
                start: 8,
                end: 12,
                text: "2026".into()
            }
        );
        assert_eq!(m.captures[1].name, None);
        assert_eq!(find("Ü", "[[:alpha:]]+", NONE, 1).unwrap().total, 0); // POSIX classes are ASCII
        assert_eq!(find("Ü", r"\p{L}+", NONE, 1).unwrap().matches[0].end, 2);
    }

    #[test]
    fn optional_groups_and_flags() {
        let r = find("ab b", r"(a)?b", NONE, 10).unwrap();
        assert_eq!(r.matches[0].captures.len(), 1);
        assert!(r.matches[1].captures.is_empty()); // group 1 did not participate
        assert_eq!(
            find(
                "ABC",
                "abc",
                Flags {
                    case_insensitive: true,
                    ..NONE
                },
                1
            )
            .unwrap()
            .total,
            1
        );
        assert_eq!(find("a\nb", "^b", NONE, 1).unwrap().total, 0);
        assert_eq!(
            find(
                "a\nb",
                "^b",
                Flags {
                    multi_line: true,
                    ..NONE
                },
                1
            )
            .unwrap()
            .total,
            1
        );
        assert_eq!(
            find(
                "a\nb",
                "a.b",
                Flags {
                    dot_matches_new_line: true,
                    ..NONE
                },
                1
            )
            .unwrap()
            .total,
            1
        );
    }

    #[test]
    fn empty_matches_and_truncation() {
        // Zero-width matches never split a multi-byte character.
        let r = find("é😀", "", NONE, 10).unwrap();
        assert_eq!(
            r.matches.iter().map(|m| m.start).collect::<Vec<_>>(),
            [0, 2, 6]
        );
        let r = find("aaaa", "a", NONE, 2).unwrap();
        assert_eq!((r.matches.len(), r.total, r.truncated), (2, 4, true));
        let r = find("abc", "x*", NONE, 2).unwrap();
        assert_eq!((r.matches.len(), r.total, r.truncated), (2, 4, true));
        let r = find("abc", "x*", NONE, 4).unwrap();
        assert_eq!((r.total, r.truncated), (4, false));
        assert_eq!(
            find("", "x", NONE, 0).unwrap_err().code,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn replace_literal_vs_expand() {
        let input = "2026-12-29 and 2027-01-02";
        let p = r"(?P<y>\d{4})-(\d{2})-(\d{2})";
        let e = replace(input, p, NONE, "$3.$2.${y}", Mode::Expand, 0).unwrap();
        assert_eq!(
            (e.text.as_str(), e.replacements),
            ("29.12.2026 and 02.01.2027", 2)
        );
        let l = replace(input, p, NONE, "$3 costs $$5", Mode::Literal, 0).unwrap();
        assert_eq!(l.text, "$3 costs $$5 and $3 costs $$5");
        assert_eq!(
            replace(input, p, NONE, "$$", Mode::Expand, 1).unwrap().text,
            "$ and 2027-01-02"
        );
        assert_eq!(
            replace("a  b\t\tc", r"\s+", NONE, " ", Mode::Literal, 0)
                .unwrap()
                .text,
            "a b c"
        );
        assert_eq!(
            replace("é", "", NONE, "-", Mode::Literal, 0).unwrap().text,
            "-é-"
        );
    }

    #[test]
    fn errors_and_limits() {
        let e = find("x", "(unclosed", NONE, 1).unwrap_err();
        assert_eq!(e.code, ErrorCode::InvalidInput);
        assert!(e.message.contains("unclosed group"), "{}", e.message);
        assert_eq!(
            find("x", &"a".repeat(REGEX_MAX_PATTERN + 1), NONE, 1)
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        // Huge counted repetition: compiled-size limit, not hours of work.
        assert_eq!(
            find("x", r"\w{1000}{1000}", NONE, 1).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
        assert_eq!(
            find("x", &"(a)".repeat(REGEX_MAX_GROUPS + 1), NONE, 1)
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        assert!(find("x", r"(?<=a)b", NONE, 1).is_err()); // no look-behind
        assert!(find("x", r"(a)\1", NONE, 1).is_err()); // no backreferences
                                                        // Empty matches × long replacement would exceed the output cap.
        let input = "a".repeat(REGEX_MAX_INPUT / 4);
        let big = "x".repeat(REGEX_MAX_REPLACEMENT);
        assert_eq!(
            replace(&input, "", NONE, &big, Mode::Literal, 0)
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        assert_eq!(
            find(&"a".repeat(REGEX_MAX_INPUT + 1), "a", NONE, 1)
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
    }

    #[test]
    fn pathological_pattern_is_linear() {
        // (a+)+$ on "aaaa…!" takes exponential time in backtracking engines.
        let input = format!("{}!", "a".repeat(100_000));
        let r = find(&input, r"(a+)+$", NONE, 1).unwrap();
        assert_eq!(r.total, 0);
    }
}
