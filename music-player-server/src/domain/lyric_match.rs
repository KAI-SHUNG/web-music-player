/// Pure lyric filename matching preserving 100% of legacy `server.py::find_lyrics` priority:
/// 1. Candidate stems: `[track_stem]` plus iteratively stripping repeated `.mp3` suffixes.
/// 2. Literal exact filename match: `<stem>.lrc`
/// 3. Unique case-insensitive stem match: `candidate_stem.to_lowercase() == stem.to_lowercase()`
/// 4. Unique case-insensitive prefix match: `candidate_stem.to_lowercase().starts_with(stem.to_lowercase())`
///    (never guesses when multiple prefix candidates exist).
pub fn match_lyric_filename<'a>(track_stem: &str, lrc_filenames: &'a [String]) -> Option<&'a str> {
    if lrc_filenames.is_empty() || track_stem.is_empty() {
        return None;
    }

    let stems = candidate_stems(track_stem);

    for stem in &stems {
        let exact_target = format!("{stem}.lrc");
        if let Some(found) = lrc_filenames.iter().find(|name| **name == exact_target) {
            return Some(found.as_str());
        }

        let stem_lower = stem.to_lowercase();
        let exact_ci: Vec<&String> = lrc_filenames
            .iter()
            .filter(|name| strip_lrc_ext(name).to_lowercase() == stem_lower)
            .collect();
        if exact_ci.len() == 1 {
            return Some(exact_ci[0].as_str());
        }
    }

    for stem in &stems {
        let stem_lower = stem.to_lowercase();
        let prefix_matches: Vec<&String> = lrc_filenames
            .iter()
            .filter(|name| strip_lrc_ext(name).to_lowercase().starts_with(&stem_lower))
            .collect();
        if prefix_matches.len() == 1 {
            return Some(prefix_matches[0].as_str());
        }
    }

    None
}

fn candidate_stems(track_stem: &str) -> Vec<String> {
    let mut stems = vec![track_stem.to_string()];
    loop {
        let current = stems.last().expect("non-empty");
        let bytes = current.as_bytes();
        if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".mp3") {
            stems.push(current[..bytes.len() - 4].to_string());
        } else {
            break;
        }
    }
    stems
}

fn strip_lrc_ext(filename: &str) -> &str {
    let bytes = filename.as_bytes();
    if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".lrc") {
        &filename[..bytes.len() - 4]
    } else {
        filename
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_case_insensitive_prefix_and_double_mp3_suffix() {
        let files = vec![
            "晴天 - 周杰伦.lrc".to_string(),
            "Yellow.LRC".to_string(),
            "稻香翻译版.lrc".to_string(),
            "七里香A.lrc".to_string(),
            "七里香B.lrc".to_string(),
        ];

        assert_eq!(
            match_lyric_filename("晴天 - 周杰伦", &files),
            Some("晴天 - 周杰伦.lrc")
        );
        assert_eq!(
            match_lyric_filename("晴天 - 周杰伦.mp3", &files),
            Some("晴天 - 周杰伦.lrc")
        );
        assert_eq!(match_lyric_filename("yellow", &files), Some("Yellow.LRC"));
        assert_eq!(
            match_lyric_filename("稻香", &files),
            Some("稻香翻译版.lrc")
        );
        // Ambiguous prefix must not guess
        assert_eq!(match_lyric_filename("七里香", &files), None);
    }
}
