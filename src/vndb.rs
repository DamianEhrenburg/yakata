use crate::models::{NovelStatus, is_nsfw_tag_or_keyword, is_nsfw_title};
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

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbTag {
    pub name: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub rating: f32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub spoiler: u8,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbDeveloper {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbTitleEntry {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default)]
    pub main: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbSearchResult {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub titles: Vec<VndbTitleEntry>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub aliases: Vec<String>,
    pub image: Option<VndbImage>,
    pub description: Option<String>,
    pub released: Option<String>,
    #[serde(default)]
    pub rating: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub votecount: u32,
    #[serde(default)]
    pub length_minutes: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub developers: Vec<VndbDeveloper>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub tags: Vec<VndbTag>,
}

fn normalize_developer_key(name: &str) -> String {
    let mut s = name.trim().to_ascii_lowercase();
    loop {
        let stripped = s
            .trim_end_matches(|c: char| c.is_whitespace() || c == '.' || c == ',')
            .to_string();
        let next = [
            "co., ltd",
            "co.,ltd",
            "co. ltd",
            "co ltd",
            "inc",
            "ltd",
            "corp",
            "corporation",
            "llc",
        ]
        .iter()
        .find_map(|suffix| {
            stripped
                .strip_suffix(suffix)
                .filter(|head| {
                    head.is_empty()
                        || head
                            .chars()
                            .last()
                            .is_some_and(|c| c.is_whitespace() || c == ',' || c == '.')
                })
                .map(str::to_string)
        });
        match next {
            Some(shorter) if !shorter.trim().is_empty() => s = shorter,
            _ => {
                s = stripped;
                break;
            }
        }
    }
    s.trim_end_matches(|c: char| c.is_whitespace() || c == '.' || c == ',')
        .to_string()
}

pub fn format_vndb_developers(developers: &[VndbDeveloper]) -> Option<String> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for dev in developers {
        let trimmed = dev.name.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = normalize_developer_key(trimmed);
        if let Some((_, existing)) = entries.iter_mut().find(|(k, _)| k == &key) {
            if trimmed.len() < existing.len() {
                *existing = trimmed.to_string();
            }
        } else {
            entries.push((key, trimmed.to_string()));
        }
    }
    if entries.is_empty() {
        None
    } else {
        Some(
            entries
                .into_iter()
                .map(|(_, name)| name)
                .collect::<Vec<_>>()
                .join(", "),
        )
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
        fields: "id, title, titles{title, lang, official, main}, aliases, image.url, image.sexual, description, released, rating, votecount, length_minutes, developers.name, tags.name, tags.rating, tags.spoiler, tags.category".to_string(),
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

fn normalize_match_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn compact_match_text(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

fn score_field_against_candidate(
    field: &str,
    cand_norm: &str,
    cand_compact: &str,
    exact_bonus: i32,
) -> i32 {
    let field_norm = normalize_match_text(field);
    if field_norm.is_empty() {
        return 0;
    }
    if field_norm == cand_norm {
        return 1000 + exact_bonus;
    }
    let field_compact = compact_match_text(field);
    if !cand_compact.is_empty() && field_compact == cand_compact {
        return 900 + exact_bonus;
    }

    let len_diff = field_norm
        .chars()
        .count()
        .abs_diff(cand_norm.chars().count()) as i32;
    let cand_words: Vec<&str> = cand_norm.split_whitespace().collect();
    let field_words: Vec<&str> = field_norm.split_whitespace().collect();
    if !cand_words.is_empty() && field_words.starts_with(&cand_words) {
        return (800 - len_diff.min(200) + exact_bonus / 2).max(520);
    }

    if !cand_words.is_empty()
        && cand_words
            .iter()
            .all(|word| field_words.contains(word))
    {
        return (640 - len_diff.min(200)).max(350);
    }

    let cand_compact_len = cand_compact.chars().count();
    let field_compact_len = field_compact.chars().count();
    if cand_compact_len >= 4
        && field_compact_len >= 4
        && (field_compact.contains(cand_compact)
            || (cand_compact.contains(&field_compact) && field_compact_len * 2 >= cand_compact_len))
    {
        let c_diff = field_compact_len.abs_diff(cand_compact_len) as i32;
        return (350 - c_diff.min(180)).max(150);
    }

    0
}

fn popularity_bonus(votecount: u32) -> i32 {
    if votecount == 0 {
        0
    } else {
        (((votecount as f64) + 1.0).log10() * 200.0).round() as i32
    }
}

fn score_vndb_result_parts(result: &VndbSearchResult, candidates: &[String]) -> (i32, i32) {
    let mut best_text = 0i32;
    for (cand_idx, cand) in candidates.iter().enumerate() {
        let cand_norm = normalize_match_text(cand);
        if cand_norm.is_empty() {
            continue;
        }
        let cand_compact = compact_match_text(cand);
        let cand_penalty = (cand_idx as i32) * 5;
        let title_score =
            score_field_against_candidate(&result.title, &cand_norm, &cand_compact, 40) - cand_penalty;
        best_text = best_text.max(title_score);

        for entry in &result.titles {
            let bonus = if entry.official { 30 } else { 15 };
            let loc_score =
                score_field_against_candidate(&entry.title, &cand_norm, &cand_compact, bonus)
                    - cand_penalty;
            best_text = best_text.max(loc_score);
        }

        for alias in &result.aliases {
            let alias_score =
                score_field_against_candidate(alias, &cand_norm, &cand_compact, 0) - cand_penalty;
            best_text = best_text.max(alias_score);
        }
    }

    (best_text, popularity_bonus(result.votecount))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VndbMatchError {
    RateLimited,
    Request(String),
}

pub fn rank_vndb_matches(
    results: Vec<VndbSearchResult>,
    candidates: &[String],
) -> Vec<VndbSearchResult> {
    let mut scored: Vec<(i32, usize, VndbSearchResult)> = results
        .into_iter()
        .enumerate()
        .map(|(idx, res)| {
            let (text_score, pop_score) = score_vndb_result_parts(&res, candidates);
            let total_score = if text_score > 0 {
                text_score + pop_score
            } else {
                -((idx as i32) * 10) + (pop_score / 100)
            };
            (total_score, idx, res)
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, res)| res).collect()
}

pub async fn search_vns_ranked_matches(
    candidates: &[String],
    limit: usize,
) -> Result<Vec<VndbSearchResult>, VndbMatchError> {
    let mut aggregated: Vec<VndbSearchResult> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    let mut last_error: Option<VndbMatchError> = None;

    for (idx, candidate) in candidates
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .take(3)
        .enumerate()
    {
        match search_vns(candidate.to_string(), VndbSortOrder::SearchRank, false).await {
            Ok(results) => {
                for result in results {
                    if seen_ids.insert(result.id.clone()) {
                        aggregated.push(result);
                    }
                }
                let has_strong = aggregated
                    .iter()
                    .any(|r| score_vndb_result_parts(r, candidates).0 >= 880);
                if idx == 0 && aggregated.len() >= 5 && has_strong {
                    break;
                }
            }
            Err(err) => {
                if err.status() == Some(reqwest::StatusCode::TOO_MANY_REQUESTS) {
                    return Err(VndbMatchError::RateLimited);
                }
                last_error = Some(VndbMatchError::Request(err.to_string()));
            }
        }
    }

    if aggregated.is_empty()
        && let Some(err) = last_error
    {
        return Err(err);
    }

    Ok(rank_vndb_matches(aggregated, candidates)
        .into_iter()
        .take(limit)
        .collect())
}

pub fn parse_vndb_user_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if let Some((_, after)) = trimmed.split_once("vndb.org/") {
        after.split(['/', '?', '#']).next().unwrap_or("")
    } else {
        trimmed
    };
    let candidate = candidate.trim();
    if candidate.is_empty() {
        return None;
    }
    if candidate.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("u{candidate}"));
    }
    if (candidate.starts_with('u') || candidate.starts_with('U'))
        && candidate.len() > 1
        && candidate[1..].chars().all(|c| c.is_ascii_digit())
    {
        return Some(candidate.to_ascii_lowercase());
    }
    None
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbUlistLabel {
    pub id: u32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VndbUlistEntry {
    pub id: String,
    #[serde(default)]
    pub vote: Option<u16>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub labels: Vec<VndbUlistLabel>,
    #[serde(default)]
    pub vn: Option<VndbSearchResult>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct VndbUlistResponse {
    pub results: Vec<VndbUlistEntry>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub more: bool,
}

#[derive(Debug, Clone, Serialize)]
struct VndbUlistRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub fields: &'static str,
    pub sort: &'static str,
    pub reverse: bool,
    pub results: u32,
    pub page: u32,
}

/// Maps VNDB built-in status label IDs (1..=5) to Yakata's NovelStatus.
pub fn map_vndb_labels_to_status(labels: &[VndbUlistLabel]) -> Option<NovelStatus> {
    for label in labels {
        match label.id {
            1 => return Some(NovelStatus::Reading),
            2 => return Some(NovelStatus::Completed),
            3 => return Some(NovelStatus::OnHold),
            4 => return Some(NovelStatus::Dropped),
            5 => return Some(NovelStatus::PlanToRead),
            _ => {}
        }
    }
    None
}

pub fn has_vndb_blacklist_label(labels: &[VndbUlistLabel]) -> bool {
    labels.iter().any(|l| l.id == 6)
}

/// Converts VNDB integer vote (10..=100) into Yakata's 1..=10 crystal scale.
pub fn map_vndb_vote_to_rating(vote: Option<u16>) -> Option<u8> {
    vote.filter(|&v| v >= 10)
        .map(|v| ((v.clamp(10, 100) + 5) / 10) as u8)
}

fn status_to_vndb_label(status: NovelStatus) -> u32 {
    match status {
        NovelStatus::Reading => 1,
        NovelStatus::Completed => 2,
        NovelStatus::OnHold => 3,
        NovelStatus::Dropped => 4,
        NovelStatus::PlanToRead => 5,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VndbVoteUpdate {
    Unchanged,
    Set(u8),
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VndbSyncPatch {
    pub status: Option<Option<NovelStatus>>,
    pub vote: VndbVoteUpdate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VndbSyncError {
    Unauthorized(String),
    RateLimited,
    Message(String),
}

impl std::fmt::Display for VndbSyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized(msg) | Self::Message(msg) => f.write_str(msg),
            Self::RateLimited => f.write_str("VNDB rate limit reached. Try again in a moment"),
        }
    }
}

fn build_ulist_patch_body(patch: VndbSyncPatch) -> Option<serde_json::Value> {
    const ALL_STATUS_LABELS: [u32; 5] = [1, 2, 3, 4, 5];
    let mut body = serde_json::Map::new();

    if let Some(status_opt) = patch.status {
        match status_opt {
            Some(status) => {
                let target = status_to_vndb_label(status);
                let unset: Vec<u32> = ALL_STATUS_LABELS
                    .iter()
                    .copied()
                    .filter(|&id| id != target)
                    .collect();
                body.insert("labels_set".to_string(), serde_json::json!([target]));
                body.insert("labels_unset".to_string(), serde_json::json!(unset));
            }
            None => {
                body.insert(
                    "labels_unset".to_string(),
                    serde_json::json!(ALL_STATUS_LABELS),
                );
            }
        }
    }

    match patch.vote {
        VndbVoteUpdate::Unchanged => {}
        VndbVoteUpdate::Set(rating) => {
            let vote = u16::from(rating.clamp(1, 10)) * 10;
            body.insert("vote".to_string(), serde_json::json!(vote));
        }
        VndbVoteUpdate::Clear => {
            body.insert("vote".to_string(), serde_json::Value::Null);
        }
    }

    if body.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(body))
    }
}

pub async fn update_user_list_entry(
    vndb_id: &str,
    patch: VndbSyncPatch,
    token: &str,
) -> Result<(), VndbSyncError> {
    let normalized_id = parse_vndb_id(vndb_id)
        .ok_or_else(|| VndbSyncError::Message("Invalid VNDB ID".to_string()))?;
    let trimmed_token = token.trim();
    if trimmed_token.is_empty() {
        return Err(VndbSyncError::Message(
            "VNDB API token is not set".to_string(),
        ));
    }
    let auth_header =
        reqwest::header::HeaderValue::from_str(&format!("token {trimmed_token}")).map_err(|_| {
            VndbSyncError::Message("VNDB API token contains invalid characters".to_string())
        })?;
    let Some(body) = build_ulist_patch_body(patch) else {
        return Ok(());
    };

    let url = format!("https://api.vndb.org/kana/ulist/{normalized_id}");
    let response = http_client()
        .patch(url)
        .header(reqwest::header::AUTHORIZATION, auth_header)
        .json(&body)
        .send()
        .await
        .map_err(|err| VndbSyncError::Message(format!("Network error: {err}")))?;

    let status = response.status();
    if status.is_success() {
        return Ok(());
    }

    match status.as_u16() {
        401 | 403 => Err(VndbSyncError::Unauthorized(
            "Authentication failed. Make sure your token has listwrite permission".to_string(),
        )),
        404 => Err(VndbSyncError::Message(
            "Visual novel was not found on VNDB".to_string(),
        )),
        429 => Err(VndbSyncError::RateLimited),
        _ => Err(VndbSyncError::Message(format!(
            "VNDB returned HTTP {status}"
        ))),
    }
}

fn parse_ulist_response(raw_text: &str) -> Result<VndbUlistResponse, String> {
    let mut parsed = serde_json::from_str::<VndbUlistResponse>(raw_text)
        .map_err(|err| format!("Could not parse VNDB response: {err}"))?;
    for entry in &mut parsed.results {
        if let Some(ref mut vn) = entry.vn
            && vn.id.is_empty()
        {
            vn.id = entry.id.clone();
        }
    }
    Ok(parsed)
}

pub async fn fetch_user_list(
    user_input: String,
    token: Option<String>,
) -> Result<(Vec<VndbUlistEntry>, bool), String> {
    let trimmed_token = token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let auth_header = match trimmed_token {
        Some(ref api_token) => Some(
            reqwest::header::HeaderValue::from_str(&format!("token {api_token}"))
                .map_err(|_| "VNDB API token contains invalid characters.".to_string())?,
        ),
        None => None,
    };
    let trimmed_user = user_input.trim();
    let user_id = if trimmed_user.is_empty() {
        if auth_header.is_none() {
            return Err("Enter a VNDB user ID (e.g. u12345) or API token".to_string());
        }
        None
    } else {
        match parse_vndb_user_id(trimmed_user) {
            Some(parsed) => Some(parsed),
            None => {
                return Err(
                    "Invalid VNDB user ID. Use format u12345 or a vndb.org/u12345 link.".to_string(),
                );
            }
        }
    };

    let client = http_client();
    let mut all_entries = Vec::new();
    let mut page = 1u32;
    let mut truncated = false;

    loop {
        let request_body = VndbUlistRequest {
            user: user_id.clone(),
            fields: "id, vote, notes, labels{id, label}, vn{id, title, image{url, sexual}, description, released, rating, length_minutes, developers{name}, tags{name, rating, spoiler, category}}",
            sort: "lastmod",
            reverse: true,
            results: 100,
            page,
        };

        let mut req = client
            .post("https://api.vndb.org/kana/ulist")
            .json(&request_body);
        if let Some(ref header_val) = auth_header {
            req = req.header(reqwest::header::AUTHORIZATION, header_val.clone());
        }

        let response = req
            .send()
            .await
            .map_err(|err| format!("Network error: {err}"))?;

        let status = response.status();
        if !status.is_success() {
            let err_msg = match status.as_u16() {
                401 | 403 => "Authentication failed. Check your API token permissions (listread).".to_string(),
                404 => "VNDB user was not found or list is private.".to_string(),
                429 => "VNDB rate limit reached. Try again in a moment.".to_string(),
                _ => format!("VNDB returned HTTP {status}"),
            };
            return Err(err_msg);
        }

        let raw_text = response
            .text()
            .await
            .map_err(|err| format!("Could not read VNDB response: {err}"))?;
        let parsed = parse_ulist_response(&raw_text)?;

        all_entries.extend(parsed.results);
        if !parsed.more {
            break;
        }
        if page >= 20 {
            truncated = true;
            break;
        }
        page += 1;
    }

    Ok((all_entries, truncated))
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

    let mut eligible: Vec<(bool, &VndbTag)> = tags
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
        .map(|t| {
            let lower = t.name.to_lowercase();
            let is_genre = GENRE_KEYWORDS.iter().any(|&g| lower.contains(g));
            (is_genre, t)
        })
        .collect();

    eligible.sort_by(|a, b| match (a.0, b.0) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => b
            .1
            .rating
            .partial_cmp(&a.1.rating)
            .unwrap_or(std::cmp::Ordering::Equal),
    });

    let mut top_tags: Vec<String> = eligible
        .into_iter()
        .take(5)
        .map(|(_, t)| t.name.clone())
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
        let mages_dups = vec![
            VndbDeveloper { name: "NITRO PLUS".to_string() },
            VndbDeveloper { name: "MAGES. Inc.".to_string() },
            VndbDeveloper { name: "MAGES.".to_string() },
            VndbDeveloper { name: "Red Flagship Co.,Ltd.".to_string() },
        ];
        assert_eq!(
            format_vndb_developers(&mages_dups),
            Some("NITRO PLUS, MAGES., Red Flagship Co.,Ltd.".to_string())
        );
    }

    #[test]
    fn test_parse_vndb_user_id_and_ulist_mapping() {
        assert_eq!(parse_vndb_user_id("u12345"), Some("u12345".to_string()));
        assert_eq!(parse_vndb_user_id("12345"), Some("u12345".to_string()));
        assert_eq!(
            parse_vndb_user_id("https://vndb.org/u987/ulist"),
            Some("u987".to_string())
        );
        assert_eq!(parse_vndb_user_id("not-a-user"), None);

        let labels = vec![
            VndbUlistLabel {
                id: 7,
                label: "Voted".to_string(),
            },
            VndbUlistLabel {
                id: 2,
                label: "Finished".to_string(),
            },
        ];
        assert_eq!(map_vndb_labels_to_status(&labels), Some(NovelStatus::Completed));
        assert!(!has_vndb_blacklist_label(&labels));
        assert_eq!(map_vndb_vote_to_rating(Some(85)), Some(9));
        assert_eq!(map_vndb_vote_to_rating(Some(74)), Some(7));
        assert_eq!(map_vndb_vote_to_rating(None), None);
    }

    #[test]
    fn test_ulist_response_deserialization() {
        let json = r#"{
            "more": false,
            "results": [{
                "id": "v17",
                "vote": 90,
                "notes": "Completed true end.",
                "labels": [{"id": 2, "label": "Finished"}],
                "vn": {
                    "title": "Ever17",
                    "released": "2002-08-29",
                    "length_minutes": 2700,
                    "developers": [{"name": "KID"}],
                    "tags": []
                }
            }]
        }"#;
        let parsed = parse_ulist_response(json).unwrap();
        assert!(!parsed.more);
        assert_eq!(parsed.results[0].vote, Some(90));
        assert_eq!(
            parsed.results[0].vn.as_ref().map(|vn| (vn.id.as_str(), vn.title.as_str())),
            Some(("v17", "Ever17"))
        );
    }

    #[test]
    fn test_pick_best_vndb_match_prefers_exact_alias_and_title() {
        let sequel = VndbSearchResult {
            id: "v999".to_string(),
            title: "Subarashiki Hibi Fanbook".to_string(),
            titles: vec![],
            aliases: vec![],
            image: None,
            description: None,
            released: None,
            rating: None,
            votecount: 50,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let target = VndbSearchResult {
            id: "v3144".to_string(),
            title: "Subarashiki Hibi ~Furenzoku Sonzai~".to_string(),
            titles: vec![],
            aliases: vec!["SubaHibi".to_string(), "すば日々".to_string()],
            image: None,
            description: None,
            released: None,
            rating: None,
            votecount: 7000,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let ranked = rank_vndb_matches(
            vec![sequel, target],
            &["Suba Hibi".to_string(), "SubaHibi".to_string()],
        );
        assert_eq!(ranked[0].id, "v3144");
    }

    #[test]
    fn test_pick_best_vndb_match_uses_official_titles_and_votecount() {
        let old_obscure = VndbSearchResult {
            id: "v8797".to_string(),
            title: "DIES IRAE".to_string(),
            titles: vec![],
            aliases: vec![],
            image: None,
            description: None,
            released: Some("1996-02-15".to_string()),
            rating: None,
            votecount: 17,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let main_dies = VndbSearchResult {
            id: "v548".to_string(),
            title: "Dies irae ~Acta est Fabula~".to_string(),
            titles: vec![],
            aliases: vec![],
            image: None,
            description: None,
            released: Some("2009-07-24".to_string()),
            rating: None,
            votecount: 4020,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let ranked_dies = rank_vndb_matches(vec![old_obscure, main_dies], &["Dies irae".to_string()]);
        assert_eq!(ranked_dies[0].id, "v548");

        let fata_gaiden = VndbSearchResult {
            id: "v18397".to_string(),
            title: "Fata Morgana no Yakata -Another Episodes-".to_string(),
            titles: vec![],
            aliases: vec!["The House in Fata Morgana -Another Episodes-".to_string()],
            image: None,
            description: None,
            released: Some("2015-08-16".to_string()),
            rating: None,
            votecount: 2787,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let fata_main = VndbSearchResult {
            id: "v12402".to_string(),
            title: "Fata Morgana no Yakata".to_string(),
            titles: vec![VndbTitleEntry {
                title: "The House in Fata Morgana".to_string(),
                lang: "en".to_string(),
                official: true,
                main: false,
            }],
            aliases: vec!["Fata Moru".to_string()],
            image: None,
            description: None,
            released: Some("2012-12-31".to_string()),
            rating: None,
            votecount: 7925,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let ranked_fata = rank_vndb_matches(
            vec![fata_gaiden, fata_main],
            &["The House In Fata Morgana".to_string()],
        );
        assert_eq!(ranked_fata[0].id, "v12402");
    }

    #[test]
    fn test_short_alias_does_not_beat_exact_and_rank_fallback_respects_order() {
        let short_alias_hit = VndbSearchResult {
            id: "v100".to_string(),
            title: "Other Game".to_string(),
            titles: vec![],
            aliases: vec!["a".to_string(), "re".to_string()],
            image: None,
            description: None,
            released: None,
            rating: None,
            votecount: 9000,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let exact_indie = VndbSearchResult {
            id: "v200".to_string(),
            title: "Arena".to_string(),
            titles: vec![],
            aliases: vec![],
            image: None,
            description: None,
            released: None,
            rating: None,
            votecount: 15,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let ranked = rank_vndb_matches(vec![short_alias_hit, exact_indie], &["Arena".to_string()]);
        assert_eq!(ranked[0].id, "v200");

        let first_searchrank = VndbSearchResult {
            id: "v1".to_string(),
            title: "Completely Japanese Title".to_string(),
            titles: vec![],
            aliases: vec![],
            image: None,
            description: None,
            released: None,
            rating: None,
            votecount: 10,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let second_popular = VndbSearchResult {
            id: "v2".to_string(),
            title: "Unrelated Popular".to_string(),
            titles: vec![],
            aliases: vec![],
            image: None,
            description: None,
            released: None,
            rating: None,
            votecount: 50,
            length_minutes: None,
            developers: vec![],
            tags: vec![],
        };
        let fallback_ranked =
            rank_vndb_matches(vec![first_searchrank, second_popular], &["HENPRI".to_string()]);
        assert_eq!(fallback_ranked[0].id, "v1");
    }

    #[test]
    fn test_build_ulist_patch_body_updates_only_requested_fields_and_never_notes() {
        let status_only = build_ulist_patch_body(VndbSyncPatch {
            status: Some(Some(NovelStatus::Completed)),
            vote: VndbVoteUpdate::Unchanged,
        })
        .unwrap();
        assert_eq!(status_only["labels_set"], serde_json::json!([2]));
        assert_eq!(status_only["labels_unset"], serde_json::json!([1, 3, 4, 5]));
        assert!(status_only.get("vote").is_none());
        assert!(status_only.get("notes").is_none());

        let clear_vote = build_ulist_patch_body(VndbSyncPatch {
            status: None,
            vote: VndbVoteUpdate::Clear,
        })
        .unwrap();
        assert_eq!(clear_vote["vote"], serde_json::Value::Null);
        assert!(clear_vote.get("labels_set").is_none());
        assert!(clear_vote.get("labels_unset").is_none());
        assert!(clear_vote.get("notes").is_none());

        let combined = build_ulist_patch_body(VndbSyncPatch {
            status: Some(None),
            vote: VndbVoteUpdate::Set(9),
        })
        .unwrap();
        assert_eq!(combined["labels_unset"], serde_json::json!([1, 2, 3, 4, 5]));
        assert!(combined.get("labels_set").is_none());
        assert_eq!(combined["vote"], serde_json::json!(90));

        assert!(
            build_ulist_patch_body(VndbSyncPatch {
                status: None,
                vote: VndbVoteUpdate::Unchanged,
            })
            .is_none()
        );
    }
}
