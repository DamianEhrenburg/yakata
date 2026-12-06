use crate::models::{AppSettings, VisualNovel};
use chrono::{DateTime, Utc};
use discord_rich_presence::error::Error as DiscordError;
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};

const DISCORD_APP_ID: &str = "1512156673358172312";

fn truncate_discord_field(input: &str, max_chars: usize) -> String {
    input.trim().chars().take(max_chars).collect()
}

fn is_valid_discord_text(s: &str) -> bool {
    s.chars().count() >= 2
}

fn validate_discord_image_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > 256
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
        || (!trimmed.starts_with("https://") && !trimmed.starts_with("http://"))
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn build_discord_fields(
    vn: &VisualNovel,
    settings: &AppSettings,
) -> (Option<String>, Option<String>, Option<String>) {
    let app_name = truncate_discord_field(&settings.discord_app_name, 128);
    let title = truncate_discord_field(&vn.title, 128);
    let status = truncate_discord_field(&settings.discord_status_text, 128);
    let route = if settings.discord_show_active_route {
        vn.active_route
            .as_deref()
            .map(format_discord_route)
            .map(|s| truncate_discord_field(&s, 128))
            .filter(|s| is_valid_discord_text(s))
    } else {
        None
    };

    if is_valid_discord_text(&app_name) {
        let details = match (!status.is_empty(), !title.is_empty()) {
            (true, true) => Some(truncate_discord_field(&format!("{status} {title}"), 128)),
            (false, true) => Some(title),
            (true, false) => Some(status),
            (false, false) => None,
        }
        .filter(|s| is_valid_discord_text(s));
        return (Some(app_name), details, route);
    }

    let name = is_valid_discord_text(&title).then_some(title);
    let (details, state) = match (is_valid_discord_text(&status), route) {
        (true, Some(r)) => (Some(status), Some(r)),
        (true, None) => (Some(status), None),
        (false, Some(r)) => (Some(r), None),
        (false, None) => (None, None),
    };
    (name, details, state)
}

pub struct DiscordPresence {
    client: DiscordIpcClient,
}

impl DiscordPresence {
    pub fn start_for_vn(
        vn: &VisualNovel,
        started_at: DateTime<Utc>,
        settings: AppSettings,
    ) -> Result<Self, DiscordError> {
        let mut client = DiscordIpcClient::new(DISCORD_APP_ID);
        client.connect()?;

        let timestamps = activity::Timestamps::new().start(started_at.timestamp_millis());
        let title_trimmed = truncate_discord_field(&vn.title, 128);
        let mut assets = activity::Assets::new();
        if is_valid_discord_text(&title_trimmed) {
            assets = assets.large_text(title_trimmed);
        }

        let cover_image = validate_discord_image_url(&settings.discord_custom_cover_url)
            .or_else(|| vn.cover_url.as_deref().and_then(validate_discord_image_url));
        if let Some(cover_url) = cover_image {
            assets = assets.large_image(cover_url);
        }

        let (name_field, details_field, state_field) = build_discord_fields(vn, &settings);
        let mut activity = activity::Activity::new()
            .timestamps(timestamps)
            .assets(assets)
            .activity_type(activity::ActivityType::Playing);

        if let Some(name) = name_field {
            activity = activity.name(name);
        }
        if let Some(details) = details_field {
            activity = activity.details(details);
        }
        if let Some(state) = state_field {
            activity = activity.state(state);
        }

        client.set_activity(activity)?;
        if let Err(error) = client.recv() {
            eprintln!("Could not read Discord Rich Presence response: {error}");
        }

        Ok(Self { client })
    }

    pub fn clear(mut self) -> Result<(), DiscordError> {
        self.client.clear_activity()?;
        self.client.close()?;
        Ok(())
    }
}

pub fn format_discord_route(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_lowercase();
    let has_arc_word = lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word == "arc");
    let already_qualified = lower.contains("route")
        || lower.contains("ending")
        || lower.ends_with(" end")
        || lower.contains("chapter")
        || lower.contains("episode")
        || lower.starts_with("ep.")
        || lower.starts_with("ch.")
        || has_arc_word;

    if already_qualified {
        trimmed.to_string()
    } else {
        format!("{trimmed} Route")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_discord_route() {
        assert_eq!(format_discord_route("Kasumi"), "Kasumi Route");
        assert_eq!(format_discord_route("Kasumi route"), "Kasumi route");
        assert_eq!(format_discord_route("Saber Route"), "Saber Route");
        assert_eq!(format_discord_route("True End"), "True End");
        assert_eq!(format_discord_route("Bad Ending 1"), "Bad Ending 1");
        assert_eq!(format_discord_route("Chapter 3"), "Chapter 3");
        assert_eq!(format_discord_route("Episode 1: Onikakushi"), "Episode 1: Onikakushi");
        assert_eq!(format_discord_route("Arcueid"), "Arcueid Route");
        assert_eq!(format_discord_route("Zero Arc"), "Zero Arc");
        assert_eq!(format_discord_route("   "), "");
    }

    #[test]
    fn test_build_discord_fields_supports_app_name_and_unicode_guards() {
        let vn = VisualNovel {
            title: "Soukou Akki Muramasa".to_string(),
            active_route: Some("Hero".to_string()),
            ..Default::default()
        };
        let default_settings = AppSettings::default();
        assert_eq!(
            build_discord_fields(&vn, &default_settings),
            (
                Some("Soukou Akki Muramasa".to_string()),
                Some("Reading".to_string()),
                Some("Hero Route".to_string()),
            )
        );

        let named_settings = AppSettings {
            discord_app_name: "Yakata".to_string(),
            ..Default::default()
        };
        assert_eq!(
            build_discord_fields(&vn, &named_settings),
            (
                Some("Yakata".to_string()),
                Some("Reading Soukou Akki Muramasa".to_string()),
                Some("Hero Route".to_string()),
            )
        );

        let single_cjk = VisualNovel {
            title: "空".to_string(),
            ..Default::default()
        };
        assert_eq!(build_discord_fields(&single_cjk, &default_settings).0, None);
        assert_eq!(validate_discord_image_url("  https://t.vndb.org/cv/1.jpg  "), Some("https://t.vndb.org/cv/1.jpg".to_string()));
        assert_eq!(validate_discord_image_url("C:\\local\\cover.png"), None);
    }
}
