use dioxus::prelude::*;

#[component]
pub fn SettingsView(
    discord_rich_presence_enabled: bool,
    discord_status_text: String,
    discord_show_active_route: bool,
    discord_custom_cover_url: String,
    data_dir_text: String,
    custom_background_path: Option<String>,
    leproc_path: Option<String>,
    blur_nsfw: bool,
    on_discord_rich_presence_change: EventHandler<bool>,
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
) -> Element {
    let mut discord_status_text_draft = use_signal(|| discord_status_text.clone());
    let mut discord_custom_cover_url_draft = use_signal(|| discord_custom_cover_url.clone());
    let discord_status_text_value = discord_status_text_draft.read().clone();
    let discord_custom_cover_url_value = discord_custom_cover_url_draft.read().clone();
    rsx! {
        section { class: "settings-panel",
            h2 { "Settings" }
            div { class: "settings-section",
                h3 { "Appearance" }
                div { class: "setting-row",
                    span { "Background wallpaper" }
                    if let Some(ref path) = custom_background_path {
                        code { class: "setting-path", "{path}" }
                    } else {
                        span { class: "setting-help", "Default Yakata wallpaper" }
                    }
                }
                div { class: "setting-button-row",
                    button {
                        class: "fp-button",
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
                        "Choose background image"
                    }
                    if custom_background_path.is_some() {
                        button {
                            class: "fp-button",
                            onclick: move |_| {
                                on_custom_background_path_change.call(None);
                            },
                            "Reset to default background"
                        }
                    }
                }
                div { class: "setting-row",
                    label { class: "checkbox-row",
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: blur_nsfw,
                            onchange: move |event| {
                                on_blur_nsfw_change.call(event.checked());
                            },
                        }
                        span { "Blur 18+ covers" }
                    }
                    p { class: "setting-help", "Blur 18+ covers until hovered." }
                }
            }
            if cfg!(target_os = "windows") {
                div { class: "settings-section",
                    h3 { "Locale Emulator" }
                    div { class: "setting-row",
                        span { "LEProc.exe path" }
                        if let Some(ref path) = leproc_path {
                            code { class: "setting-path", "{path}" }
                        } else {
                            span { class: "setting-help", "Not configured" }
                        }
                    }
                    div { class: "setting-button-row",
                        button {
                            class: "fp-button",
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
                            "Locate LEProc.exe"
                        }
                        if leproc_path.is_some() {
                            button {
                                class: "fp-button",
                                onclick: move |_| {
                                    on_leproc_path_change.call(None);
                                },
                                "Clear"
                            }
                        }
                    }
                    p { class: "setting-help", "Used to launch Japanese visual novels requiring Shift-JIS system locale." }
                }
            }
            div { class: "settings-section",
                h3 { "Discord Rich Presence" }
                div { class: "setting-row",
                    label { class: "checkbox-row",
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: discord_rich_presence_enabled,
                            onchange: move |event| {
                                on_discord_rich_presence_change.call(event.checked());
                            },
                        }
                        span { "Enable Rich Presence" }
                    }
                    p { class: "setting-help", "Show the VN being played on your Discord profile." }
                }
                label { class: "setting-row",
                    span { "Default status text" }
                    input {
                        value: "{discord_status_text_value}",
                        oninput: move |event| {
                            discord_status_text_draft.set(event.value());
                        },
                        onblur: move |_| {
                            on_discord_status_text_change.call(discord_status_text_draft.read().clone());
                        },
                    }
                }
                div { class: "setting-row",
                    label { class: "checkbox-row",
                        input {
                            class: "setting-checkbox",
                            r#type: "checkbox",
                            checked: discord_show_active_route,
                            onchange: move |event| {
                                on_discord_show_active_route_change.call(event.checked());
                            },
                        }
                        span { "Show active route" }
                    }
                }
                label { class: "setting-row",
                    span { "Custom cover URL" }
                    input {
                        value: "{discord_custom_cover_url_value}",
                        placeholder: "Leave blank to use VNDB cover",
                        oninput: move |event| {
                            discord_custom_cover_url_draft.set(event.value());
                        },
                        onblur: move |_| {
                            on_discord_custom_cover_url_change
                                .call(discord_custom_cover_url_draft.read().clone());
                        },
                    }
                }
            }
            div { class: "settings-section",
                h3 { "Data & Backup" }
                div { class: "setting-row",
                    span { "Data folder" }
                    code { class: "setting-path", "{data_dir_text}" }
                }
                div { class: "setting-button-row",
                    button {
                        class: "fp-button",
                        onclick: move |_| {
                            on_export_library.call(());
                        },
                        "Export library"
                    }
                    button {
                        class: "fp-button",
                        onclick: move |_| {
                            on_import_library.call(());
                        },
                        "Import library"
                    }
                }
                p { class: "setting-help", "Importing a JSON backup will replace the current library." }
                div { class: "setting-button-row",
                    button {
                        class: "fp-button",
                        onclick: move |_| {
                            on_open_data_folder.call(());
                        },
                        "Open data folder"
                    }
                    button {
                        class: "fp-button",
                        onclick: move |_| {
                            on_open_logs_folder.call(());
                        },
                        "Open logs folder"
                    }
                }
            }
        }
    }
}
