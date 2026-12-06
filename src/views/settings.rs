use crate::covers::{CoverCacheStats, format_byte_size};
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
    leproc_path: Option<String>,
    detected_leproc_path: Option<String>,
    blur_nsfw: bool,
    cover_cache_stats: CoverCacheStats,
    on_discord_rich_presence_change: EventHandler<bool>,
    on_discord_app_name_change: EventHandler<String>,
    on_discord_status_text_change: EventHandler<String>,
    on_discord_show_active_route_change: EventHandler<bool>,
    on_discord_custom_cover_url_change: EventHandler<String>,
    on_custom_background_path_change: EventHandler<Option<String>>,
    on_leproc_path_change: EventHandler<Option<String>>,
    on_blur_nsfw_change: EventHandler<bool>,
    on_open_data_folder: EventHandler<()>,
    on_open_logs_folder: EventHandler<()>,
    on_export_library: EventHandler<()>,
    on_import_library: EventHandler<()>,
    on_clear_cover_cache: EventHandler<()>,
) -> Element {
    let mut discord_app_name_draft = use_signal(|| discord_app_name.clone());
    let mut discord_status_text_draft = use_signal(|| discord_status_text.clone());
    let mut discord_custom_cover_url_draft = use_signal(|| discord_custom_cover_url.clone());
    let mut import_confirming = use_signal(|| false);
    let discord_app_name_value = discord_app_name_draft.read().clone();
    let discord_status_text_value = discord_status_text_draft.read().clone();
    let discord_custom_cover_url_value = discord_custom_cover_url_draft.read().clone();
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
            }
        }
    }
}
