use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sha2::{Digest, Sha256};

/// Extracts all inline `<script>...</script>` blocks (without `src=`) from `index.html`
/// and returns their `'sha256-...'` CSP hash tokens.
pub fn compute_inline_script_hashes(html: &str) -> Vec<String> {
    let mut hashes = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0usize;

    while let Some(rel_start) = lower[cursor..].find("<script") {
        let tag_start = cursor + rel_start;
        let Some(rel_gt) = lower[tag_start..].find('>') else {
            break;
        };
        let open_tag_end = tag_start + rel_gt + 1;
        let open_tag = &lower[tag_start..open_tag_end];

        let Some(rel_close) = lower[open_tag_end..].find("</script>") else {
            break;
        };
        let content_end = open_tag_end + rel_close;

        if !open_tag.contains("src=") {
            let body = &html[open_tag_end..content_end];
            if !body.is_empty() {
                let digest = Sha256::digest(body.as_bytes());
                hashes.push(format!("'sha256-{}'", STANDARD.encode(digest)));
            }
        }
        cursor = content_end + "</script>".len();
    }

    hashes
}

pub fn extract_origin(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .map(|r| ("https://", r))
        .or_else(|| url.strip_prefix("http://").map(|r| ("http://", r)))?;
    let host_port = rest.1.split('/').next()?;
    if host_port.is_empty() {
        return None;
    }
    Some(format!("{}{}", rest.0, host_port))
}

pub fn build_csp(
    script_hashes: &[String],
    api_base: &str,
    connect_extra: Option<&str>,
) -> String {
    let mut script_src = vec!["'self'".to_string(), "'wasm-unsafe-eval'".to_string()];
    script_src.extend(script_hashes.iter().cloned());

    let mut connect_src = vec!["'self'".to_string()];
    let mut media_src = vec!["'self'".to_string()];
    let mut img_src = vec!["'self'".to_string(), "data:".to_string()];

    if let Some(origin) = extract_origin(api_base) {
        if !connect_src.contains(&origin) {
            connect_src.push(origin.clone());
        }
        if !media_src.contains(&origin) {
            media_src.push(origin.clone());
        }
        if !img_src.contains(&origin) {
            img_src.push(origin);
        }
    }

    if let Some(extra) = connect_extra {
        for item in extra.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if !connect_src.iter().any(|c| c == item) {
                connect_src.push(item.to_string());
            }
        }
    }

    format!(
        "default-src 'self'; script-src {}; style-src 'self'; img-src {}; media-src {}; \
         connect-src {}; manifest-src 'self'; worker-src 'self'; \
         frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'",
        script_src.join(" "),
        img_src.join(" "),
        media_src.join(" "),
        connect_src.join(" "),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_strict_csp_with_media_and_img_origins() {
        let html = r#"<html><head><script src="/app.js"></script><script>var x=1;</script></head></html>"#;
        let hashes = compute_inline_script_hashes(html);
        assert_eq!(hashes.len(), 1);
        let csp = build_csp(&hashes, "https://api.music.example.com/api/v1", None);
        assert!(csp.contains("media-src 'self' https://api.music.example.com;"));
        assert!(csp.contains("img-src 'self' data: https://api.music.example.com;"));
        assert!(csp.contains("connect-src 'self' https://api.music.example.com;"));
        assert!(!csp.contains("unsafe-inline"));
    }
}
