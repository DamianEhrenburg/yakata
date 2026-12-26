use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum LaunchMode {
    #[default]
    Native,
    Wine,
    Proton,
    Steam,
}

impl LaunchMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::Wine => "Wine",
            Self::Proton => "Proton",
            Self::Steam => "Steam",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Wine => "wine",
            Self::Proton => "proton",
            Self::Steam => "steam",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "wine" => Self::Wine,
            "proton" => Self::Proton,
            "steam" => Self::Steam,
            _ => Self::Native,
        }
    }

    pub fn available_modes() -> Vec<Self> {
        let mut modes = vec![Self::Native];
        if cfg!(target_os = "linux") {
            modes.push(Self::Wine);
            modes.push(Self::Proton);
        }
        modes.push(Self::Steam);
        modes
    }
}

pub fn default_umu_game_id() -> String {
    "umu-default".to_string()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum NovelStatus {
    Reading,
    Completed,
    PlanToRead,
    OnHold,
    Dropped,
}

impl NovelStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            NovelStatus::Reading => "Reading",
            NovelStatus::Completed => "Completed",
            NovelStatus::PlanToRead => "Plan to Read",
            NovelStatus::OnHold => "On Hold",
            NovelStatus::Dropped => "Dropped",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            NovelStatus::Reading => "reading",
            NovelStatus::Completed => "completed",
            NovelStatus::PlanToRead => "plan_to_read",
            NovelStatus::OnHold => "on_hold",
            NovelStatus::Dropped => "dropped",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "reading" => Some(NovelStatus::Reading),
            "completed" => Some(NovelStatus::Completed),
            "plan_to_read" => Some(NovelStatus::PlanToRead),
            "on_hold" => Some(NovelStatus::OnHold),
            "dropped" => Some(NovelStatus::Dropped),
            _ => None,
        }
    }

    pub fn all() -> &'static [NovelStatus] {
        &[
            NovelStatus::Reading,
            NovelStatus::Completed,
            NovelStatus::PlanToRead,
            NovelStatus::OnHold,
            NovelStatus::Dropped,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VisualNovel {
    pub id: u64,
    pub title: String,
    pub cover_url: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub is_favourite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub cover_path: Option<String>,
    #[serde(default)]
    pub executable_path: Option<String>,
    #[serde(default)]
    pub game_folder: Option<String>,
    #[serde(default)]
    pub launch_mode: LaunchMode,
    #[serde(default)]
    pub steam_app_id: Option<u32>,
    #[serde(default)]
    pub wine_binary: Option<String>,
    #[serde(default)]
    pub wine_prefix: Option<String>,
    #[serde(default)]
    pub wine_locale: Option<String>,
    #[serde(default)]
    pub proton_path: Option<String>,
    #[serde(default = "default_umu_game_id")]
    pub umu_game_id: String,
    #[serde(default)]
    pub launch_arguments: String,
    #[serde(default)]
    pub launch_environment: String,
    pub notes: String,
    pub routes: Vec<StoryRoute>,
    #[serde(default)]
    pub active_route: Option<String>,
    pub play_sessions: Vec<PlaySession>,
    #[serde(default)]
    pub status: Option<NovelStatus>,
    #[serde(default)]
    pub rating: Option<u8>,
    #[serde(default)]
    pub vndb_id: Option<String>,
    #[serde(default)]
    pub released: Option<String>,
    #[serde(default)]
    pub developer: Option<String>,
    #[serde(default)]
    pub vndb_length_minutes: Option<u32>,
    #[serde(default)]
    pub run_with_locale_emulator: bool,
    #[serde(default)]
    pub is_nsfw: bool,
}

pub fn is_nsfw_tag_or_keyword(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.eq_ignore_ascii_case("18+")
        || trimmed.eq_ignore_ascii_case("nsfw")
        || trimmed.eq_ignore_ascii_case("eroge")
        || trimmed.eq_ignore_ascii_case("nukige")
        || trimmed.eq_ignore_ascii_case("hentai")
        || trimmed.eq_ignore_ascii_case("adult")
}

pub fn is_nsfw_title(title: &str) -> bool {
    let lower = title.to_lowercase();
    lower.contains("18+")
        || lower.contains("nsfw")
        || lower.contains("eroge")
        || lower.contains("nukige")
        || lower.contains("hentai")
        || lower.contains("sexual")
}

impl VisualNovel {
    pub fn effective_nsfw(&self) -> bool {
        if self.is_nsfw {
            return true;
        }
        if self.tags.iter().any(|t| is_nsfw_tag_or_keyword(t)) {
            return true;
        }
        let lower_title = self.title.to_lowercase();
        lower_title.contains("18+") || lower_title.contains("nsfw")
    }
}

impl Default for VisualNovel {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            cover_url: None,
            cover_path: None,
            description: None,
            is_favourite: false,
            tags: Vec::new(),
            executable_path: None,
            game_folder: None,
            launch_mode: LaunchMode::default(),
            steam_app_id: None,
            wine_binary: None,
            wine_prefix: None,
            wine_locale: None,
            proton_path: None,
            umu_game_id: default_umu_game_id(),
            launch_arguments: String::new(),
            launch_environment: String::new(),
            notes: String::new(),
            routes: Vec::new(),
            active_route: None,
            play_sessions: Vec::new(),
            status: None,
            rating: None,
            vndb_id: None,
            released: None,
            developer: None,
            vndb_length_minutes: None,
            run_with_locale_emulator: false,
            is_nsfw: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoryRoute {
    pub name: String,
    pub completed: bool,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlaySession {
    #[serde(alias = "visual_novel_id")]
    pub vn_id: u64,
    pub started_at: String,
    pub duration_seconds: u64,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NotificationLevel {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppNotification {
    pub level: NotificationLevel,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum LibrarySortMode {
    #[default]
    Added,
    TitleAsc,
    TitleDesc,
    LastPlayed,
    MostPlaytime,
    RatingDesc,
    Custom,
}

impl LibrarySortMode {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::RatingDesc => "rating",
            Self::TitleAsc | Self::TitleDesc => "title",
            Self::LastPlayed => "last-played",
            Self::MostPlaytime => "most-playtime",
            Self::Custom => "custom",
        }
    }

    pub fn from_key_with_default_desc(key: &str) -> (Self, bool) {
        match key {
            "rating" => (Self::RatingDesc, true),
            "title" => (Self::TitleAsc, false),
            "last-played" => (Self::LastPlayed, true),
            "most-playtime" => (Self::MostPlaytime, true),
            "custom" => (Self::Custom, false),
            _ => (Self::Added, true),
        }
    }
}

pub fn reorder_custom_ids(
    all_ordered_ids: &[u64],
    visible_ids: &[u64],
    dragged_id: u64,
    before_id: Option<u64>,
) -> Vec<u64> {
    if !all_ordered_ids.contains(&dragged_id) {
        return all_ordered_ids.to_vec();
    }
    if before_id == Some(dragged_id) {
        return all_ordered_ids.to_vec();
    }

    let mut reordered: Vec<u64> = all_ordered_ids
        .iter()
        .copied()
        .filter(|&id| id != dragged_id)
        .collect();

    if let Some(target_id) = before_id
        && let Some(pos) = reordered.iter().position(|&id| id == target_id)
    {
        reordered.insert(pos, dragged_id);
        return reordered;
    }

    if let Some(&last_visible) = visible_ids.iter().rev().find(|&&id| id != dragged_id)
        && let Some(pos) = reordered.iter().position(|&id| id == last_visible)
    {
        reordered.insert(pos + 1, dragged_id);
        return reordered;
    }

    reordered.push(dragged_id);
    reordered
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum LibraryViewMode {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Collection {
    pub id: u64,
    pub name: String,
    #[serde(default = "default_true")]
    pub collapse_in_all: bool,
    #[serde(default)]
    pub cover_path: Option<String>,
    #[serde(default)]
    pub vn_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum LibraryFilterMode {
    #[default]
    All,
    Favourites,
    Status(NovelStatus),
    Collection(u64),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    #[serde(default = "default_true")]
    pub discord_rich_presence_enabled: bool,
    #[serde(default)]
    pub discord_app_name: String,
    #[serde(default = "default_discord_status_text")]
    pub discord_status_text: String,
    #[serde(default = "default_true")]
    pub discord_show_active_route: bool,
    #[serde(default)]
    pub discord_custom_cover_url: String,
    #[serde(default)]
    pub library_sort_mode: LibrarySortMode,
    #[serde(default = "default_sort_descending")]
    pub library_sort_descending: bool,
    #[serde(default, skip_serializing)]
    pub library_filter_mode: LibraryFilterMode,
    #[serde(default)]
    pub custom_background_path: Option<String>,
    #[serde(default = "default_true")]
    pub adapt_theme_to_wallpaper: bool,
    #[serde(default)]
    pub translucent_panels: bool,
    #[serde(default)]
    pub leproc_path: Option<String>,
    #[serde(default)]
    pub blur_nsfw: bool,
    #[serde(default)]
    pub vndb_api_token: String,
    #[serde(default = "default_true")]
    pub vndb_auto_sync: bool,
    #[serde(default)]
    pub filter_favourites_only: bool,
    #[serde(default)]
    pub filter_status: Option<NovelStatus>,
    #[serde(default)]
    pub custom_order: Vec<u64>,
    #[serde(default)]
    pub collections: Vec<Collection>,
    #[serde(default)]
    pub library_view_mode: LibraryViewMode,
}

fn default_discord_status_text() -> String {
    "Reading".to_string()
}

fn default_true() -> bool {
    true
}

fn default_sort_descending() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            discord_rich_presence_enabled: true,
            discord_app_name: String::new(),
            discord_status_text: default_discord_status_text(),
            discord_show_active_route: true,
            discord_custom_cover_url: String::new(),
            library_sort_mode: LibrarySortMode::default(),
            library_sort_descending: true,
            library_filter_mode: LibraryFilterMode::default(),
            custom_background_path: None,
            adapt_theme_to_wallpaper: true,
            translucent_panels: false,
            leproc_path: None,
            blur_nsfw: false,
            vndb_api_token: String::new(),
            vndb_auto_sync: true,
            filter_favourites_only: false,
            filter_status: None,
            custom_order: Vec::new(),
            collections: Vec::new(),
            library_view_mode: LibraryViewMode::default(),
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_novel_status_key_roundtrip() {
        for status in NovelStatus::all() {
            assert_eq!(NovelStatus::from_key(status.key()), Some(*status));
        }
        assert_eq!(NovelStatus::from_key("unknown"), None);
        assert_eq!(NovelStatus::from_key(""), None);
    }

    #[test]
    fn test_skip_serializing_old_filter_mode() {
        let settings = AppSettings::default();
        let json = serde_json::to_string(&settings).unwrap();
        assert!(!json.contains("library_filter_mode"));
        assert!(json.contains("filter_favourites_only"));
        assert!(json.contains("filter_status"));
    }

    #[test]
    fn test_backwards_compatibility_settings_without_new_filters() {
        let old_json = r#"{
            "discord_rich_presence_enabled": true,
            "discord_status_text": "Reading",
            "discord_show_active_route": true,
            "discord_custom_cover_url": "",
            "library_sort_mode": "Added",
            "library_filter_mode": "All"
        }"#;
        let settings: AppSettings = serde_json::from_str(old_json).expect("Failed to deserialize old settings");
        assert!(!settings.filter_favourites_only);
        assert!(settings.filter_status.is_none());
        assert!(settings.library_sort_descending);
    }

    #[test]
    fn test_backwards_compatibility_vn_without_released() {
        let old_json = r#"{
            "id": 1,
            "title": "Legacy VN",
            "cover_url": null,
            "description": null,
            "notes": "",
            "routes": [],
            "play_sessions": []
        }"#;
        let vn: VisualNovel = serde_json::from_str(old_json).expect("Failed to deserialize legacy VN");
        assert_eq!(vn.released, None);
        assert_eq!(vn.developer, None);
        assert_eq!(vn.vndb_length_minutes, None);
    }

    #[test]
    fn test_launch_mode_roundtrip_and_reorder_custom_ids() {
        for mode in [LaunchMode::Native, LaunchMode::Wine, LaunchMode::Proton, LaunchMode::Steam] {
            assert_eq!(LaunchMode::from_key(mode.key()), mode);
        }
        assert_eq!(
            reorder_custom_ids(&[1, 2, 3, 4], &[1, 2, 3, 4], 3, Some(1)),
            vec![3, 1, 2, 4]
        );
        // Filtered shelf moves card relative to visible neighbors while preserving hidden order
        assert_eq!(
            reorder_custom_ids(&[1, 2, 3, 4, 5], &[1, 3, 5], 1, None),
            vec![2, 3, 4, 5, 1]
        );
    }

    #[test]
    fn test_effective_nsfw() {
        let clean = VisualNovel {
            title: "Young Adult Story".to_string(),
            description: Some("A young adult drama about growing up.".to_string()),
            tags: vec!["Drama".to_string(), "Romance".to_string()],
            ..Default::default()
        };
        assert!(!clean.effective_nsfw());

        let flag_nsfw = VisualNovel {
            is_nsfw: true,
            ..Default::default()
        };
        assert!(flag_nsfw.effective_nsfw());

        let tag_nsfw = VisualNovel {
            tags: vec!["Eroge".to_string()],
            ..Default::default()
        };
        assert!(tag_nsfw.effective_nsfw());

        let title_nsfw = VisualNovel {
            title: "Title 18+".to_string(),
            ..Default::default()
        };
        assert!(title_nsfw.effective_nsfw());
    }

    #[test]
    fn test_settings_defaults_from_empty_json() {
        let parsed: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(parsed.discord_rich_presence_enabled);
        assert!(parsed.discord_show_active_route);
        assert_eq!(parsed.discord_status_text, "Reading");
        assert!(parsed.library_sort_descending);
        assert!(parsed.adapt_theme_to_wallpaper);
        assert!(!parsed.translucent_panels);
        assert!(parsed.vndb_auto_sync);
        assert!(parsed.collections.is_empty());
        assert_eq!(parsed.library_view_mode, LibraryViewMode::Grid);

        let col: Collection = serde_json::from_str(r#"{"id":1,"name":"Higurashi"}"#).unwrap();
        assert!(col.collapse_in_all);
        assert!(col.vn_ids.is_empty());
    }
}
