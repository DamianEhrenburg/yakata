#[derive(Debug, Clone, PartialEq)]
pub enum DescriptionPart {
    Text(String),
    Bold(String),
    Italic(String),
    Link { label: String, url: String },
    Spoiler(Vec<DescriptionPart>),
}
pub fn parse_description(description: String) -> Vec<DescriptionPart> {
    fn find_matching_spoiler_end(after_open: &str) -> Option<usize> {
        let mut depth = 1usize;
        let mut pos = 0usize;
        while pos < after_open.len() {
            let slice = &after_open[pos..];
            let next_open = slice.find("[spoiler]");
            let next_close = slice.find("[/spoiler]");
            match (next_open, next_close) {
                (_, None) => return None,
                (Some(open_rel), Some(close_rel)) if open_rel < close_rel => {
                    depth += 1;
                    pos += open_rel + "[spoiler]".len();
                }
                (_, Some(close_rel)) => {
                    depth -= 1;
                    let close_abs = pos + close_rel;
                    if depth == 0 {
                        return Some(close_abs);
                    }
                    pos = close_abs + "[/spoiler]".len();
                }
            }
        }
        None
    }

    let mut parts = Vec::new();
    let mut remaining = description.as_str();
    while !remaining.is_empty() {
        if let Some(rest) = remaining.strip_prefix("[b]")
            && let Some(end_index) = rest.find("[/b]")
        {
            let bold_text = rest[..end_index].to_string();
            parts.push(DescriptionPart::Bold(bold_text));
            remaining = &rest[end_index + "[/b]".len()..];
            continue;
        }
        if let Some(rest) = remaining.strip_prefix("[i]")
            && let Some(end_index) = rest.find("[/i]")
        {
            let italic_text = rest[..end_index].to_string();
            parts.push(DescriptionPart::Italic(italic_text));
            remaining = &rest[end_index + "[/i]".len()..];
            continue;
        }
        if let Some(rest) = remaining.strip_prefix("[url=")
            && let Some(close_bracket_index) = rest.find("]")
        {
            let url = rest[..close_bracket_index].to_string();
            let after_open_tag = &rest[close_bracket_index + 1..];
            if let Some(end_index) = after_open_tag.find("[/url]") {
                let label = after_open_tag[..end_index].to_string();
                if url.starts_with("http://") || url.starts_with("https://") {
                    parts.push(DescriptionPart::Link { label, url });
                } else {
                    parts.push(DescriptionPart::Text(label));
                }
                remaining = &after_open_tag[end_index + "[/url]".len()..];
                continue;
            }
        }
        if let Some(rest) = remaining.strip_prefix("[spoiler]")
            && let Some(end_index) = find_matching_spoiler_end(rest)
        {
            let spoiler_text = rest[..end_index].to_string();
            let spoiler_parts = parse_description(spoiler_text);
            parts.push(DescriptionPart::Spoiler(spoiler_parts));
            remaining = &rest[end_index + "[/spoiler]".len()..];
            continue;
        }
        let next_tag_index = remaining.find("[").unwrap_or(remaining.len());
        let plain_text = if next_tag_index == 0 {
            remaining[..1].to_string()
        } else {
            remaining[..next_tag_index].to_string()
        };
        let plain_text_len = plain_text.len();
        parts.push(DescriptionPart::Text(plain_text));
        remaining = &remaining[plain_text_len..];
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text() {
        let parts = parse_description("Simple description without markup".to_string());
        assert_eq!(
            parts,
            vec![DescriptionPart::Text("Simple description without markup".to_string())]
        );
    }

    #[test]
    fn test_bold_and_italic() {
        let parts = parse_description("[b]Bold text[/b] and [i]italic text[/i]".to_string());
        assert_eq!(
            parts,
            vec![
                DescriptionPart::Bold("Bold text".to_string()),
                DescriptionPart::Text(" and ".to_string()),
                DescriptionPart::Italic("italic text".to_string()),
            ]
        );
    }

    #[test]
    fn test_url_parsing() {
        let parts = parse_description("Visit [url=https://vndb.org/v1]VNDB[/url] now".to_string());
        assert_eq!(
            parts,
            vec![
                DescriptionPart::Text("Visit ".to_string()),
                DescriptionPart::Link {
                    label: "VNDB".to_string(),
                    url: "https://vndb.org/v1".to_string(),
                },
                DescriptionPart::Text(" now".to_string()),
            ]
        );

        let unsafe_parts = parse_description("Danger [url=javascript:alert(1)]Click[/url] here".to_string());
        assert_eq!(
            unsafe_parts,
            vec![
                DescriptionPart::Text("Danger ".to_string()),
                DescriptionPart::Text("Click".to_string()),
                DescriptionPart::Text(" here".to_string()),
            ]
        );
    }

    #[test]
    fn test_spoiler_block() {
        let parts = parse_description("Intro [spoiler]Secret revelation[/spoiler]".to_string());
        assert_eq!(
            parts,
            vec![
                DescriptionPart::Text("Intro ".to_string()),
                DescriptionPart::Spoiler(vec![DescriptionPart::Text("Secret revelation".to_string())]),
            ]
        );
    }

    #[test]
    fn test_nested_spoiler_markup() {
        let parts = parse_description("[spoiler]Critical [b]plot[/b] point[/spoiler]".to_string());
        assert_eq!(
            parts,
            vec![DescriptionPart::Spoiler(vec![
                DescriptionPart::Text("Critical ".to_string()),
                DescriptionPart::Bold("plot".to_string()),
                DescriptionPart::Text(" point".to_string()),
            ])]
        );

        let deep = parse_description("[spoiler]outer [spoiler]inner[/spoiler] tail[/spoiler]".to_string());
        assert_eq!(
            deep,
            vec![DescriptionPart::Spoiler(vec![
                DescriptionPart::Text("outer ".to_string()),
                DescriptionPart::Spoiler(vec![DescriptionPart::Text("inner".to_string())]),
                DescriptionPart::Text(" tail".to_string()),
            ])]
        );
    }

    #[test]
    fn test_unclosed_tags_and_brackets() {
        let cases = vec![
            "[b]unclosed",
            "[url=https://vndb.org/v1]no end",
            "a [ b",
        ];
        for input in cases {
            let parts = parse_description(input.to_string());
            let mut extracted = String::new();
            for part in parts {
                match part {
                    DescriptionPart::Text(s) => extracted.push_str(&s),
                    DescriptionPart::Bold(s) => extracted.push_str(&s),
                    DescriptionPart::Italic(s) => extracted.push_str(&s),
                    DescriptionPart::Link { label, .. } => extracted.push_str(&label),
                    DescriptionPart::Spoiler(_) => {}
                }
            }
            assert_eq!(extracted, input);
        }
    }
}
