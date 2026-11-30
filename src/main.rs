mod covers;
mod discord_presence;
mod game_process;
mod launcher;
mod logs;
mod models;
mod storage;
mod system;
mod views;
mod vn_markup;
mod vndb;
mod wine;

use covers::cache_cover_image;
use discord_presence::DiscordPresence;
#[cfg(target_os = "linux")]
use launcher::install_steam_tool_wrapper;
use launcher::{LaunchOptions, ToolLaunch, launch_executable, launch_steam_tool, parse_launch_environment};

use logs::{launch_logs_dir, new_launch_log_path, update_latest_launch_log};
use models::{
    AppNotification, AppSettings, LaunchMode, LibraryFilterMode, LibrarySortMode,
    NotificationLevel, NovelStatus, PlaySession, StoryRoute, VisualNovel, default_umu_game_id,
};
use storage::{
    yakata_data_dir, load_library, load_settings, save_library,
    save_settings,
};
use system::{is_flatpak_document_portal_path, open_folder, umu_launcher_is_available};
use views::{
    AddVnForm, DetailView, Dropdown, DropdownOption, LibraryView, NewVN, SettingsView,
    invalidate_cover_cache, local_path_to_data_url,
    icons::{CloseIcon, PlusIcon, SortArrowIcon, WindowCloseIcon, WindowMaxIcon, WindowMinIcon},
};

use chrono::Utc;
use dioxus::desktop::{
    Config, WindowBuilder, icon_from_memory,
    tao::{
        dpi::LogicalSize,
        event::{Event, WindowEvent},
        window::ResizeDirection,
    },
};
use dioxus::prelude::*;
use std::collections::HashSet;
use std::sync::{OnceLock, mpsc};
use std::thread;

const MAIN_CSS: Asset = asset!("/assets/main.css");
const BG_IMAGE: Asset = asset!("/assets/yakata_bg.jpg");
const LOGO_IMAGE: Asset = asset!("/assets/yakatalogo.png");
static SAVE_JOB_TX: OnceLock<mpsc::Sender<SaveJob>> = OnceLock::new();

fn flush_save_jobs_on(tx: &mpsc::Sender<SaveJob>) {
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    if tx.send(SaveJob::Flush(done_tx)).is_ok() {
        let _ = done_rx.recv_timeout(std::time::Duration::from_secs(2));
    }
}

fn flush_save_jobs() {
    if let Some(tx) = SAVE_JOB_TX.get() {
        flush_save_jobs_on(tx);
    }
}

fn main() {
    let config = Config::new()
        .with_custom_head(r#"<meta name="color-scheme" content="dark"><style>html,body{background-color:#0b0c10;margin:0;}.logo-image{max-width:140px;height:auto;}.app-frame{visibility:hidden;}</style>"#.to_string())
        .with_custom_event_handler(|event, _| {
            if matches!(
                event,
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                }
            ) {
                flush_save_jobs();
            }
        })
        .with_window(
        WindowBuilder::new()
            .with_title("Yakata")
            .with_inner_size(LogicalSize::new(1340.0, 840.0))
            .with_min_inner_size(LogicalSize::new(960.0, 640.0))
            .with_decorations(false),
    );

    let config = match icon_from_memory(include_bytes!("../assets/favicon.ico")) {
        Ok(icon) => config.with_icon(icon),
        Err(error) => {
            eprintln!("Could not load app icon: {error}");
            config
        }
    };

    dioxus::LaunchBuilder::desktop()
        .with_cfg(config)
        .launch(App);
}

#[derive(Debug, Clone, PartialEq)]
enum AppView {
    Library,
    Settings,
}

#[component]
fn ResizeHandle(class: String, direction: ResizeDirection) -> Element {
    let window = dioxus::desktop::window();

    rsx! {
        div {
            class: "resize-handle {class}",

            onmousedown: move |_| {
                if let Err(error) = window.drag_resize_window(direction) {
                    eprintln!("Could not begin resizing window: {error}");
                }
            },
        }
    }
}

#[derive(Debug)]
enum SaveJob {
    Library {
        data: Vec<VisualNovel>,
        error_message: String,
    },
    Settings(AppSettings),
    Flush(mpsc::SyncSender<()>),
}

#[component]
fn BackgroundStyle(custom_path: Option<String>) -> Element {
    let bg_style = match custom_path.as_deref().and_then(local_path_to_data_url) {
        Some(url) => format!("--app-bg-image: url('{url}');"),
        None => format!("--app-bg-image: url('{BG_IMAGE}');"),
    };
    rsx! {
        style {
            r#".app-frame {{ {bg_style} }}"#
        }
    }
}

#[component]
fn App() -> Element {
    let saved_library = match load_library() {
        Ok(library) => library,
        Err(error) => {
            println!("Could not load library: {error}");
            Vec::new()
        }
    };

    let saved_settings = match load_settings() {
        Ok(settings) => settings,
        Err(error) => {
            println!("Could not load settings: {error}");
            AppSettings::default()
        }
    };

    let mut vns = use_signal(move || saved_library);
    let mut selected_vn_id = use_signal(|| None::<u64>);

    let selected_vn_id_value = *selected_vn_id.read();

    let selected_vn = match selected_vn_id_value {
        Some(id) => vns.read().iter().find(|vn| vn.id == id).cloned(),
        None => None,
    };

    let saved_library_sort_mode = saved_settings.library_sort_mode.clone();
    let saved_sort_descending = saved_settings.library_sort_descending;
    let saved_favourites_only = saved_settings.filter_favourites_only
        || matches!(saved_settings.library_filter_mode, LibraryFilterMode::Favourites);
    let saved_status_filter = saved_settings.filter_status.or(match saved_settings.library_filter_mode {
        LibraryFilterMode::Status(status) => Some(status),
        _ => None,
    });

    let mut selected_tag_filter = use_signal(|| None::<String>);
    let selected_tag = selected_tag_filter.read().clone();

    let mut settings = use_signal(move || saved_settings);

    let mut search_query = use_signal(String::new);
    let mut show_add_form = use_signal(|| false);

    let mut library_sort_mode = use_signal(|| saved_library_sort_mode);
    let selected_sort_mode = library_sort_mode.read().clone();
    let mut sort_descending = use_signal(|| saved_sort_descending);
    let is_sort_descending = *sort_descending.read();

    let mut favourites_only = use_signal(|| saved_favourites_only);
    let is_favourites_only = *favourites_only.read();

    let mut selected_status_filter = use_signal(|| saved_status_filter);
    let current_status_filter = *selected_status_filter.read();

    let umu_is_available = use_hook(umu_launcher_is_available);

    let mut notification = use_signal(|| {
        if cfg!(target_os = "linux") && !umu_is_available {
            Some(AppNotification {
                level: NotificationLevel::Warning,
                message: "UMU Launcher was not found. Proton launches will not work until UMU is installed."
                    .to_string(),
            })
        } else {
            None
        }
    });
    let save_tx = use_hook(|| {
        provide_context(notification);

        let (job_tx, job_rx) = mpsc::channel::<SaveJob>();
        let (err_tx, mut err_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let _ = SAVE_JOB_TX.set(job_tx.clone());

        std::thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                match job {
                    SaveJob::Library { data, error_message } => {
                        if let Err(error) = save_library(data) {
                            eprintln!("{error_message}: {error}");
                            let _ = err_tx.send(format!("{error_message}: {error}"));
                        }
                    }
                    SaveJob::Settings(settings) => {
                        if let Err(error) = save_settings(settings) {
                            eprintln!("Could not save settings: {error}");
                            let _ = err_tx.send(format!("Could not save settings: {error}"));
                        }
                    }
                    SaveJob::Flush(done_tx) => {
                        let _ = done_tx.send(());
                    }
                }
            }
        });

        let mut error_notification = notification;
        spawn(async move {
            while let Some(error_message) = err_rx.recv().await {
                error_notification.set(Some(AppNotification {
                    level: NotificationLevel::Error,
                    message: error_message,
                }));
            }
        });

        provide_context(job_tx.clone());
        job_tx
    });

    let mut notification_token = use_signal(|| 0u64);
    use_effect(move || {
        if notification.read().is_some() {
            let current_token = *notification_token.peek() + 1;
            notification_token.set(current_token);
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                if *notification_token.peek() == current_token {
                    notification.set(None);
                }
            });
        }
    });

    let mut running_vn_ids = use_signal(HashSet::<u64>::new);
    let save_tx_for_sessions = save_tx.clone();
    let session_tx = use_hook(|| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, Option<PlaySession>)>();
        let mut vns_signal = vns;
        let mut running_signal = running_vn_ids;
        let save_tx = save_tx_for_sessions;
        spawn(async move {
            while let Some((vn_id, maybe_session)) = rx.recv().await {
                running_signal.write().remove(&vn_id);
                let Some(session) = maybe_session else {
                    continue;
                };
                let mut found = false;
                for vn in vns_signal.write().iter_mut() {
                    if vn.id == vn_id {
                        vn.play_sessions.push(session.clone());
                        found = true;
                        break;
                    }
                }
                if found {
                    let _ = save_tx.send(SaveJob::Library {
                        data: vns_signal.read().clone(),
                        error_message: "Could not save play session".to_string(),
                    });
                }
            }
        });
        tx
    });

    let available_update = use_signal(|| None::<String>);
    use_hook(|| {
        let mut update_signal = available_update;
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            if let Some(tag) = system::check_latest_github_release().await {
                update_signal.set(Some(tag));
            }
        });
    });

    let mut current_view = use_signal(|| AppView::Library);
    let selected_view = current_view.read().clone();

    let search_text = search_query.read().to_lowercase();

    let mut available_tags: Vec<String> =
        vns.read().iter().flat_map(|vn| vn.tags.clone()).collect();

    available_tags.sort_by_key(|tag| tag.to_lowercase());
    available_tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));

    let mut filtered_vns: Vec<VisualNovel> = vns
        .read()
        .iter()
        .filter(|vn| {
            let matches_search = vn.title.to_lowercase().contains(&search_text);

            let matches_filter = (!is_favourites_only || vn.is_favourite)
                && match current_status_filter {
                    Some(status) => vn.status == Some(status),
                    None => true,
                };

            let matches_tag = match selected_tag.clone() {
                Some(tag) => vn
                    .tags
                    .iter()
                    .any(|vn_tag| vn_tag.eq_ignore_ascii_case(&tag)),
                None => true,
            };

            matches_search && matches_filter && matches_tag
        })
        .cloned()
        .collect();

    match selected_sort_mode {
        LibrarySortMode::Added => {
            if is_sort_descending {
                filtered_vns.sort_by_key(|a| std::cmp::Reverse(a.id));
            } else {
                filtered_vns.sort_by_key(|a| a.id);
            }
        }
        LibrarySortMode::RatingDesc => {
            if is_sort_descending {
                filtered_vns.sort_by_key(|a| std::cmp::Reverse(a.rating.unwrap_or(0)));
            } else {
                filtered_vns.sort_by_key(|a| a.rating.unwrap_or(0));
            }
        }
        LibrarySortMode::TitleAsc | LibrarySortMode::TitleDesc => {
            if is_sort_descending {
                filtered_vns.sort_by_cached_key(|a| std::cmp::Reverse(a.title.to_lowercase()));
            } else {
                filtered_vns.sort_by_cached_key(|a| a.title.to_lowercase());
            }
        }
        LibrarySortMode::LastPlayed => {
            if is_sort_descending {
                filtered_vns.sort_by_cached_key(|a| std::cmp::Reverse(latest_played_at(a)));
            } else {
                filtered_vns.sort_by_cached_key(latest_played_at);
            }
        }
        LibrarySortMode::MostPlaytime => {
            if is_sort_descending {
                filtered_vns.sort_by_cached_key(|a| std::cmp::Reverse(total_playtime_seconds(a)));
            } else {
                filtered_vns.sort_by_cached_key(total_playtime_seconds);
            }
        }
    }

    let is_filtered_empty = filtered_vns.is_empty();

    let desktop = dioxus::desktop::window();
    let drag_win = desktop.clone();
    let min_win = desktop.clone();
    let max_win = desktop.clone();
    let close_win = desktop.clone();

    let data_dir_text = use_hook(|| match yakata_data_dir() {
        Ok(path) => path.display().to_string(),
        Err(error) => format!("Could not find data folder: {error}"),
    });

    let wine_runners = use_hook(wine::detect_wine_runners);
    let proton_runners = use_hook(wine::detect_proton_runners);
    let steam_prefixes = use_hook(wine::detect_steam_prefixes);

    let steam_launch_option = use_hook(|| {
        #[cfg(target_os = "linux")]
        {
            install_steam_tool_wrapper()
                .unwrap_or_else(|error| format!("Could not install Steam wrapper: {error}"))
        }

        #[cfg(not(target_os = "linux"))]
        {
            String::new()
        }
    });

    let session_tx_for_launch = session_tx.clone();

    rsx! {
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        BackgroundStyle {
            custom_path: settings.read().custom_background_path.clone(),
        }

        main {
            class: "app-frame",

            ResizeHandle { class: "resize-north", direction: ResizeDirection::North }
            ResizeHandle {
                class: "resize-north-east",
                direction: ResizeDirection::NorthEast,
            }
            ResizeHandle { class: "resize-east", direction: ResizeDirection::East }
            ResizeHandle {
                class: "resize-south-east",
                direction: ResizeDirection::SouthEast,
            }
            ResizeHandle { class: "resize-south", direction: ResizeDirection::South }
            ResizeHandle {
                class: "resize-south-west",
                direction: ResizeDirection::SouthWest,
            }
            ResizeHandle { class: "resize-west", direction: ResizeDirection::West }
            ResizeHandle {
                class: "resize-north-west",
                direction: ResizeDirection::NorthWest,
            }

            div { class: "ambient-overlay" }

            div { class: "win-titlebar",

                div {
                    class: "win-drag-region",

                    onmousedown: move |_| {
                        drag_win.drag();
                    },

                    span { class: "win-title", "Yakata" }
                }

                div { class: "win-controls",

                    button {
                        class: "win-control-button",
                        onclick: move |_| {
                            min_win.set_minimized(true);
                        },

                        WindowMinIcon {}
                    }

                    button {
                        class: "win-control-button",
                        onclick: move |_| {
                            max_win.toggle_maximized();
                        },

                        WindowMaxIcon {}
                    }

                    button {
                        class: "win-control-button close",
                        onclick: move |_| {
                            flush_save_jobs();
                            close_win.close();
                        },

                        WindowCloseIcon {}
                    }
                }
            }

            if let Some(active_notification) = notification.read().clone() {
                div {
                    class: match active_notification.level {
                        NotificationLevel::Info => "notification-banner info",
                        NotificationLevel::Warning => "notification-banner warning",
                        NotificationLevel::Error => "notification-banner error",
                    },

                    span { "{active_notification.message}" }

                    button {
                        class: "notification-dismiss",
                        title: "Dismiss notification",

                        onclick: move |_| {
                            notification.set(None);
                        },

                        CloseIcon { size: 12 }
                    }
                }
            }

            div { class: "app-body",

                aside { class: "sidebar",

                    div { class: "logo",

                        img {
                            class: "logo-image",
                            src: LOGO_IMAGE,
                            alt: "Yakata",
                        }
                    }

                    nav { class: "sidebar-nav",

                        button {
                            class: if selected_view == AppView::Library { "nav-item active" } else { "nav-item" },

                            onclick: move |_| {
                                current_view.set(AppView::Library);
                            },

                            "Library"
                        }
                        div { class: "sidebar-bottom",
                            if let Some(ref tag) = *available_update.read() {
                                div { class: "sidebar-update-wrapper",
                                    button {
                                        class: "sidebar-update-item",
                                        title: "Open release page on GitHub",
                                        onclick: move |_| {
                                            let _ = system::open_url("https://github.com/DamianEhrenburg/yakata/releases/latest");
                                        },
                                        "Update {tag}"
                                    }
                                }
                            }
                            button {
                                class: if selected_view == AppView::Settings { "nav-item active" } else { "nav-item" },

                                onclick: move |_| {
                                    current_view.set(AppView::Settings);
                                },

                                "Settings"
                            }
                        }
                    }
                }

                section { class: if selected_view == AppView::Library { "main-area" } else { "main-area settings-view" },

                    if selected_view == AppView::Library {
                        header { class: "topbar",

                            input {
                                class: "search-input",
                                placeholder: "Search visual novels...",
                                value: "{search_query}",

                                oninput: move |event| {
                                    search_query.set(event.value());
                                },
                            }

                            div { class: "topbar-select-field sort-field",
                                span { class: "topbar-select-label", "Sort by" }

                                div { class: "topbar-sort-group",
                                    Dropdown {
                                        options: vec![
                                            DropdownOption::new("added", "Added"),
                                            DropdownOption::new("title", "Title"),
                                            DropdownOption::new("rating", "Rating"),
                                            DropdownOption::new("last-played", "Last Played"),
                                            DropdownOption::new("most-playtime", "Playtime"),
                                        ],
                                        selected_value: match selected_sort_mode {
                                            LibrarySortMode::Added => "added",
                                            LibrarySortMode::RatingDesc => "rating",
                                            LibrarySortMode::TitleAsc | LibrarySortMode::TitleDesc => "title",
                                            LibrarySortMode::LastPlayed => "last-played",
                                            LibrarySortMode::MostPlaytime => "most-playtime",
                                        }.to_string(),
                                        on_select: move |val: String| {
                                            let (sort_mode, default_desc) = match val.as_str() {
                                                "rating" => (LibrarySortMode::RatingDesc, true),
                                                "title" => (LibrarySortMode::TitleAsc, false),
                                                "last-played" => (LibrarySortMode::LastPlayed, true),
                                                "most-playtime" => (LibrarySortMode::MostPlaytime, true),
                                                _ => (LibrarySortMode::Added, true),
                                            };

                                            sort_descending.set(default_desc);
                                            library_sort_mode.set(sort_mode.clone());
                                            settings.write().library_sort_mode = sort_mode;
                                            settings.write().library_sort_descending = default_desc;
                                            save_settings_or_log(&settings);
                                        },
                                    }

                                    button {
                                        class: "topbar-sort-direction-btn",
                                        r#type: "button",
                                        title: if is_sort_descending { "Sort descending" } else { "Sort ascending" },
                                        onclick: move |_| {
                                            let new_dir = !*sort_descending.read();
                                            sort_descending.set(new_dir);
                                            settings.write().library_sort_descending = new_dir;
                                            save_settings_or_log(&settings);
                                        },
                                        SortArrowIcon { descending: is_sort_descending, size: 15 }
                                    }
                                }
                            }

                            div { class: "topbar-select-field view-field",
                                span { class: "topbar-select-label", "View" }

                                div { class: "topbar-segmented-control",
                                    button {
                                        class: if !is_favourites_only { "topbar-segment active" } else { "topbar-segment" },

                                        onclick: move |_| {
                                            favourites_only.set(false);
                                            settings.write().filter_favourites_only = false;
                                            settings.write().library_filter_mode = LibraryFilterMode::All;
                                            save_settings_or_log(&settings);
                                        },

                                        "All"
                                    }

                                    button {
                                        class: if is_favourites_only { "topbar-segment active" } else { "topbar-segment" },

                                        onclick: move |_| {
                                            favourites_only.set(true);
                                            settings.write().filter_favourites_only = true;
                                            save_settings_or_log(&settings);
                                        },

                                        "Favourites"
                                    }
                                }
                            }

                            div { class: "topbar-select-field status-field",
                                span { class: "topbar-select-label", "Status" }

                                Dropdown {
                                    options: {
                                        let mut opts = vec![DropdownOption::new("all", "All Statuses")];
                                        opts.extend(NovelStatus::all().iter().map(|s| DropdownOption::new(s.key(), s.as_str())));
                                        opts
                                    },
                                    selected_value: current_status_filter
                                        .map(|s| s.key())
                                        .unwrap_or("all")
                                        .to_string(),
                                    on_select: move |val: String| {
                                        let status_filter = NovelStatus::from_key(&val);
                                        selected_status_filter.set(status_filter);
                                        settings.write().filter_status = status_filter;
                                        save_settings_or_log(&settings);
                                    },
                                }
                            }

                            div { class: "topbar-select-field tag-field",
                                span { class: "topbar-select-label", "Tag" }

                                {
                                    let mut tag_opts = vec![DropdownOption::new("", "All Tags")];
                                    for tag in available_tags {
                                        tag_opts.push(DropdownOption::new(tag.clone(), tag.clone()));
                                    }
                                    let cur_tag = selected_tag.clone().unwrap_or_default();
                                    rsx! {
                                        Dropdown {
                                            options: tag_opts,
                                            selected_value: cur_tag,
                                            on_select: move |val: String| {
                                                if val.is_empty() {
                                                    selected_tag_filter.set(None);
                                                } else {
                                                    selected_tag_filter.set(Some(val));
                                                }
                                            },
                                        }
                                    }
                                }
                            }

                            button {
                                class: "icon-button",
                                onclick: move |_| {
                                    let next_value = !*show_add_form.read();
                                    show_add_form.set(next_value);
                                },

                                PlusIcon { size: 18 }
                            }

                        }
                    }

                    if selected_view == AppView::Library {
                        div {
                            class: if is_filtered_empty { "app-layout empty-library-mode" } else { "app-layout" },
                            section { class: "library-column",

                                if *show_add_form.read() {
                                    div { class: "add-vn-overlay",
                                        div { class: "add-vn-modal",
                                            AddVnForm {
                                                blur_nsfw: settings.read().blur_nsfw,
                                                existing_titles: vns.read().iter().map(|vn| vn.title.clone()).collect(),
                                                existing_vndb_ids: vns.read().iter().filter_map(|vn| vn.vndb_id.clone()).collect(),
                                                on_close: move |_| {
                                                    show_add_form.set(false);
                                                },

                                                on_add: move |new_vn: NewVN| {
                                                    let is_duplicate_title = vns.read().iter().any(|vn| vn.title.trim().eq_ignore_ascii_case(new_vn.title.trim()));
                                                    let is_duplicate_id = new_vn.vndb_id.as_ref().is_some_and(|id| {
                                                        vns.read().iter().any(|vn| vn.vndb_id.as_deref() == Some(id.as_str()))
                                                    });
                                                    if is_duplicate_title || is_duplicate_id {
                                                        notification.set(Some(AppNotification {
                                                            level: NotificationLevel::Warning,
                                                            message: format!("\"{}\" is already in your library.", new_vn.title),
                                                        }));
                                                        return;
                                                    }

                                                    let next_id = vns
                                                        .read()
                                                        .iter()
                                                        .map(|vn| vn.id)
                                                        .max()
                                                        .unwrap_or(0)
                                                        + 1;

                                                    let cover_url = new_vn.cover_url.clone();

                                                    let new_vn = VisualNovel {
                                                        id: next_id,
                                                        title: new_vn.title,
                                                        cover_url: new_vn.cover_url,
                                                        description: new_vn.description,
                                                        is_favourite: false,
                                                        tags: new_vn.tags,
                                                        cover_path: new_vn.cover_path,
                                                        executable_path: new_vn.executable_path,
                                                        launch_mode: new_vn.launch_mode,
                                                        steam_app_id: new_vn.steam_app_id,
                                                        wine_binary: None,
                                                        wine_prefix: None,
                                                        wine_locale: None,
                                                        launch_arguments: String::new(),
                                                        launch_environment: String::new(),
                                                        proton_path: None,
                                                        umu_game_id: default_umu_game_id(),
                                                        notes: String::new(),
                                                        routes: Vec::new(),
                                                        active_route: None,
                                                        play_sessions: Vec::new(),
                                                        status: new_vn.status,
                                                        rating: new_vn.rating,
                                                        vndb_id: new_vn.vndb_id,
                                                        released: new_vn.released,
                                                        game_folder: None,
                                                        run_with_locale_emulator: new_vn.run_with_locale_emulator,
                                                        is_nsfw: new_vn.is_nsfw,
                                                    };

                                                    vns.write().push(new_vn);

                                                    if let Some(cover_url) = cover_url {
                                                        let mut vns_for_cover = vns;

                                                        spawn(async move {
                                                            match cache_cover_image(next_id, cover_url).await {
                                                                Ok(cover_path) => {
                                                                    invalidate_cover_cache(&cover_path);
                                                                    for vn in vns_for_cover
                                                                        .write()
                                                                        .iter_mut()
                                                                    {
                                                                        if vn.id == next_id {
                                                                            vn.cover_path = Some(cover_path.clone());
                                                                        }
                                                                    }
                                                                    save_vns_or_log(
                                                                        &vns_for_cover,
                                                                        "Could not save cached cover path".to_string(),
                                                                    );
                                                                }

                                                                Err(error) => {
                                                                    eprintln!("Could not cache cover image: {error}");
                                                                }
                                                            }
                                                        });
                                                    }

                                                    save_vns_or_log(&vns, "Could not save library".to_string());

                                                    show_add_form.set(false);
                                                },
                                            }
                                        }
                                    }
                                }

                                LibraryView {
                                    vns: filtered_vns,
                                    total_vns_count: vns.read().len(),
                                    selected_vn_id: selected_vn_id_value,
                                    blur_nsfw: settings.read().blur_nsfw,

                                    on_select: move |id| {
                                        selected_vn_id.set(Some(id));

                                    },

                                    on_toggle_favourite: move |id| {
                                        update_vn_and_save(
                                            &mut vns,
                                            id,
                                            move |vn| {
                                                vn.is_favourite = !vn.is_favourite;
                                            },
                                            "Could not save favourite".to_string(),
                                        );
                                    },

                                    on_open_add_form: move |_| {
                                        show_add_form.set(true);
                                    },

                                    on_reset_filters: move |_| {
                                        search_query.set(String::new());
                                        favourites_only.set(false);
                                        selected_status_filter.set(None);
                                        selected_tag_filter.set(None);
                                        settings.write().filter_favourites_only = false;
                                        settings.write().filter_status = None;
                                        settings.write().library_filter_mode = LibraryFilterMode::All;
                                        save_settings_or_log(&settings);
                                    },
                                }
                            }

                            if !is_filtered_empty {
                                aside { class: "detail-column",
                                    if let Some(vn) = selected_vn {
                                        DetailView {
                                        key: "{vn.id}",
                                        is_running: running_vn_ids.read().contains(&vn.id),
                                        active_tag_filter: selected_tag.clone(),
                                        vn,
                                        blur_nsfw: settings.read().blur_nsfw,
                                        wine_runners: wine_runners.clone(),
                                        proton_runners: proton_runners.clone(),
                                        steam_prefixes: steam_prefixes.clone(),
                                        steam_launch_option: steam_launch_option.clone(),
                                        on_toggle_favourite: move |id| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.is_favourite = !vn.is_favourite;
                                                },
                                                "Could not save favourite".to_string(),
                                            );
                                        },
                                        on_tag_click: move |tag: String| {
                                            let is_same = selected_tag_filter
                                                .read()
                                                .as_deref()
                                                .is_some_and(|current| current.eq_ignore_ascii_case(&tag));
                                            if is_same {
                                                selected_tag_filter.set(None);
                                            } else {
                                                selected_tag_filter.set(Some(tag));
                                            }
                                        },
                                        on_open_folder: move |id| {
                                            let vn = vns.read().iter().find(|vn| vn.id == id).cloned();
                                            let Some(folder) = vn.as_ref().and_then(game_process::resolve_vn_folder) else {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Warning,
                                                    message: "No game folder configured for this visual novel.".to_string(),
                                                }));
                                                return;
                                            };
                                            if let Err(error) = open_folder(&folder) {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: format!("Could not open game folder: {error}"),
                                                }));
                                            }
                                        },
                                        on_notes_change: move |(id, notes): (u64, String)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.notes = notes;
                                                },
                                                "Could not save notes".to_string(),
                                            );
                                        },

                                        on_route_add: move |(id, route_name): (u64, String)| {
                                            let trimmed_name = route_name.trim().to_string();
                                            if trimmed_name.is_empty() {
                                                return;
                                            }
                                            let new_route = StoryRoute {
                                                name: trimmed_name.clone(),
                                                completed: false,
                                                notes: None,
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    if !vn.routes.iter().any(|r| r.name.trim().eq_ignore_ascii_case(&trimmed_name)) {
                                                        vn.routes.push(new_route);
                                                    }
                                                },
                                                "Could not save route".to_string(),
                                            );
                                        },

                                        on_route_toggle: move |(id, route_name)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    for route in vn.routes.iter_mut() {
                                                        if route.name == route_name {
                                                            route.completed = !route.completed;
                                                            break;
                                                        }
                                                    }
                                                },
                                                "Could not save route completion".to_string(),
                                            );
                                        },

                                        on_executable_path_change: move |(id, path): (u64, String)| {
                                            let trimmed_path = path.trim().to_string();

                                            if is_flatpak_document_portal_path(&trimmed_path) {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: "The executable has been selected through Flatpak's temporary document portal. Move the game into a normal folder such as ~/Games, then type or select the real path."
                                                                .to_string(),
                                                        }),
                                                    );
                                                return;
                                            }
                                            let executable_path = if trimmed_path.is_empty() {
                                                None
                                            } else {
                                                Some(trimmed_path)
                                            };
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.executable_path = executable_path;
                                                },
                                                "Could not save executable path".to_string(),
                                            );
                                        },

                                        on_launch: move |id| {
                                            if running_vn_ids.read().contains(&id) {
                                                return;
                                            }
                                            let vn = vns
                                                .read()
                                                .iter()
                                                .find(|vn| vn.id == id)
                                                .cloned();

                                            let Some(vn) = vn else {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: format!("Could not find VN with id {id}."),
                                                }));
                                                return;
                                            };

                                            let presence_vn = vn.clone();

                                            if vn.launch_mode == LaunchMode::Steam && vn.steam_app_id.is_none() {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: "Steam App ID is not configured.".to_string(),
                                                }));
                                                return;
                                            }

                                            if vn.launch_mode != LaunchMode::Steam && vn.executable_path.is_none() {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Warning,
                                                    message: "No executable path saved for this VN.".to_string(),
                                                }));
                                                return;
                                            }

                                            if vn.launch_mode == LaunchMode::Proton && !umu_launcher_is_available() {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: "Could not launch VN: UMU Launcher was not found. Install umu-launcher to run games with Proton.".to_string(),
                                                }));
                                                return;
                                            }

                                            let launch_log_path = match new_launch_log_path(
                                                vn.id,
                                                vn.title.clone(),
                                            ) {
                                                Ok(path) => Some(path),
                                                Err(error) => {
                                                    notification.set(Some(AppNotification {
                                                        level: NotificationLevel::Warning,
                                                        message: format!("Could not create launch log: {error}"),
                                                    }));
                                                    None
                                                }
                                            };

                                            let launch_environment = match parse_launch_environment(
                                                vn.launch_environment.clone(),
                                            ) {
                                                Ok(environment) => environment,
                                                Err(error) => {
                                                    notification.set(Some(AppNotification {
                                                        level: NotificationLevel::Error,
                                                        message: format!("Could not launch VN: {error}"),
                                                    }));
                                                    return;
                                                }
                                            };

                                            let game_folder = game_process::resolve_vn_folder(&vn);

                                            let executable_path = vn.executable_path.clone().unwrap_or_default();
                                            let is_steam = vn.launch_mode == LaunchMode::Steam;
                                            let options = LaunchOptions {
                                                executable_path,
                                                launch_mode: vn.launch_mode,
                                                steam_app_id: vn.steam_app_id,
                                                wine_binary: vn.wine_binary,
                                                wine_prefix: vn.wine_prefix,
                                                wine_locale: vn.wine_locale,
                                                proton_path: vn.proton_path,
                                                umu_game_id: vn.umu_game_id,
                                                launch_arguments: vn.launch_arguments,
                                                launch_environment,
                                                launch_log_path: launch_log_path.clone(),
                                                run_with_locale_emulator: vn.run_with_locale_emulator,
                                                leproc_path: settings.read().leproc_path.clone(),
                                            };

                                            match launch_executable(options) {
                                                Ok(child) => {
                                                    let started_time = Utc::now();
                                                    let started_at = started_time.to_rfc3339();
                                                    let vn_id = presence_vn.id;
                                                    running_vn_ids.write().insert(vn_id);
                                                    notification.set(Some(AppNotification {
                                                        level: NotificationLevel::Info,
                                                        message: format!("Launched {}.", presence_vn.title),
                                                    }));
                                                    let discord_enabled = settings.read().discord_rich_presence_enabled;
                                                    let discord_settings = settings.read().clone();
                                                    let thread_session_tx = session_tx_for_launch.clone();
                                                    thread::spawn(move || {
                                                        let discord_presence = if discord_enabled {
                                                            match DiscordPresence::start_for_vn(
                                                                &presence_vn,
                                                                started_time,
                                                                discord_settings,
                                                            ) {
                                                                Ok(presence) => Some(presence),
                                                                Err(error) => {
                                                                    eprintln!("Could not start Discord Rich Presence: {error}");
                                                                    None
                                                                }
                                                            }
                                                        } else {
                                                            None
                                                        };
                                                        let wait_result = game_process::wait_for_game_exit(child, game_folder, is_steam);
                                                        if let Some(log_path) = launch_log_path
                                                            && let Err(error) = update_latest_launch_log(&log_path)
                                                        {
                                                            eprintln!("Could not update latest launch log: {error}");
                                                        }
                                                        let recorded_session = match wait_result {
                                                            Ok(duration_seconds) => {
                                                                if duration_seconds >= 10 {
                                                                    println!(
                                                                        "VN {vn_id} closed after {duration_seconds} seconds.",
                                                                    );
                                                                    Some(PlaySession {
                                                                        vn_id,
                                                                        started_at: started_at.clone(),
                                                                        duration_seconds,
                                                                        notes: None,
                                                                    })
                                                                } else {
                                                                    println!(
                                                                        "VN {vn_id} session lasted {duration_seconds}s (<10s), skipping save.",
                                                                    );
                                                                    None
                                                                }
                                                            }
                                                            Err(error) => {
                                                                eprintln!("Could not monitor VN process: {error}");
                                                                None
                                                            }
                                                        };
                                                        let _ = thread_session_tx.send((vn_id, recorded_session));
                                                        if let Some(presence) = discord_presence
                                                            && let Err(error) = presence.clear()
                                                        {
                                                            eprintln!("Could not clear Discord Rich Presence: {error}");
                                                        }
                                                    });
                                                }
                                                Err(error) => {
                                                    notification.set(Some(AppNotification {
                                                        level: NotificationLevel::Error,
                                                        message: format!("Could not launch VN: {error}"),
                                                    }));
                                                }
                                            }
                                        },

                                        on_run_tool: move |(id, tool_path): (u64, String)| {
                                            let vn = vns
                                                .read()
                                                .iter()
                                                .find(|vn| vn.id == id)
                                                .cloned();

                                            let Some(vn) = vn else {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: "Could not run exe: VN was not found.".to_string(),
                                                        }),
                                                    );

                                                return;
                                            };
                                            if vn.launch_mode == LaunchMode::Proton && !umu_launcher_is_available() {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: "Could not run tool: UMU Launcher was not found. Install umu-launcher to run tools with Proton."
                                                                .to_string(),
                                                        }),
                                                    );
                                                return;
                                            }
                                            let launch_environment = match parse_launch_environment(
                                                vn.launch_environment.clone(),
                                            ) {
                                                Ok(environment) => environment,
                                                Err(error) => {
                                                    notification
                                                        .set(
                                                            Some(AppNotification {
                                                                level: NotificationLevel::Error,
                                                                message: format!("Could not run tool: {error}"),
                                                            }),
                                                        );
                                                    return;
                                                }
                                            };
                                            let launch_log_path = match new_launch_log_path(
                                                vn.id,
                                                format!("{} tool", vn.title),
                                            ) {
                                                Ok(path) => Some(path),
                                                Err(error) => {
                                                    notification
                                                        .set(
                                                            Some(AppNotification {
                                                                level: NotificationLevel::Warning,
                                                                message: format!("Could not create tool log: {error}"),
                                                            }),
                                                        );
                                                    None
                                                }
                                            };
                                            let launch_result = if vn.launch_mode == LaunchMode::Steam {
                                                let app_id = if cfg!(target_os = "windows") {
                                                    vn.steam_app_id.unwrap_or(0)
                                                } else {
                                                    match vn.steam_app_id {
                                                        Some(id) => id,
                                                        None => {
                                                            notification.set(Some(AppNotification {
                                                                level: NotificationLevel::Error,
                                                                message: "Could not run tool: Steam App ID is not configured.".to_string(),
                                                            }));
                                                            return;
                                                        }
                                                    }
                                                };
                                                launch_steam_tool(
                                                    tool_path,
                                                    app_id,
                                                    launch_environment,
                                                    launch_log_path,
                                                )
                                            } else {
                                                let options = LaunchOptions {
                                                    executable_path: tool_path,
                                                    launch_mode: vn.launch_mode,
                                                    steam_app_id: vn.steam_app_id,
                                                    wine_binary: vn.wine_binary,
                                                    wine_prefix: vn.wine_prefix,
                                                    wine_locale: vn.wine_locale,
                                                    proton_path: vn.proton_path,
                                                    umu_game_id: vn.umu_game_id,
                                                    launch_arguments: vn.launch_arguments,
                                                    launch_environment,
                                                    launch_log_path,
                                                    run_with_locale_emulator: vn.run_with_locale_emulator,
                                                    leproc_path: settings.read().leproc_path.clone(),
                                                };
                                                launch_executable(options).map(|child_opt| match child_opt {
                                                    Some(child) => ToolLaunch::Process(child),
                                                    None => ToolLaunch::Queued,
                                                })
                                            };
                                            match launch_result {
                                                Ok(ToolLaunch::Queued) => {
                                                    notification.set(Some(AppNotification {
                                                        level: NotificationLevel::Info,
                                                        message: format!("Queued tool inside {}'s Steam environment.", vn.title),
                                                    }));
                                                }
                                                Ok(ToolLaunch::Process(mut child)) => {
                                                    notification
                                                        .set(
                                                            Some(AppNotification {
                                                                level: NotificationLevel::Info,
                                                                message: "Tool launched.".to_string(),
                                                            }),
                                                        );
                                                    thread::spawn(move || {
                                                        if let Err(error) = child.wait() {
                                                            println!("Could not wait for tool process: {error}");
                                                        }
                                                    });
                                                }
                                                Err(error) => {
                                                    notification
                                                        .set(
                                                            Some(AppNotification {
                                                                level: NotificationLevel::Error,
                                                                message: format!("Could not launch tool: {error}"),
                                                            }),
                                                        );
                                                }
                                            }
                                        },

                                        on_launch_mode_change: move |(id, launch_mode)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.launch_mode = launch_mode;
                                                },
                                                "Could not save launch mode".to_string(),
                                            );
                                        },

                                        on_steam_app_id_change: move |(id, steam_app_id): (u64, String)| {
                                            let steam_app_id = launcher::parse_steam_app_id(&steam_app_id);

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.steam_app_id = steam_app_id;
                                                },
                                                "Could not save Steam App ID".to_string(),
                                            );
                                        },

                                        on_wine_binary_change: move |(id, wine_binary): (u64, String)| {
                                            let wine_binary = if wine_binary.trim().is_empty() {
                                                None
                                            } else {
                                                Some(wine_binary)
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.wine_binary = wine_binary;
                                                },
                                                "Could not save Wine binary".to_string(),
                                            );
                                        },

                                        on_proton_path_change: move |(id, proton_path): (u64, String)| {
                                            let proton_path = if proton_path.trim().is_empty() {
                                                None
                                            } else {
                                                Some(proton_path)
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.proton_path = proton_path;
                                                },
                                                "Could not save Proton path".to_string(),
                                            );
                                        },

                                        on_umu_game_id_change: move |(id, umu_game_id): (u64, String)| {
                                            let umu_game_id = if umu_game_id.trim().is_empty() {
                                                default_umu_game_id()
                                            } else {
                                                umu_game_id
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.umu_game_id = umu_game_id;
                                                },
                                                "Could not save UMU game ID".to_string(),
                                            );
                                        },

                                        on_delete: move |id| {
                                            let deleted_cover = vns.read().iter().find(|vn| vn.id == id).and_then(|vn| vn.cover_path.clone());
                                            if let Some(ref path_str) = deleted_cover {
                                                invalidate_cover_cache(path_str);
                                                if let Ok(cache_dir) = covers::cover_cache_dir()
                                                    && let (Ok(file_canon), Ok(cache_canon)) = (
                                                        std::path::Path::new(path_str).canonicalize(),
                                                        cache_dir.canonicalize(),
                                                    )
                                                    && file_canon.starts_with(&cache_canon)
                                                {
                                                    let _ = std::fs::remove_file(&file_canon);
                                                }
                                            }
                                            vns.write().retain(|vn| vn.id != id);

                                            if selected_vn_id_value == Some(id) {
                                                selected_vn_id.set(None);
                                            }

                                            save_vns_or_log(&vns, "Could not delete VN".to_string());
                                        },

                                        on_wine_prefix_change: move |(id, wine_prefix): (u64, String)| {
                                            let wine_prefix = if wine_prefix.trim().is_empty() {
                                                None
                                            } else {
                                                Some(wine_prefix)
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.wine_prefix = wine_prefix;
                                                },
                                                "Could not save Wine prefix".to_string(),
                                            );
                                        },

                                        on_wine_locale_change: move |(id, wine_locale): (u64, String)| {
                                            let wine_locale = if wine_locale.trim().is_empty() {
                                                None
                                            } else {
                                                Some(wine_locale)
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.wine_locale = wine_locale;
                                                },
                                                "Could not save Wine locale".to_string(),
                                            );
                                        },

                                        on_launch_arguments_change: move |(id, launch_arguments): (u64, String)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.launch_arguments = launch_arguments;
                                                },
                                                "Could not save launch arguments".to_string(),
                                            );
                                        },

                                        on_launch_environment_change: move |(id, launch_environment): (u64, String)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.launch_environment = launch_environment;
                                                },
                                                "Could not save launch environment".to_string(),
                                            );
                                        },

                                        on_description_change: move |(id, description): (u64, String)| {
                                            let description = if description.trim().is_empty() {
                                                None
                                            } else {
                                                Some(description)
                                            };

                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.description = description;
                                                },
                                                "Could not save description".to_string(),
                                            );
                                        },

                                        on_tags_change: move |(id, tags)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.tags = tags;
                                                },
                                                "Could not save tags".to_string(),
                                            );
                                        },

                                        on_cover_path_change: move |(id, cover_path): (u64, String)| {
                                            let trimmed_cover_path = cover_path.trim().to_string();

                                            if is_flatpak_document_portal_path(&trimmed_cover_path) {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: "The cover image has been selected through Flatpak's temporary document portal. Grant Yakata access to the folder, then reselect the real path."
                                                                .to_string(),
                                                        }),
                                                    );
                                                return;
                                            }
                                            invalidate_cover_cache(&trimmed_cover_path);
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    if let Some(old_path) = vn.cover_path.as_deref() {
                                                        invalidate_cover_cache(old_path);
                                                    }
                                                    vn.cover_path = Some(trimmed_cover_path);
                                                },
                                                "Could not save cover image".to_string(),
                                            );
                                        },

                                        on_cover_refresh: move |id| {
                                            let vn = vns
                                                .read()
                                                .iter()
                                                .find(|vn| vn.id == id)
                                                .cloned();

                                            let Some(vn) = vn else {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: "Could not refresh cover: VN was not found.".to_string(),
                                                        }),
                                                    );
                                                return;
                                            };
                                            let Some(cover_url) = vn.cover_url.clone() else {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Warning,
                                                            message: "This VN does not have a VNDB cover URL saved."
                                                                .to_string(),
                                                        }),
                                                    );
                                                return;
                                            };
                                            let old_cover_path = vn.cover_path.clone();
                                            let mut vns_for_cover = vns;
                                            let mut notification_for_cover = notification;
                                            spawn(async move {
                                                match cache_cover_image(id, cover_url).await {
                                                    Ok(cover_path) => {
                                                        invalidate_cover_cache(&cover_path);
                                                        if let Some(old_path) = old_cover_path.as_deref()
                                                            && old_path != cover_path
                                                        {
                                                            invalidate_cover_cache(old_path);
                                                        }
                                                        for vn in vns_for_cover.write().iter_mut() {
                                                            if vn.id == id {
                                                                vn.cover_path = Some(cover_path.clone());
                                                                break;
                                                            }
                                                        }
                                                        save_vns_or_log(
                                                            &vns_for_cover,
                                                            "Could not save refreshed cover path.".to_string(),
                                                        );
                                                        notification_for_cover
                                                            .set(
                                                                Some(AppNotification {
                                                                    level: NotificationLevel::Info,
                                                                    message: "Cover refreshed from VNDB".to_string(),
                                                                }),
                                                            );
                                                    }
                                                    Err(error) => {
                                                        notification_for_cover
                                                            .set(
                                                                Some(AppNotification {
                                                                    level: NotificationLevel::Error,
                                                                    message: format!("Could not refresh cover: {error}"),
                                                                }),
                                                            );
                                                    }
                                                }
                                            });
                                        },

                                        on_active_route_change: move |(id, active_route): (u64, Option<String>)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.active_route = active_route;
                                                },
                                                "Could not save active route".to_string(),
                                            );
                                        },

                                        on_route_delete: move |(id, route_name): (u64, String)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.routes.retain(|route| route.name != route_name);

                                                    if vn.active_route == Some(route_name) {
                                                        vn.active_route = None;
                                                    }
                                                },

                                                "Could not delete route".to_string(),
                                            );
                                        },

                                        on_status_change: move |(id, status)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.status = status;
                                                },
                                                "Could not save status".to_string(),
                                            );
                                        },

                                        on_rating_change: move |(id, rating)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.rating = rating;
                                                },
                                                "Could not save rating".to_string(),
                                            );
                                        },

                                        on_run_with_locale_emulator_change: move |(id, enabled)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.run_with_locale_emulator = enabled;
                                                },
                                                "Could not save locale emulator setting".to_string(),
                                            );
                                        },

                                        on_add_play_session: move |(id, duration_seconds, notes)| {
                                            let play_session = PlaySession {
                                                vn_id: id,
                                                started_at: Utc::now().to_rfc3339(),
                                                duration_seconds,
                                                notes,
                                            };
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    vn.play_sessions.push(play_session);
                                                },
                                                "Could not save play session".to_string(),
                                            );
                                        },

                                        on_delete_play_session: move |(id, session_index)| {
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    if session_index < vn.play_sessions.len() {
                                                        vn.play_sessions.remove(session_index);
                                                    }
                                                },
                                                "Could not delete play session".to_string(),
                                            );
                                        },
                                    }
                                } else {
                                    section { class: "empty-detail-panel",
                                        h2 { "No visual novel selected" }
                                        p { "Select a visual novel from the library to view details." }
                                    }
                                }
                            }
                        }
                    }
                    } else {
                        SettingsView {
                            discord_rich_presence_enabled: settings.read().discord_rich_presence_enabled,
                            discord_status_text: settings.read().discord_status_text.clone(),
                            discord_show_active_route: settings.read().discord_show_active_route,
                            discord_custom_cover_url: settings.read().discord_custom_cover_url.clone(),
                            data_dir_text,
                            custom_background_path: settings.read().custom_background_path.clone(),
                            leproc_path: settings.read().leproc_path.clone().or_else(launcher::detect_leproc_path),
                            blur_nsfw: settings.read().blur_nsfw,

                            on_discord_rich_presence_change: move |enabled| {
                                settings.write().discord_rich_presence_enabled = enabled;
                                save_settings_or_log(&settings);
                            },

                            on_discord_status_text_change: move |status_text| {
                                settings.write().discord_status_text = status_text;
                                save_settings_or_log(&settings);
                            },

                            on_discord_show_active_route_change: move |enabled| {
                                settings.write().discord_show_active_route = enabled;
                                save_settings_or_log(&settings);
                            },

                            on_discord_custom_cover_url_change: move |cover_url| {
                                settings.write().discord_custom_cover_url = cover_url;
                                save_settings_or_log(&settings);
                            },

                            on_custom_background_path_change: move |path: Option<String>| {
                                if let Some(old_path) = settings.read().custom_background_path.as_deref() {
                                    invalidate_cover_cache(old_path);
                                }
                                if let Some(new_path) = path.as_deref() {
                                    invalidate_cover_cache(new_path);
                                }
                                settings.write().custom_background_path = path;
                                save_settings_or_log(&settings);
                            },

                            on_leproc_path_change: move |path| {
                                settings.write().leproc_path = path;
                                save_settings_or_log(&settings);
                            },

                            on_blur_nsfw_change: move |enabled| {
                                settings.write().blur_nsfw = enabled;
                                save_settings_or_log(&settings);
                            },

                            on_open_data_folder: move |_| {
                                match yakata_data_dir() {
                                    Ok(path) => {
                                        if let Err(error) = open_folder(&path) {
                                            println!("Could not open data folder: {error}");
                                        }
                                    }
                                    Err(error) => {
                                        println!("Could not find data folder: {error}");
                                    }
                                }
                            },

                            on_open_logs_folder: move |_| {
                                match launch_logs_dir() {
                                    Ok(path) => {
                                        if let Err(error) = open_folder(&path) {
                                            println!("Could not open logs folder: {error}");
                                            notification
                                                .set(
                                                    Some(AppNotification {
                                                        level: NotificationLevel::Error,
                                                        message: format!("Could not open logs folder: {error}"),
                                                    }),
                                                );
                                        }
                                    }
                                    Err(error) => {
                                        println!("Could not find logs folder: {error}");
                                        notification
                                            .set(
                                                Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: format!("Could not find logs folder: {error}"),
                                                }),
                                            );
                                    }
                                }
                            },

                            on_export_library: move |_| {
                                crate::views::spawn_file_dialog(
                                    || {
                                        rfd::AsyncFileDialog::new()
                                            .add_filter("JSON", &["json"])
                                            .set_file_name("yakata_library_backup.json")
                                            .save_file()
                                    },
                                    move |path| {
                                        match storage::export_library_backup(&path, &vns.read()) {
                                            Ok(()) => {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Info,
                                                    message: "Library backup exported successfully.".to_string(),
                                                }));
                                            }
                                            Err(error) => {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: format!("Could not export library backup: {error}"),
                                                }));
                                            }
                                        }
                                    },
                                );
                            },

                            on_import_library: move |_| {
                                crate::views::spawn_file_dialog(
                                    || {
                                        rfd::AsyncFileDialog::new()
                                            .add_filter("JSON", &["json"])
                                            .pick_file()
                                    },
                                    move |path| {
                                        match storage::import_library_backup(&path) {
                                            Ok(imported) => {
                                                *vns.write() = imported;
                                                selected_vn_id.set(None);
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Info,
                                                    message: "Library backup restored successfully.".to_string(),
                                                }));
                                            }
                                            Err(error) => {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Error,
                                                    message: format!("Could not import library backup: {error}"),
                                                }));
                                            }
                                        }
                                    },
                                );
                            },
                        }
                    }

                }

            }

        }
    }
}

fn update_vn_and_save(
    vns: &mut Signal<Vec<VisualNovel>>,
    id: u64,
    update: impl FnOnce(&mut VisualNovel),
    error_message: String,
) {
    for vn in vns.write().iter_mut() {
        if vn.id == id {
            update(vn);
            break;
        }
    }

    save_vns_or_log(vns, error_message);
}

fn save_vns_or_log(vns: &Signal<Vec<VisualNovel>>, error_message: String) {
    if let Some(tx) = try_consume_context::<std::sync::mpsc::Sender<SaveJob>>() {
        let _ = tx.send(SaveJob::Library {
            data: vns.read().clone(),
            error_message,
        });
    } else if let Err(error) = save_library(vns.read().clone()) {
        eprintln!("{error_message}: {error}");
    }
}

fn save_settings_or_log(settings: &Signal<AppSettings>) {
    if let Some(tx) = try_consume_context::<std::sync::mpsc::Sender<SaveJob>>() {
        let _ = tx.send(SaveJob::Settings(settings.read().clone()));
    } else if let Err(error) = save_settings(settings.read().clone()) {
        eprintln!("Could not save settings: {error}");
    }
}

fn latest_played_at(vn: &VisualNovel) -> String {
    vn.play_sessions
        .iter()
        .map(|session| session.started_at.clone())
        .max()
        .unwrap_or_default()
}

fn total_playtime_seconds(vn: &VisualNovel) -> u64 {
    vn.play_sessions
        .iter()
        .map(|session| session.duration_seconds)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    #[test]
    fn test_flush_save_jobs_waits_for_pending_jobs() {
        let (tx, rx) = mpsc::channel::<SaveJob>();
        let finished = Arc::new(AtomicBool::new(false));
        let finished_worker = Arc::clone(&finished);

        let handle = std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                match job {
                    SaveJob::Library { .. } | SaveJob::Settings(_) => {
                        std::thread::sleep(std::time::Duration::from_millis(30));
                        finished_worker.store(true, Ordering::SeqCst);
                    }
                    SaveJob::Flush(done_tx) => {
                        let _ = done_tx.send(());
                    }
                }
            }
        });

        tx.send(SaveJob::Settings(AppSettings::default())).unwrap();
        flush_save_jobs_on(&tx);
        assert!(finished.load(Ordering::SeqCst));

        drop(tx);
        handle.join().unwrap();
    }
}
