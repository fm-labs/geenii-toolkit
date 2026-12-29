//! Unicode-aware text processing.
use std::collections::BTreeMap;
use toolkit_common::{check_input, ToolkitError, TEXT_MAX_BYTES, TOP_MAX};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, PartialEq, Eq)]
pub struct WordCount {
    pub word: String,
    pub count: u32,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Analysis {
    pub bytes: u32,
    pub scalars: u32,
    pub graphemes: u32,
    pub words: u32,
    pub lines: u32,
    pub unique_words: u32,
    pub top_words: Vec<WordCount>,
}
#[derive(Clone, Copy, Debug)]
pub enum Normalization {
    Nfc,
    Nfkc,
}

pub fn analyze(input: &str, top: u32) -> Result<Analysis, ToolkitError> {
    check_input(input.len(), TEXT_MAX_BYTES)?;
    if top > TOP_MAX {
        return Err(ToolkitError::invalid(format!(
            "top must be between 0 and {TOP_MAX}"
        )));
    }
    let mut frequency = BTreeMap::<String, u32>::new();
    let mut words = 0u32;
    for word in input.unicode_words() {
        words += 1;
        // NFC + Unicode lowercase, not language-specific stemming or full casefold.
        let key: String = word.to_lowercase().nfc().collect();
        *frequency.entry(key).or_default() += 1;
    }
    let unique_words = frequency.len() as u32;
    let mut top_words: Vec<_> = frequency
        .into_iter()
        .map(|(word, count)| WordCount { word, count })
        .collect();
    top_words.sort_unstable_by(|a, b| b.count.cmp(&a.count).then(a.word.cmp(&b.word)));
    top_words.truncate(top as usize);
    Ok(Analysis {
        bytes: input.len() as u32,
        scalars: input.chars().count() as u32,
        graphemes: input.graphemes(true).count() as u32,
        words,
        lines: input.lines().count() as u32,
        unique_words,
        top_words,
    })
}

pub fn normalize(input: &str, form: Normalization) -> Result<String, ToolkitError> {
    check_input(input.len(), TEXT_MAX_BYTES)?;
    // Bound the normalized output too (compatibility characters can expand).
    let chars: Box<dyn Iterator<Item = char> + '_> = match form {
        Normalization::Nfc => Box::new(input.nfc()),
        Normalization::Nfkc => Box::new(input.nfkc()),
    };
    let mut output = String::new();
    for ch in chars {
        if output.len() + ch.len_utf8() > TEXT_MAX_BYTES {
            return Err(ToolkitError::limit(format!(
                "Normalized output exceeds {TEXT_MAX_BYTES} bytes"
            )));
        }
        output.push(ch);
    }
    Ok(output)
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "text" });
    use exports::api::{Analysis, Guest, Normalization, ToolkitError, WordCount};
    toolkit_common::wit_error!(exports::api);

    struct Component;
    impl Guest for Component {
        fn analyze(input: String, top: u32) -> Result<Analysis, ToolkitError> {
            let a = super::analyze(&input, top)?;
            Ok(Analysis {
                bytes: a.bytes,
                scalars: a.scalars,
                graphemes: a.graphemes,
                words: a.words,
                lines: a.lines,
                unique_words: a.unique_words,
                top_words: a
                    .top_words
                    .into_iter()
                    .map(|w| WordCount {
                        word: w.word,
                        count: w.count,
                    })
                    .collect(),
            })
        }
        fn normalize(input: String, form: Normalization) -> Result<String, ToolkitError> {
            Ok(super::normalize(
                &input,
                match form {
                    Normalization::Nfc => super::Normalization::Nfc,
                    Normalization::Nfkc => super::Normalization::Nfkc,
                },
            )?)
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_counts_and_order() {
        let a = analyze("Café cafe\u{301} Rust rust!\n👩‍💻", 10).unwrap();
        assert_eq!(a.words, 4);
        assert_eq!(a.unique_words, 2);
        assert_eq!(a.lines, 2);
        assert_eq!(a.top_words[0].word, "café");
        assert_eq!(a.top_words[0].count, 2);
        assert!(a.graphemes < a.scalars);
    }
    #[test]
    fn normalization() {
        assert_eq!(normalize("e\u{301}", Normalization::Nfc).unwrap(), "é");
        assert_eq!(normalize("ＡＢＣ ①", Normalization::Nfkc).unwrap(), "ABC 1");
    }
    #[test]
    fn empty_and_limits() {
        let a = analyze("", 0).unwrap();
        assert_eq!((a.words, a.lines), (0, 0));
        assert!(a.top_words.is_empty());
        use toolkit_common::ErrorCode;
        assert_eq!(
            analyze("hello", TOP_MAX + 1).unwrap_err().code,
            ErrorCode::InvalidInput
        );
        assert_eq!(
            analyze(&"a".repeat(TEXT_MAX_BYTES + 1), 0)
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        // NFKC can expand (U+FDFA is 3 bytes and becomes 33): the output cap applies.
        let expanding = "\u{FDFA}".repeat(TEXT_MAX_BYTES / 3);
        assert_eq!(
            normalize(&expanding, Normalization::Nfkc).unwrap_err().code,
            ErrorCode::LimitExceeded
        );
    }
}
