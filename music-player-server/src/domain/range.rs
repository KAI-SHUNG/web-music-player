/// Parsed HTTP `Range` resolution for single-range byte serving (RFC 9110).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    /// Serve the entire file (`200 OK`).
    Full,
    /// Serve inclusive byte interval `[start, end]` (`206 Partial Content`).
    Partial { start: u64, end: u64 },
    /// Requested range is outside `[0, total_size)` (`416 Range Not Satisfiable`).
    Unsatisfiable,
}

/// Parses an HTTP `Range` header for a file of `total_size` bytes.
///
/// Matches legacy `server.py` + RFC 9110 + iOS CoreMedia (`bytes=0-1`):
/// - Empty or unsupported / multi-range headers degrade gracefully to `Full` (`200 OK`).
/// - Single valid `bytes=start-end`, `bytes=start-`, or `bytes=-suffix` returns `Partial`.
/// - Out-of-bounds or inverted ranges return `Unsatisfiable` (`416`).
pub fn parse_byte_range(header: Option<&str>, total_size: u64) -> ByteRange {
    let Some(raw) = header.map(str::trim).filter(|s| !s.is_empty()) else {
        return ByteRange::Full;
    };
    let Some(spec) = raw.strip_prefix("bytes=") else {
        return ByteRange::Full;
    };
    // Multi-range requests degrade to full 200 response.
    if spec.contains(',') {
        return ByteRange::Full;
    }
    let Some((first, last)) = spec.split_once('-') else {
        return ByteRange::Full;
    };
    if first.is_empty() && last.is_empty() {
        return ByteRange::Full;
    }
    if (!first.is_empty() && !first.bytes().all(|b| b.is_ascii_digit()))
        || (!last.is_empty() && !last.bytes().all(|b| b.is_ascii_digit()))
    {
        return ByteRange::Full;
    }

    if total_size == 0 {
        return ByteRange::Unsatisfiable;
    }

    let (start, end) = if !first.is_empty() {
        let Ok(s) = first.parse::<u64>() else {
            return ByteRange::Unsatisfiable;
        };
        let e = if last.is_empty() {
            total_size - 1
        } else {
            let Ok(parsed_end) = last.parse::<u64>() else {
                return ByteRange::Unsatisfiable;
            };
            parsed_end.min(total_size - 1)
        };
        (s, e)
    } else {
        // Suffix range: bytes=-N
        let Ok(suffix) = last.parse::<u64>() else {
            return ByteRange::Unsatisfiable;
        };
        if suffix == 0 {
            return ByteRange::Unsatisfiable;
        }
        let s = total_size.saturating_sub(suffix);
        (s, total_size - 1)
    };

    if start >= total_size || start > end {
        ByteRange::Unsatisfiable
    } else {
        ByteRange::Partial { start, end }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_ios_probe_suffix_open_ended_and_invalid_ranges() {
        // iOS CoreMedia initial probe
        assert_eq!(
            parse_byte_range(Some("bytes=0-1"), 10_000),
            ByteRange::Partial { start: 0, end: 1 }
        );
        // Open-ended
        assert_eq!(
            parse_byte_range(Some("bytes=500-"), 1000),
            ByteRange::Partial {
                start: 500,
                end: 999
            }
        );
        // Clamped end
        assert_eq!(
            parse_byte_range(Some("bytes=900-5000"), 1000),
            ByteRange::Partial {
                start: 900,
                end: 999
            }
        );
        // Suffix
        assert_eq!(
            parse_byte_range(Some("bytes=-100"), 1000),
            ByteRange::Partial {
                start: 900,
                end: 999
            }
        );
        // Out of bounds / inverted
        assert_eq!(
            parse_byte_range(Some("bytes=1000-1200"), 1000),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range(Some("bytes=500-400"), 1000),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_byte_range(Some("bytes=-0"), 1000),
            ByteRange::Unsatisfiable
        );
        // Multi-range degrades to Full
        assert_eq!(
            parse_byte_range(Some("bytes=0-1, 2-3"), 1000),
            ByteRange::Full
        );
    }
}
