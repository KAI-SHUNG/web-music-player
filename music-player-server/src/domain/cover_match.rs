pub const COVER_IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];
pub const FOLDER_COVER_STEMS: &[&str] = &["cover", "folder"];

pub fn is_cover_image_filename(name: &str) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    COVER_IMAGE_EXTS
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
}

/// Pure matching for sidecar cover image (`<stem>.(jpg|jpeg|png|webp)`).
pub fn match_sidecar_cover<'a>(track_stem: &str, image_filenames: &'a [String]) -> Option<&'a str> {
    if track_stem.is_empty() {
        return None;
    }
    let stem_lower = track_stem.to_lowercase();
    for ext in COVER_IMAGE_EXTS {
        let target = format!("{stem_lower}.{ext}");
        if let Some(found) = image_filenames
            .iter()
            .find(|name| name.to_lowercase() == target)
        {
            return Some(found.as_str());
        }
    }
    None
}

/// Pure matching for album subfolder cover (`cover.*` or `folder.*`).
pub fn match_folder_cover(image_filenames: &[String]) -> Option<&str> {
    for stem in FOLDER_COVER_STEMS {
        for ext in COVER_IMAGE_EXTS {
            let target = format!("{stem}.{ext}");
            if let Some(found) = image_filenames
                .iter()
                .find(|name| name.to_lowercase() == target)
            {
                return Some(found.as_str());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_sidecar_and_folder_covers() {
        let imgs = vec![
            "Folder.PNG".to_string(),
            "晴天.JPG".to_string(),
            "notes.txt".to_string(),
        ];
        assert!(is_cover_image_filename("晴天.JPG"));
        assert!(!is_cover_image_filename("notes.txt"));
        assert_eq!(match_sidecar_cover("晴天", &imgs), Some("晴天.JPG"));
        assert_eq!(match_folder_cover(&imgs), Some("Folder.PNG"));
    }
}
