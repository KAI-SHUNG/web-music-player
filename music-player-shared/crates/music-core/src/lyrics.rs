use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    /// Start time in seconds (after applying `[offset:ms]`).
    pub time_secs: f64,
    /// Full display text (same-timestamp translation lines joined by `\n`).
    pub text: String,
    /// Primary (first) line at this timestamp.
    pub primary_text: String,
    /// Optional secondary/translation lines joined by `\n`.
    pub secondary_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LyricDocument {
    Empty,
    Plain(String),
    Timed(Vec<LyricLine>),
}

impl LyricDocument {
    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty)
    }

    pub fn timed_lines(&self) -> &[LyricLine] {
        match self {
            Self::Timed(lines) => lines,
            _ => &[],
        }
    }

    /// Binary search for the active lyric line index at `position_secs`.
    /// Returns `None` before the first timestamp or for non-timed documents.
    pub fn active_index(&self, position_secs: f64) -> Option<usize> {
        let lines = self.timed_lines();
        if lines.is_empty() || !position_secs.is_finite() {
            return None;
        }
        let idx = lines.partition_point(|line| line.time_secs <= position_secs);
        idx.checked_sub(1)
    }

    pub fn active_line(&self, position_secs: f64) -> Option<&LyricLine> {
        let idx = self.active_index(position_secs)?;
        self.timed_lines().get(idx)
    }
}

/// Visual font-size emphasis delta in pixels matching the existing player spec:
/// active line `+4px`, immediate neighbors `+1px`, others `0px`.
pub fn lyric_emphasis_px(line_index: usize, active_index: Option<usize>) -> u8 {
    let Some(active) = active_index else {
        return 0;
    };
    match line_index.abs_diff(active) {
        0 => 4,
        1 => 1,
        _ => 0,
    }
}

/// Zero-regex LRC parser preserving all legacy behavior:
/// - Strips UTF-8 BOM
/// - Applies `[offset:±ms]`
/// - Supports multiple timestamps per line (`[mm:ss]`, `[mm:ss.xx]`, `[mm:ss:xx]`, 1-3 fractional digits)
/// - Strips inline karaoke `<mm:ss.xx>` tags
/// - Merges identical timestamps into multiline translations (deduplicated)
/// - Ignores metadata tags (`[ti:]`, `[ar:]`, etc.) and falls back to `Plain` when untimed
pub fn parse_lrc(raw: &str) -> LyricDocument {
    let text = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let offset_ms = find_offset_ms(text);

    // Key by integer millisecond timestamp for deterministic grouping and sorting.
    let mut groups: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut plain: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let (stamps_ms, remainder) = extract_timestamps(line);
        let words = strip_inline_karaoke_tags(&remainder).trim().to_string();

        if !stamps_ms.is_empty() {
            for raw_ms in stamps_ms {
                let effective_ms = raw_ms - offset_ms;
                let entry = groups.entry(effective_ms).or_default();
                if !words.is_empty() && !entry.iter().any(|existing| existing == &words) {
                    entry.push(words.clone());
                }
            }
        } else if !words.is_empty() && !is_metadata_tag_line(&words) {
            plain.push(words);
        }
    }

    if !groups.is_empty() {
        let lines = groups
            .into_iter()
            .map(|(ms, words)| {
                let primary_text = words.first().cloned().unwrap_or_default();
                let secondary_text = if words.len() > 1 {
                    Some(words[1..].join("\n"))
                } else {
                    None
                };
                LyricLine {
                    time_secs: (ms as f64) / 1000.0,
                    text: words.join("\n"),
                    primary_text,
                    secondary_text,
                }
            })
            .collect();
        LyricDocument::Timed(lines)
    } else if !plain.is_empty() {
        LyricDocument::Plain(plain.join("\n"))
    } else {
        LyricDocument::Empty
    }
}

fn find_offset_ms(text: &str) -> i64 {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(close_rel) = text[i + 1..].find(']') {
                let inner = &text[i + 1..i + 1 + close_rel];
                if let Some((tag, val)) = inner.split_once(':') {
                    if tag.eq_ignore_ascii_case("offset") {
                        if let Ok(ms) = val.trim().parse::<i64>() {
                            return ms;
                        }
                    }
                }
                i += close_rel + 2;
                continue;
            }
        }
        i += 1;
    }
    0
}

fn extract_timestamps(line: &str) -> (Vec<i64>, String) {
    let mut stamps = Vec::new();
    let mut remainder = String::with_capacity(line.len());
    let mut cursor = 0;

    while cursor < line.len() {
        let slice = &line[cursor..];
        if let Some(open_rel) = slice.find('[') {
            remainder.push_str(&slice[..open_rel]);
            let after_open = cursor + open_rel + 1;
            if let Some(close_rel) = line[after_open..].find(']') {
                let token = &line[after_open..after_open + close_rel];
                if let Some(ms) = parse_timestamp_token(token) {
                    stamps.push(ms);
                    cursor = after_open + close_rel + 1;
                    continue;
                }
            }
            // Not a valid timestamp tag; keep literal '[' and advance by 1 byte.
            remainder.push('[');
            cursor = after_open;
        } else {
            remainder.push_str(slice);
            break;
        }
    }

    (stamps, remainder)
}

/// Parses `mm:ss`, `mm:ss.xx`, `mm:ss.xxx`, or `mm:ss:xx` into milliseconds.
fn parse_timestamp_token(token: &str) -> Option<i64> {
    let (min_str, rest) = token.split_once(':')?;
    if min_str.is_empty() || min_str.len() > 3 || !min_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes: i64 = min_str.parse().ok()?;

    let (sec_str, frac_str) = if let Some((s, f)) = rest.split_once('.') {
        (s, Some(f))
    } else if let Some((s, f)) = rest.split_once(':') {
        (s, Some(f))
    } else {
        (rest, None)
    };

    if sec_str.is_empty() || sec_str.len() > 2 || !sec_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds: i64 = sec_str.parse().ok()?;
    if seconds >= 60 {
        return None;
    }

    let millis = match frac_str {
        None => 0,
        Some(f) => {
            if f.is_empty() || f.len() > 3 || !f.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let raw: i64 = f.parse().ok()?;
            match f.len() {
                1 => raw * 100,
                2 => raw * 10,
                3 => raw,
                _ => return None,
            }
        }
    };

    Some((minutes * 60 + seconds) * 1000 + millis)
}

fn strip_inline_karaoke_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;

    while cursor < input.len() {
        let slice = &input[cursor..];
        if let Some(open_rel) = slice.find('<') {
            out.push_str(&slice[..open_rel]);
            let after_open = cursor + open_rel + 1;
            if let Some(close_rel) = input[after_open..].find('>') {
                let token = &input[after_open..after_open + close_rel];
                if parse_timestamp_token(token).is_some() {
                    cursor = after_open + close_rel + 1;
                    continue;
                }
            }
            out.push('<');
            cursor = after_open;
        } else {
            out.push_str(slice);
            break;
        }
    }

    out
}

fn is_metadata_tag_line(trimmed: &str) -> bool {
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return false;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let Some((key, _)) = inner.split_once(':') else {
        return false;
    };
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multi_stamps_translations_offset_and_karaoke_tags() {
        let lrc = "\u{FEFF}[ti:晴天]\n[offset:500]\n[00:01.00][00:10.50]<00:01.00>故事的小黄花\n[00:10.50]The little yellow flower\n[00:10.50]The little yellow flower\n";
        let doc = parse_lrc(lrc);
        let lines = doc.timed_lines();
        assert_eq!(lines.len(), 2);

        // 1.00s - 0.50s = 0.50s
        assert!((lines[0].time_secs - 0.5).abs() < 1e-6);
        assert_eq!(lines[0].primary_text, "故事的小黄花");
        assert_eq!(lines[0].secondary_text, None);

        // 10.50s - 0.50s = 10.00s, deduplicated translation merged
        assert!((lines[1].time_secs - 10.0).abs() < 1e-6);
        assert_eq!(lines[1].primary_text, "故事的小黄花");
        assert_eq!(
            lines[1].secondary_text.as_deref(),
            Some("The little yellow flower")
        );
        assert_eq!(lines[1].text, "故事的小黄花\nThe little yellow flower");

        assert_eq!(doc.active_index(0.2), None);
        assert_eq!(doc.active_index(0.5), Some(0));
        assert_eq!(doc.active_index(9.99), Some(0));
        assert_eq!(doc.active_index(10.0), Some(1));
    }

    #[test]
    fn falls_back_to_plain_text_when_untimed() {
        let raw = "[ar:Singer]\nFirst line\nSecond line\n";
        assert_eq!(
            parse_lrc(raw),
            LyricDocument::Plain("First line\nSecond line".into())
        );
    }

    #[test]
    fn computes_emphasis_gradient() {
        assert_eq!(lyric_emphasis_px(2, None), 0);
        assert_eq!(lyric_emphasis_px(2, Some(2)), 4);
        assert_eq!(lyric_emphasis_px(1, Some(2)), 1);
        assert_eq!(lyric_emphasis_px(3, Some(2)), 1);
        assert_eq!(lyric_emphasis_px(0, Some(2)), 0);
        assert_eq!(lyric_emphasis_px(4, Some(2)), 0);
    }
}
