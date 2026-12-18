/// Computes a display title from a filename when audio tags do not contain a title.
pub fn fallback_title_from_filename(file_name: &str) -> String {
    let stem = match file_name.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s,
        _ => file_name,
    };
    let trimmed = stem.trim();
    if trimmed.is_empty() {
        file_name.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_clean_stem_title() {
        assert_eq!(
            fallback_title_from_filename("晴天 - 周杰伦.mp3"),
            "晴天 - 周杰伦"
        );
        assert_eq!(fallback_title_from_filename("noext"), "noext");
    }
}
