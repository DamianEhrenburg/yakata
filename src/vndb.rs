use crate::models::{is_nsfw_tag_or_keyword, is_nsfw_title};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Duration;

pub fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("yakata/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

pub fn parse_vndb_id(query: &str) -> Option<String> {
    let trimmed = query.trim();
    if (trimmed.starts_with('v') || trimmed.starts_with('V'))
        && trimmed.len() > 1
        && trimmed[1..].chars().all(|c| c.is_ascii_digit())
    {
        Some(trimmed.to_ascii_lowercase())
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbTag {
    pub name: String,
    #[serde(default)]
    pub rating: f32,
    #[serde(default)]
    pub spoiler: u8,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbDeveloper {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbSearchResult {
    pub id: String,
    pub title: String,
    pub image: Option<VndbImage>,
    pub description: Option<String>,
    pub released: Option<String>,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default)]
    pub length_minutes: Option<u32>,
    #[serde(default)]
    pub developers: Vec<VndbDeveloper>,
    #[serde(default)]
    pub tags: Vec<VndbTag>,
}

pub fn format_vndb_developers(developers: &[VndbDeveloper]) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for dev in developers {
        let trimmed = dev.name.trim();
        if !trimmed.is_empty() && !names.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
            names.push(trimmed.to_string());
        }
    }
    if names.is_empty() {
        None
    } else {
        Some(names.join(", "))
    }
}

pub fn is_vndb_result_nsfw(result: &VndbSearchResult) -> bool {
    let is_sexual = result
        .image
        .as_ref()
        .and_then(|img| img.sexual)
        .unwrap_or(0.0)
        >= 1.0;
    let has_ero_tag = result
        .tags
        .iter()
        .any(|t| t.category.as_deref() == Some("ero") || is_nsfw_tag_or_keyword(&t.name));
    is_sexual || has_ero_tag || is_nsfw_title(&result.title)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbImage {
    pub url: Option<String>,
    #[serde(default)]
    pub sexual: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VndbSortOrder {
    SearchRank,
    Rating,
    Released,
    Title,
}

impl VndbSortOrder {
    pub fn as_api_str(&self) -> &'static str {
        match self {
            Self::SearchRank => "searchrank",
            Self::Rating => "rating",
            Self::Released => "released",
            Self::Title => "title",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct VndbSearchResponse {
    pub results: Vec<VndbSearchResult>,
}

#[derive(Debug, Clone, Serialize)]
struct VndbSearchRequest {
    pub filters: serde_json::Value,
    pub fields: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reverse: Option<bool>,
    pub results: u32,
}

pub async fn search_vns(
    query: String,
    sort: VndbSortOrder,
    reverse: bool,
) -> Result<Vec<VndbSearchResult>, reqwest::Error> {
    let client = http_client();
    let (filters, sort_opt, reverse_opt) = if let Some(id) = parse_vndb_id(&query) {
        (serde_json::json!(["id", "=", id]), None, None)
    } else {
        (
            serde_json::json!(["search", "=", query.trim()]),
            Some(sort.as_api_str().to_string()),
            Some(reverse),
        )
    };

    let request_body = VndbSearchRequest {
        filters,
        fields: "id, title, image.url, image.sexual, description, released, rating, length_minutes, developers.name, tags.name, tags.rating, tags.spoiler, tags.category".to_string(),
        sort: sort_opt,
        reverse: reverse_opt,
        results: 20,
    };
    let response = client
        .post("https://api.vndb.org/kana/vn")
        .json(&request_body)
        .send()
        .await?
        .error_for_status()?
        .json::<VndbSearchResponse>()
        .await?;
    Ok(response.results)
}

pub fn filter_vndb_tags(tags: &[VndbTag], is_nsfw: bool) -> Vec<String> {
    const SPOILER_STOPWORDS: &[&str] = &[
        "death of",
        "murder of",
        "suicide of",
        "unavoidable",
        "killer is",
        "identity of",
        "true nature of",
        "betrayal",
        "mass murder",
        "massacre",
        "mind control",
    ];

    const GENRE_KEYWORDS: &[&str] = &[
        "science fiction",
        "sci-fi",
        "time travel",
        "mystery",
        "psychological",
        "thriller",
        "horror",
        "romance",
        "fantasy",
        "drama",
        "comedy",
        "dystopia",
        "cyberpunk",
        "action",
        "adventure",
        "detective",
        "school life",
        "supernatural",
        "post-apocalyptic",
        "historical",
        "slice of life",
        "philosophy",
        "philosophical",
        "gothic",
        "urban fantasy",
        "magic",
        "crime",
        "tragedy",
        "steampunk",
        "mecha",
        "dark fantasy",
        "space",
        "conspiracy",
        "time loop",
        "amnesia",
        "survival",
    ];

    let mut eligible: Vec<VndbTag> = tags
        .iter()
        .filter(|t| {
            if t.spoiler > 0 {
                return false;
            }
            if t.category.as_deref() == Some("tech") {
                return false;
            }
            if t.category.as_deref() == Some("ero") {
                return false;
            }
            if t.rating < 1.5 {
                return false;
            }
            let lower = t.name.to_lowercase();
            !SPOILER_STOPWORDS.iter().any(|&stop| lower.contains(stop))
        })
        .cloned()
        .collect();

    eligible.sort_by(|a, b| {
        let a_lower = a.name.to_lowercase();
        let b_lower = b.name.to_lowercase();
        let a_is_genre = GENRE_KEYWORDS.iter().any(|&g| a_lower.contains(g));
        let b_is_genre = GENRE_KEYWORDS.iter().any(|&g| b_lower.contains(g));

        match (a_is_genre, b_is_genre) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal),
        }
    });

    let mut top_tags: Vec<String> = eligible
        .into_iter()
        .take(5)
        .map(|t| t.name)
        .collect();

    if is_nsfw && !top_tags.iter().any(|t| t == "18+") {
        top_tags.push("18+".to_string());
    }

    top_tags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_filter_vndb_tags_excludes_tech_and_spoilers() {
        let tags = vec![
            VndbTag {
                name: "Branching Plot".to_string(),
                rating: 3.0,
                spoiler: 0,
                category: Some("tech".to_string()),
            },
            VndbTag {
                name: "Death of Heroine".to_string(),
                rating: 2.8,
                spoiler: 0,
                category: Some("cont".to_string()),
            },
            VndbTag {
                name: "Time Travel".to_string(),
                rating: 2.9,
                spoiler: 0,
                category: Some("cont".to_string()),
            },
            VndbTag {
                name: "Science Fiction".to_string(),
                rating: 2.4,
                spoiler: 0,
                category: Some("cont".to_string()),
            },
            VndbTag {
                name: "Secret Society".to_string(),
                rating: 2.4,
                spoiler: 1,
                category: Some("cont".to_string()),
            },
            VndbTag {
                name: "Scientist Heroine".to_string(),
                rating: 2.7,
                spoiler: 0,
                category: Some("cont".to_string()),
            },
        ];

        let filtered = filter_vndb_tags(&tags, false);
        assert!(!filtered.contains(&"Branching Plot".to_string()));
        assert!(!filtered.contains(&"Death of Heroine".to_string()));
        assert!(!filtered.contains(&"Secret Society".to_string()));
        assert_eq!(filtered[0], "Time Travel");
        assert_eq!(filtered[1], "Science Fiction");
        assert!(filtered.contains(&"Scientist Heroine".to_string()));
    }

    #[test]
    fn test_filter_vndb_tags_appends_18_plus_when_nsfw() {
        let tags = vec![VndbTag {
            name: "Horror".to_string(),
            rating: 2.8,
            spoiler: 0,
            category: Some("cont".to_string()),
        }];
        let filtered = filter_vndb_tags(&tags, true);
        assert_eq!(filtered, vec!["Horror", "18+"]);
    }

    #[test]
    fn test_parse_vndb_id() {
        assert_eq!(parse_vndb_id("v17"), Some("v17".to_string()));
        assert_eq!(parse_vndb_id("V17"), Some("v17".to_string()));
        assert_eq!(parse_vndb_id("  v92  "), Some("v92".to_string()));
        assert_eq!(parse_vndb_id("v"), None);
        assert_eq!(parse_vndb_id("v17a"), None);
        assert_eq!(parse_vndb_id("Steins;Gate"), None);
    }

    #[test]
    fn test_vndb_developers_and_length_deserialization() {
        let json = r#"{
            "results": [{
                "id": "v12402",
                "title": "The House in Fata Morgana",
                "released": "2012-12-31",
                "length_minutes": 2100,
                "developers": [{"name": "Novectacle"}, {"name": "novectacle"}],
                "tags": []
            }]
        }"#;
        let parsed: VndbSearchResponse = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.results[0].length_minutes, Some(2100));
        assert_eq!(
            format_vndb_developers(&parsed.results[0].developers),
            Some("Novectacle".to_string())
        );
    }
}
