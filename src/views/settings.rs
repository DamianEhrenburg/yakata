use crate::covers::{CoverCacheStats, format_byte_size};
use crate::updater::{UpdateState, release_tag_page_url};
use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;

#[component]
pub fn SettingsView(
    discord_rich_presence_enabled: bool,
    discord_app_name: String,
    discord_status_text: String,
    discord_show_active_route: bool,
    discord_custom_cover_url: String,
    data_dir_text: String,
    custom_background_path: Option<String>,
    adapt_theme_to_wallpaper: bool,
    translucent_panels: bool,
    leproc_path: Option<String>,
    detected_leproc_path: Option<String>,
    blur_nsfw: bool,
    vndb_api_token: String,
    vndb_auto_sync: bool,
    vndb_syncable_count: usize,
    vndb_sync_progress: Option<(usize, usize)>,
    update_state: UpdateState,
    cover_cache_stats: CoverCacheStats,
    on_discord_rich_presence_change: EventHandler<bool>,
    on_discord_app_name_change: EventHandler<String>,
    on_discord_status_text_change: EventHandler<String>,
    on_discord_show_active_route_change: EventHandler<bool>,
    on_discord_custom_cover_url_change: EventHandler<String>,
    on_custom_background_path_change: EventHandler<Option<String>>,
    on_adapt_theme_change: EventHandler<bool>,
    on_translucent_panels_change: EventHandler<bool>,
    on_leproc_path_change: EventHandler<Option<String>>,
    on_blur_nsfw_change: EventHandler<bool>,
    on_vndb_token_change: EventHandler<String>,
    on_vndb_auto_sync_change: EventHandler<bool>,
    on_vndb_sync_all: EventHandler<String>,
    on_check_updates: EventHandler<()>,
    on_install_update: EventHandler<String>,
    on_open_data_folder: EventHandler<()>,
    on_open_logs_folder: EventHandler<()>,
    on_export_library: EventHandler<()>,
    on_import_library: EventHandler<()>,
    on_clear_cover_cache: EventHandler<()>,
) -> Element {
    let mut discord_app_name_draft = use_signal(|| discord_app_name.clone());
    let mut discord_status_text_draft = use_signal(|| discord_status_text.clone());
    let mut discord_custom_cover_url_draft = use_signal(|| discord_custom_cover_url.clone());
    let mut vndb_token_draft = use_signal(|| vndb_api_token.clone());
    let mut import_confirming = use_signal(|| false);
    let discord_app_name_value = discord_app_name_draft.read().clone();
    let discord_status_text_value = discord_status_text_draft.read().clone();
    let discord_custom_cover_url_value = discord_custom_cover_url_draft.read().clone();
    let vndb_token_value = vndb_token_draft.read().clone();
    let has_vndb_token = !vndb_token_value.trim().is_empty();
    let vndb_is_syncing = vndb_sync_progress.is_some();
    let vndb_sub_toggle_class = if has_vndb_token {
        "setting-item-row setting-toggle-row"
    } else {
        "setting-item-row setting-toggle-row disabled"
    };
    let vndb_sub_row_class = if has_vndb_token {
        "setting-item-row"
    } else {
        "setting-item-row disabled"
    };
    let vndb_sync_help = if let Some((done, total)) = vndb_sync_progress {
        format!("Syncing {done} of {total}...")
    } else if vndb_syncable_count == 0 {
        "No VNDB-linked novels with a status or rating".to_string()
    } else {
        let noun = if vndb_syncable_count == 1 {
            "novel"
        } else {
            "novels"
        };
        format!("Push status and rating for {vndb_syncable_count} linked {noun}")
    };
    let update_help = match &update_state {
        UpdateState::Idle => "Checks GitHub Releases and verifies SHA-256 checksums".to_string(),
        UpdateState::Checking => "Checking GitHub Releases...".to_string(),
        UpdateState::UpToDate => "Up to date".to_string(),
        UpdateState::Available(tag) => format!("Version {tag} is available"),
        UpdateState::Downloading {
            tag,
            percent: Some(pct),
        } => format!("Downloading {tag} ({pct}%)..."),
        UpdateState::Downloading { tag, percent: None } => format!("Downloading {tag}..."),
        UpdateState::Installing(tag) => format!("Starting {tag} update..."),
    };
    let update_busy = update_state.is_busy();
    let available_update_tag = match &update_state {
        UpdateState::Available(tag) => Some(tag.clone()),
        _ => None,
    };
    let discord_sub_row_class = if discord_rich_presence_enabled {
        "setting-item-row"
    } else {
        "setting-item-row disabled"
    };
    let discord_sub_toggle_class = if discord_rich_presence_enabled {
        "setting-item-row setting-toggle-row"
    } else {
        "setting-item-row setting-toggle-row disabled"
    };

    let cache_noun = if cover_cache_stats.file_count == 1 {
        "cover"
    } else {
        "covers"
    };
    let cache_summary = if cover_cache_stats.file_count == 0 {
        "No cached covers".to_string()
    } else if cover_cache_stats.unused_count > 0 {
        format!(
            "{} across {} cached {} ({} unused, {})",
            format_byte_size(cover_cache_stats.total_bytes),
            cover_cache_stats.file_count,
            cache_noun,
            cover_cache_stats.unused_count,
            format_byte_size(cover_cache_stats.unused_bytes)
        )
    } else {
        format!(
            "{} across {} cached {}",
            format_byte_size(cover_cache_stats.total_bytes),
            cover_cache_stats.file_count,
            cache_noun
        )
    };

    rsx! {
        section {
            class: "settings-panel",
            onkeydown: move |evt| {
                if evt.key() == Key::Escape && *import_confirming.read() {
                    evt.stop_propagation();
                    import_confirming.set(false);
                }
            },
            div { class: "settings-content",
                h2 { "Settings" }

                div { class: "settings-section",
                    h3 { "Appearance" }
                    div { class: "setting-item-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Background wallpaper" }
                            if let Some(ref path) = custom_background_path {
                                code { class: "setting-path", "{path}" }
                            } else {
                                span { class: "setting-help", "Default background" }
                            }
                        }
                        div { class: "setting-item-actions",
                            button {
                                class: "fp-button",
                                r#type: "button",
                                onclick: move |_| {
                                    crate::views::spawn_file_dialog(
                                        || {
                                            rfd::AsyncFileDialog::new()
                                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                                .pick_file()
                                        },
                                        move |path| {
                                            on_custom_background_path_change
                                                .call(Some(path.to_string_lossy().to_string()));
                                        },
                                    );
                                },
                                "Choose image"
                            }
                            if custom_background_path.is_some() {
                                button {
                                    class: "fp-button",
                                    r#type: "button",
                                    onclick: move |_| {
                                        on_custom_background_path_change.call(None);
                                    },
                                    "Reset"
                                }
                            }
                        }
                    }

                    label { class: "setting-item-row setting-toggle-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Adapt theme to wallpaper" }
                            span { class: "setting-help", "Match accent colors to your wallpaper" }
                        }
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: adapt_theme_to_wallpaper,
                            onchange: move |event| {
                                on_adapt_theme_change.call(event.checked());
                            },
                        }
                    }

                    label { class: "setting-item-row setting-toggle-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Translucent panels" }
                            span { class: "setting-help", "Show wallpaper through panels and cards" }
                        }
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: translucent_panels,
                            onchange: move |event| {
                                on_translucent_panels_change.call(event.checked());
                            },
                        }
                    }

                    label { class: "setting-item-row setting-toggle-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Blur 18+ covers" }
                            span { class: "setting-help", "Reveal on hover" }
                        }
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: blur_nsfw,
                            onchange: move |event| {
                                on_blur_nsfw_change.call(event.checked());
                            },
                        }
                    }
                }

                if cfg!(target_os = "windows") {
                    div { class: "settings-section",
                        h3 { "Locale Emulator" }
                        div { class: "setting-item-row",
                            div { class: "setting-item-copy",
                                span { class: "setting-item-title", "LEProc.exe path" }
                                if let Some(path) = leproc_path.as_ref().or(detected_leproc_path.as_ref()) {
                                    code { class: "setting-path", "{path}" }
                                    span { class: "setting-help", "Used for Shift-JIS games" }
                                } else {
                                    span { class: "setting-help", "Not detected. Used for Shift-JIS games" }
                                }
                            }
                            div { class: "setting-item-actions",
                                button {
                                    class: "fp-button",
                                    r#type: "button",
                                    onclick: move |_| {
                                        crate::views::spawn_file_dialog(
                                            || {
                                                rfd::AsyncFileDialog::new()
                                                    .add_filter("Executable", &["exe"])
                                                    .pick_file()
                                            },
                                            move |path| {
                                                on_leproc_path_change
                                                    .call(Some(path.to_string_lossy().to_string()));
                                            },
                                        );
                                    },
                                    "Locate"
                                }
                                if leproc_path.is_some() {
                                    button {
                                        class: "fp-button",
                                        r#type: "button",
                                        onclick: move |_| {
                                            on_leproc_path_change.call(None);
                                        },
                                        "Clear"
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "settings-section",
                    h3 { "Discord Rich Presence" }
                    label { class: "setting-item-row setting-toggle-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Enable Rich Presence" }
                            span { class: "setting-help", "Show current novel on Discord" }
                        }
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: discord_rich_presence_enabled,
                            onchange: move |event| {
                                on_discord_rich_presence_change.call(event.checked());
                            },
                        }
                    }

                    label { class: "{discord_sub_toggle_class}",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Show active route" }
                        }
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            disabled: !discord_rich_presence_enabled,
                            checked: discord_show_active_route,
                            onchange: move |event| {
                                on_discord_show_active_route_change.call(event.checked());
                            },
                        }
                    }

                    div { class: "{discord_sub_row_class}",
                        label { class: "setting-item-title", r#for: "setting-discord-app-name", "App name" }
                        input {
                            id: "setting-discord-app-name",
                            class: "setting-text-input",
                            disabled: !discord_rich_presence_enabled,
                            value: "{discord_app_name_value}",
                            placeholder: "Leave blank to show novel title",
                            oninput: move |event| {
                                discord_app_name_draft.set(event.value());
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    on_discord_app_name_change
                                        .call(discord_app_name_draft.read().clone());
                                }
                            },
                            onblur: move |_| {
                                on_discord_app_name_change
                                    .call(discord_app_name_draft.read().clone());
                            },
                        }
                    }

                    div { class: "{discord_sub_row_class}",
                        label { class: "setting-item-title", r#for: "setting-discord-status", "Default status text" }
                        input {
                            id: "setting-discord-status",
                            class: "setting-text-input",
                            disabled: !discord_rich_presence_enabled,
                            value: "{discord_status_text_value}",
                            oninput: move |event| {
                                discord_status_text_draft.set(event.value());
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    on_discord_status_text_change
                                        .call(discord_status_text_draft.read().clone());
                                }
                            },
                            onblur: move |_| {
                                on_discord_status_text_change.call(discord_status_text_draft.read().clone());
                            },
                        }
                    }

                    div { class: "{discord_sub_row_class}",
                        label { class: "setting-item-title", r#for: "setting-discord-cover", "Custom cover URL" }
                        input {
                            id: "setting-discord-cover",
                            class: "setting-text-input",
                            disabled: !discord_rich_presence_enabled,
                            value: "{discord_custom_cover_url_value}",
                            placeholder: "Leave blank to use VNDB cover",
                            oninput: move |event| {
                                discord_custom_cover_url_draft.set(event.value());
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    on_discord_custom_cover_url_change
                                        .call(discord_custom_cover_url_draft.read().clone());
                                }
                            },
                            onblur: move |_| {
                                on_discord_custom_cover_url_change
                                    .call(discord_custom_cover_url_draft.read().clone());
                            },
                        }
                    }
                }

                div { class: "settings-section",
                    h3 { "VNDB" }
                    div { class: "setting-item-row",
                        div { class: "setting-item-copy",
                            label { class: "setting-item-title", r#for: "setting-vndb-token", "API token" }
                            span { class: "setting-help", "Requires listwrite permission from your VNDB profile" }
                        }
                        input {
                            id: "setting-vndb-token",
                            class: "setting-text-input",
                            r#type: "password",
                            autocomplete: "off",
                            spellcheck: "false",
                            value: "{vndb_token_value}",
                            placeholder: "Paste VNDB API token",
                            oninput: move |event| {
                                vndb_token_draft.set(event.value());
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Enter {
                                    on_vndb_token_change.call(vndb_token_draft.read().trim().to_string());
                                }
                            },
                            onblur: move |_| {
                                on_vndb_token_change.call(vndb_token_draft.read().trim().to_string());
                            },
                        }
                    }

                    label { class: "{vndb_sub_toggle_class}",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Auto-sync status & rating" }
                            span { class: "setting-help", "Push status and rating changes to VNDB (leaves notes untouched)" }
                        }
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            disabled: !has_vndb_token,
                            checked: vndb_auto_sync,
                            onchange: move |event| {
                                on_vndb_auto_sync_change.call(event.checked());
                            },
                        }
                    }

                    div { class: "{vndb_sub_row_class}",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Sync library" }
                            span { class: "setting-help", role: "status", aria_live: "polite", "{vndb_sync_help}" }
                        }
                        div { class: "setting-item-actions",
                            button {
                                class: "fp-button",
                                r#type: "button",
                                disabled: !has_vndb_token || vndb_syncable_count == 0 || vndb_is_syncing,
                                onclick: move |_| {
                                    let token = vndb_token_draft.read().trim().to_string();
                                    on_vndb_token_change.call(token.clone());
                                    on_vndb_sync_all.call(token);
                                },
                                if vndb_is_syncing { "Syncing..." } else { "Sync all" }
                            }
                        }
                    }
                }

                div { class: "settings-section",
                    h3 { "Backup & Cache" }
                    div { class: "setting-item-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Library backup" }
                            span { class: "setting-help", "Export or restore JSON" }
                        }
                        div { class: "setting-item-actions",
                            button {
                                class: "fp-button",
                                r#type: "button",
                                onclick: move |_| {
                                    on_export_library.call(());
                                },
                                "Export"
                            }
                            button {
                                class: "fp-button",
                                r#type: "button",
                                onclick: move |_| {
                                    import_confirming.set(true);
                                },
                                "Import"
                            }
                        }
                    }

                    if *import_confirming.read() {
                        div { class: "settings-confirm-bar",
                            span { "This replaces your current library and play history. Continue?" }
                            div { class: "settings-confirm-actions",
                                button {
                                    class: "fp-button settings-confirm-cancel",
                                    r#type: "button",
                                    onclick: move |_| {
                                        import_confirming.set(false);
                                    },
                                    "Cancel"
                                }
                                button {
                                    class: "fp-button settings-confirm-proceed",
                                    r#type: "button",
                                    onclick: move |_| {
                                        import_confirming.set(false);
                                        on_import_library.call(());
                                    },
                                    "Select file"
                                }
                            }
                        }
                    }

                    div { class: "setting-item-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "Cached cover art" }
                            span { class: "setting-help setting-cache-summary", "{cache_summary}" }
                        }
                        div { class: "setting-item-actions",
                            button {
                                class: "fp-button",
                                r#type: "button",
                                disabled: cover_cache_stats.unused_count == 0,
                                title: if cover_cache_stats.unused_count == 0 {
                                    "No unused cover files"
                                } else {
                                    "Delete cached covers not in library"
                                },
                                onclick: move |_| {
                                    on_clear_cover_cache.call(());
                                },
                                "Clear unused"
                            }
                        }
                    }

                    div { class: "setting-item-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title", "App folders" }
                            code { class: "setting-path", "{data_dir_text}" }
                        }
                        div { class: "setting-item-actions",
                            button {
                                class: "fp-button",
                                r#type: "button",
                                onclick: move |_| {
                                    on_open_data_folder.call(());
                                },
                                "Open data"
                            }
                            button {
                                class: "fp-button",
                                r#type: "button",
                                onclick: move |_| {
                                    on_open_logs_folder.call(());
                                },
                                "Open logs"
                            }
                        }
                    }
                }

                div { class: "settings-section",
                    h3 { "Updates" }
                    div { class: "setting-item-row",
                        div { class: "setting-item-copy",
                            span { class: "setting-item-title",
                                {format!("Yakata v{}", env!("CARGO_PKG_VERSION"))}
                            }
                            span { class: "setting-help", role: "status", aria_live: "polite", "{update_help}" }
                        }
                        div { class: "setting-item-actions",
                            if let Some(tag) = available_update_tag {
                                {
                                    let install_tag = tag.clone();
                                    let release_url = release_tag_page_url(&tag);
                                    rsx! {
                                        button {
                                            class: "fp-button",
                                            r#type: "button",
                                            onclick: move |_| {
                                                let _ = crate::system::open_url(&release_url);
                                            },
                                            "Release notes"
                                        }
                                        button {
                                            class: "fp-button",
                                            r#type: "button",
                                            onclick: move |_| {
                                                on_install_update.call(install_tag.clone());
                                            },
                                            "Install {tag}"
                                        }
                                    }
                                }
                            } else {
                                button {
                                    class: "fp-button",
                                    r#type: "button",
                                    disabled: update_busy,
                                    onclick: move |_| {
                                        on_check_updates.call(());
                                    },
                                    if matches!(update_state, UpdateState::Checking) {
                                        "Checking..."
                                    } else if matches!(update_state, UpdateState::Downloading { .. }) {
                                        "Downloading..."
                                    } else if matches!(update_state, UpdateState::Installing(_)) {
                                        "Installing..."
                                    } else {
                                        "Check for updates"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
