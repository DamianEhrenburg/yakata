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

use covers::{cache_cover_image, clear_unused_cached_covers, cover_cache_stats, format_byte_size};
use discord_presence::DiscordPresence;
#[cfg(target_os = "linux")]
use launcher::install_steam_tool_wrapper;
use launcher::{LaunchOptions, ToolLaunch, launch_executable, launch_steam_tool, parse_launch_environment};

use logs::{launch_logs_dir, new_launch_log_path, update_latest_launch_log};
use models::{
    AppNotification, AppSettings, LaunchMode, LibraryFilterMode, LibrarySortMode,
    NotificationLevel, NovelStatus, PlaySession, StoryRoute, VisualNovel, default_umu_game_id,
    reorder_custom_ids,
};
use storage::{
    yakata_data_dir, load_library, load_settings, save_library,
    save_settings,
};
use system::{is_flatpak_document_portal_path, open_folder, umu_launcher_is_available};
use views::{
    AddVnForm, DetailView, Dropdown, DropdownOption, DroppedFileKind, LibraryView, NewVN,
    PendingAddPayload, SettingsView, classify_dropped_paths, extract_dropped_paths,
    invalidate_cover_cache, local_path_to_data_url,
    icons::{BookmarkActionIcon, CloseIcon, PlusIcon, SortArrowIcon, WindowCloseIcon, WindowMaxIcon, WindowMinIcon},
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
use dioxus::html::input_data::keyboard_types::{Code, Key, Modifiers};
use dioxus::prelude::*;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

const MAIN_CSS: Asset = asset!("/assets/main.css");
const BG_IMAGE: Asset = asset!("/assets/yakata_bg.jpg");
const LOGO_IMAGE: Asset = asset!("/assets/yakatalogo.png");
static SAVE_JOB_TX: OnceLock<mpsc::Sender<SaveJob>> = OnceLock::new();
static LIBRARY_SAVE_LOCKED: AtomicBool = AtomicBool::new(false);
static SETTINGS_SAVE_LOCKED: AtomicBool = AtomicBool::new(false);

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
    let (saved_library, library_load_error) = match load_library() {
        Ok(library) => {
            LIBRARY_SAVE_LOCKED.store(false, Ordering::SeqCst);
            (library, None)
        }
        Err(error) => {
            LIBRARY_SAVE_LOCKED.store(true, Ordering::SeqCst);
            eprintln!("Could not load library: {error}");
            (
                Vec::new(),
                Some(format!("Could not load library ({error}). Saving is paused so existing data is not overwritten")),
            )
        }
    };

    let (saved_settings, settings_load_error) = match load_settings() {
        Ok(settings) => {
            SETTINGS_SAVE_LOCKED.store(false, Ordering::SeqCst);
            (settings, None)
        }
        Err(error) => {
            SETTINGS_SAVE_LOCKED.store(true, Ordering::SeqCst);
            eprintln!("Could not load settings: {error}");
            (
                AppSettings::default(),
                Some(format!("Could not load settings ({error}). Saving defaults is paused")),
            )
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
    let saved_shelf = initial_shelf_from_settings(&saved_settings);

    let mut selected_tag_filter = use_signal(|| None::<String>);
    let selected_tag = selected_tag_filter.read().clone();

    let mut settings = use_signal(move || saved_settings);

    let mut search_query = use_signal(String::new);
    let mut show_add_form = use_signal(|| false);
    let mut pending_add_drop = use_signal(|| None::<PendingAddPayload>);

    let mut library_sort_mode = use_signal(|| saved_library_sort_mode);
    let selected_sort_mode = library_sort_mode.read().clone();
    let mut sort_descending = use_signal(|| saved_sort_descending);
    let is_sort_descending = *sort_descending.read();

    let active_shelf = use_signal(|| saved_shelf);
    let current_shelf = active_shelf.read().clone();

    let mut search_input_node = use_signal(|| None::<Rc<MountedData>>);
    let mut add_button_node = use_signal(|| None::<Rc<MountedData>>);
    let mut focus_search_pending = use_signal(|| false);
    let mut cache_stats_rev = use_signal(|| 0u64);

    let cached_cover_stats = use_memo(move || {
        let _ = *cache_stats_rev.read();
        let active_paths = collect_active_cover_paths(
            &vns.peek(),
            settings.peek().custom_background_path.as_deref(),
        );
        cover_cache_stats(&active_paths)
    });

    let umu_is_available = use_hook(umu_launcher_is_available);

    let mut notification = use_signal(move || {
        if let Some(ref error_message) = library_load_error {
            Some(AppNotification {
                level: NotificationLevel::Error,
                message: error_message.clone(),
            })
        } else if let Some(ref error_message) = settings_load_error {
            Some(AppNotification {
                level: NotificationLevel::Error,
                message: error_message.clone(),
            })
        } else if cfg!(target_os = "linux") && !umu_is_available {
            Some(AppNotification {
                level: NotificationLevel::Warning,
                message: "UMU Launcher was not found. Proton launches will not work until UMU is installed"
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

    let mut toast_hovered = use_signal(|| false);
    let mut notification_token = use_signal(|| 0u64);
    use_effect(move || {
        if notification.read().is_some() {
            let current_token = *notification_token.peek() + 1;
            notification_token.set(current_token);
            spawn(async move {
                let mut elapsed_ms = 0u32;
                while elapsed_ms < 4000 {
                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                    if *notification_token.peek() != current_token {
                        return;
                    }
                    if !*toast_hovered.peek() {
                        elapsed_ms += 250;
                    }
                }
                if *notification_token.peek() == current_token {
                    notification.set(None);
                    toast_hovered.set(false);
                }
            });
        }
    });

    use_hook(|| {
        let _ = document::eval(
            r#"
            if (!window.__yakataGlobalKeysBound) {
                window.__yakataGlobalKeysBound = true;
                document.addEventListener('keydown', (e) => {
                    if (!e.isTrusted) return;
                    if ((e.ctrlKey || e.metaKey) && e.code === 'KeyF') {
                        e.preventDefault();
                        const search = document.getElementById('library-search-input');
                        if (search) {
                            search.focus();
                            search.select();
                        } else {
                            const main = document.querySelector('main.app-frame');
                            if (main) {
                                main.focus();
                                main.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', code: 'KeyF', ctrlKey: true, bubbles: true }));
                            }
                        }
                    } else if (e.key === 'Escape') {
                        const main = document.querySelector('main.app-frame');
                        if (main && !main.contains(document.activeElement)) {
                            main.focus();
                            main.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }));
                        }
                    }
                });
            }
            "#,
        );
    });

    let running_vn_ids = use_signal(HashSet::<u64>::new);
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

    let vns_guard = vns.read();
    let total_vns_count = vns_guard.len();
    let fav_vns_count = vns_guard.iter().filter(|vn| vn.is_favourite).count();
    let status_counts: Vec<(NovelStatus, usize)> = NovelStatus::all()
        .iter()
        .map(|status| {
            let count = vns_guard.iter().filter(|vn| vn.status == Some(*status)).count();
            (*status, count)
        })
        .collect();

    let mut available_tags: Vec<String> = vns_guard.iter().flat_map(|vn| vn.tags.clone()).collect();
    available_tags.sort_by_key(|tag| tag.to_lowercase());
    available_tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));

    let mut filtered_vns: Vec<VisualNovel> = vns_guard
        .iter()
        .filter(|vn| matches_library_filters(vn, &search_text, &current_shelf, selected_tag.as_deref()))
        .cloned()
        .collect();
    drop(vns_guard);

    let current_custom_order = settings.read().custom_order.clone();
    sort_vns_slice(
        &mut filtered_vns,
        &selected_sort_mode,
        is_sort_descending,
        &current_custom_order,
    );

    let visible_vn_ids: Vec<u64> = filtered_vns.iter().map(|vn| vn.id).collect();
    let is_filtered_empty = filtered_vns.is_empty();
    let is_add_open = *show_add_form.read();
    let shelf_heading = shelf_title(&current_shelf).to_string();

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

    let session_tx_for_detail = session_tx.clone();
    let session_tx_for_grid = session_tx.clone();
    let _ = &session_tx;

    rsx! {
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        BackgroundStyle {
            custom_path: settings.read().custom_background_path.clone(),
        }

        main {
            class: "app-frame",
            tabindex: "-1",
            ondragover: move |evt| {
                evt.prevent_default();
            },
            ondrop: move |evt| {
                evt.prevent_default();
                if *show_add_form.read() || *current_view.read() != AppView::Library {
                    return;
                }
                if let Some(kind) = classify_dropped_paths(&extract_dropped_paths(&evt)) {
                    let payload = match kind {
                        DroppedFileKind::Executable(exe) => PendingAddPayload {
                            executable_path: Some(exe),
                            ..Default::default()
                        },
                        DroppedFileKind::Image(img) => PendingAddPayload {
                            cover_path: Some(img),
                            ..Default::default()
                        },
                        DroppedFileKind::Folder(folder) => PendingAddPayload {
                            folder_path: Some(folder),
                            ..Default::default()
                        },
                    };
                    pending_add_drop.set(Some(payload));
                    show_add_form.set(true);
                }
            },
            onkeydown: move |evt| {
                let mod_pressed = evt.modifiers().contains(Modifiers::CONTROL)
                    || evt.modifiers().contains(Modifiers::META);
                if mod_pressed && evt.code() == Code::KeyF {
                    evt.prevent_default();
                    if *show_add_form.read() || vns.read().is_empty() {
                        return;
                    }
                    if *current_view.read() != AppView::Library {
                        current_view.set(AppView::Library);
                        focus_search_pending.set(true);
                    } else if let Some(node) = search_input_node.read().clone() {
                        spawn(async move {
                            let _ = node.set_focus(true).await;
                        });
                    } else {
                        focus_search_pending.set(true);
                    }
                } else if evt.key() == Key::Escape && *show_add_form.read() {
                    show_add_form.set(false);
                    pending_add_drop.set(None);
                    if let Some(node) = add_button_node.read().clone() {
                        spawn(async move {
                            let _ = node.set_focus(true).await;
                        });
                    }
                }
            },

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

            div {
                class: "win-titlebar",
                inert: if is_add_open { Some("") } else { None::<&str> },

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
                        r#type: "button",
                        aria_label: "Minimize window",
                        onclick: move |_| {
                            min_win.set_minimized(true);
                        },

                        WindowMinIcon {}
                    }

                    button {
                        class: "win-control-button",
                        r#type: "button",
                        aria_label: "Maximize window",
                        onclick: move |_| {
                            max_win.toggle_maximized();
                        },

                        WindowMaxIcon {}
                    }

                    button {
                        class: "win-control-button close",
                        r#type: "button",
                        aria_label: "Close window",
                        onclick: move |_| {
                            flush_save_jobs();
                            close_win.close();
                        },

                        WindowCloseIcon {}
                    }
                }
            }

            div {
                class: "app-body",
                inert: if is_add_open { Some("") } else { None::<&str> },

                aside { class: "sidebar",

                    div { class: "logo",

                        img {
                            class: "logo-image",
                            src: LOGO_IMAGE,
                            alt: "Yakata",
                        }
                    }

                    nav { class: "sidebar-nav", aria_label: "Library shelves",
                        button {
                            class: if selected_view == AppView::Library && current_shelf == LibraryFilterMode::All {
                                "nav-item shelf-item active"
                            } else {
                                "nav-item shelf-item"
                            },
                            onclick: move |_| {
                                apply_shelf_selection(
                                    LibraryFilterMode::All,
                                    current_view,
                                    active_shelf,
                                    settings,
                                );
                            },
                            span { class: "shelf-label", "All novels" }
                            span { class: "shelf-count", "{total_vns_count}" }
                        }
                        for (status, count) in status_counts {
                            button {
                                key: "{status.key()}",
                                class: if selected_view == AppView::Library && current_shelf == LibraryFilterMode::Status(status) {
                                    "nav-item shelf-item active"
                                } else {
                                    "nav-item shelf-item"
                                },
                                onclick: move |_| {
                                    apply_shelf_selection(
                                        LibraryFilterMode::Status(status),
                                        current_view,
                                        active_shelf,
                                        settings,
                                    );
                                },
                                span { class: "shelf-label", "{status.as_str()}" }
                                span { class: "shelf-count", "{count}" }
                            }
                        }
                        div { class: "sidebar-divider" }
                        {
                            let fav_active = selected_view == AppView::Library && current_shelf == LibraryFilterMode::Favourites;
                            rsx! {
                                button {
                                    class: if fav_active {
                                        "nav-item shelf-item active"
                                    } else {
                                        "nav-item shelf-item"
                                    },
                                    onclick: move |_| {
                                        apply_shelf_selection(
                                            LibraryFilterMode::Favourites,
                                            current_view,
                                            active_shelf,
                                            settings,
                                        );
                                    },
                                    span { class: "shelf-label shelf-label-with-icon",
                                        span { class: "shelf-bookmark-icon",
                                            BookmarkActionIcon { filled: fav_active, size: 13 }
                                        }
                                        span { "Favourites" }
                                    }
                                    span { class: "shelf-count", "{fav_vns_count}" }
                                }
                            }
                        }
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
                                let next_rev = *cache_stats_rev.peek() + 1;
                                cache_stats_rev.set(next_rev);
                                current_view.set(AppView::Settings);
                            },
                            "Settings"
                        }
                    }
                }

                section {
                    class: match selected_view {
                        AppView::Settings => "main-area settings-view",
                        AppView::Library if total_vns_count > 0 => "main-area has-library-topbar",
                        AppView::Library => "main-area",
                    },

                    if selected_view == AppView::Library {
                        if total_vns_count > 0 {
                            header { class: "library-topbar",
                                div { class: "topbar-search-wrap",
                                    input {
                                        id: "library-search-input",
                                        class: "search-input",
                                        r#type: "search",
                                        placeholder: "Search titles...",
                                        aria_label: "Search titles",
                                        value: "{search_query}",
                                        onmounted: move |evt| {
                                            let node = evt.data();
                                            search_input_node.set(Some(node.clone()));
                                            if *focus_search_pending.read() {
                                                focus_search_pending.set(false);
                                                spawn(async move {
                                                    let _ = node.set_focus(true).await;
                                                });
                                            }
                                        },
                                        oninput: move |event| {
                                            search_query.set(event.value());
                                        },
                                    }
                                }

                                div { class: "library-controls",
                                    div { class: "topbar-sort-group",
                                        Dropdown {
                                            options: vec![
                                                DropdownOption::new("added", "Added"),
                                                DropdownOption::new("title", "Title"),
                                                DropdownOption::new("rating", "Rating"),
                                                DropdownOption::new("last-played", "Last played"),
                                                DropdownOption::new("most-playtime", "Playtime"),
                                                DropdownOption::new("custom", "Custom"),
                                            ],
                                            selected_value: selected_sort_mode.key().to_string(),
                                            on_select: move |val: String| {
                                                let (sort_mode, default_desc) =
                                                    LibrarySortMode::from_key_with_default_desc(&val);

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
                                            disabled: selected_sort_mode == LibrarySortMode::Custom,
                                            title: if selected_sort_mode == LibrarySortMode::Custom {
                                                "Custom order uses manual arrangement"
                                            } else if is_sort_descending {
                                                "Sort descending"
                                            } else {
                                                "Sort ascending"
                                            },
                                            aria_label: if selected_sort_mode == LibrarySortMode::Custom {
                                                "Custom order"
                                            } else if is_sort_descending {
                                                "Sort descending"
                                            } else {
                                                "Sort ascending"
                                            },
                                            onclick: move |_| {
                                                let new_dir = !*sort_descending.read();
                                                sort_descending.set(new_dir);
                                                settings.write().library_sort_descending = new_dir;
                                                save_settings_or_log(&settings);
                                            },
                                            SortArrowIcon { descending: is_sort_descending, size: 15 }
                                        }
                                    }

                                    div { class: "topbar-tag-wrap",
                                        {
                                            let mut tag_opts = vec![DropdownOption::new("", "All tags")];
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

                                    span { class: "topbar-divider", "aria-hidden": "true" }

                                    button {
                                        class: "topbar-add-button",
                                        r#type: "button",
                                        title: "Add visual novel",
                                        onmounted: move |evt| {
                                            add_button_node.set(Some(evt.data()));
                                        },
                                        onclick: move |_| {
                                            pending_add_drop.set(None);
                                            let next_value = !*show_add_form.read();
                                            show_add_form.set(next_value);
                                        },
                                        PlusIcon { size: 15 }
                                        span { "Add" }
                                    }
                                }
                            }
                        }

                        div {
                            class: if is_filtered_empty { "app-layout empty-library-mode" } else { "app-layout" },
                            section { class: "library-column",
                                if total_vns_count > 0 {
                                    {
                                        let count_label = views::library::format_library_count(
                                            filtered_vns.len(),
                                            total_vns_count,
                                        );
                                        rsx! {
                                            div { class: "library-header",
                                                div { class: "library-heading-left",
                                                    h2 { "{shelf_heading}" }
                                                    span { class: "library-count", "{count_label}" }
                                                    if let Some(ref tag) = selected_tag {
                                                        button {
                                                            class: "library-clear-tag",
                                                            r#type: "button",
                                                            title: "Clear active tag filter",
                                                            aria_label: "Clear tag filter {tag}",
                                                            onclick: move |_| selected_tag_filter.set(None),
                                                            span { "{tag}" }
                                                            CloseIcon { size: 11 }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                LibraryView {
                                    vns: filtered_vns,
                                    total_vns_count,
                                    selected_vn_id: selected_vn_id_value,
                                    running_vn_ids: running_vn_ids.read().clone(),
                                    blur_nsfw: settings.read().blur_nsfw,

                                    on_select: move |id| {
                                        selected_vn_id.set(Some(id));
                                    },

                                    on_reorder: move |(dragged_id, before_id): (u64, Option<u64>)| {
                                        let mut all_sorted = vns.read().clone();
                                        let cur_mode = library_sort_mode.read().clone();
                                        let cur_desc = *sort_descending.read();
                                        let cur_custom = settings.read().custom_order.clone();
                                        sort_vns_slice(&mut all_sorted, &cur_mode, cur_desc, &cur_custom);
                                        let all_ordered_ids: Vec<u64> = all_sorted.iter().map(|vn| vn.id).collect();
                                        let new_order = reorder_custom_ids(
                                            &all_ordered_ids,
                                            &visible_vn_ids,
                                            dragged_id,
                                            before_id,
                                        );
                                        settings.write().custom_order = new_order;
                                        settings.write().library_sort_mode = LibrarySortMode::Custom;
                                        settings.write().library_sort_descending = false;
                                        library_sort_mode.set(LibrarySortMode::Custom);
                                        sort_descending.set(false);
                                        save_settings_or_log(&settings);
                                    },

                                    on_launch: move |id| {
                                        launch_vn_by_id(
                                            id,
                                            vns,
                                            settings,
                                            running_vn_ids,
                                            notification,
                                            &session_tx_for_grid,
                                        );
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

                                    on_mark_completed: move |id| {
                                        let vn_title = vns
                                            .read()
                                            .iter()
                                            .find(|vn| vn.id == id)
                                            .map(|vn| vn.title.clone());
                                        update_vn_and_save(
                                            &mut vns,
                                            id,
                                            move |vn| {
                                                vn.status = Some(NovelStatus::Completed);
                                            },
                                            "Could not save status".to_string(),
                                        );
                                        if let Some(title) = vn_title {
                                            notification.set(Some(AppNotification {
                                                level: NotificationLevel::Info,
                                                message: format!("Marked \"{title}\" Completed"),
                                            }));
                                        }
                                    },

                                    on_open_folder: move |id| {
                                        open_vn_folder_by_id(id, vns, notification);
                                    },

                                    on_open_add_form: move |_| {
                                        show_add_form.set(true);
                                    },

                                    on_reset_filters: move |_| {
                                        search_query.set(String::new());
                                        selected_tag_filter.set(None);
                                        apply_shelf_selection(
                                            LibraryFilterMode::All,
                                            current_view,
                                            active_shelf,
                                            settings,
                                        );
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
                                            open_vn_folder_by_id(id, vns, notification);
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
                                            launch_vn_by_id(
                                                id,
                                                vns,
                                                settings,
                                                running_vn_ids,
                                                notification,
                                                &session_tx_for_detail,
                                            );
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
                                                                message: "Tool launched".to_string(),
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
                                            if settings.read().custom_order.contains(&id) {
                                                settings.write().custom_order.retain(|&item_id| item_id != id);
                                                save_settings_or_log(&settings);
                                            }

                                            if selected_vn_id_value == Some(id) {
                                                selected_vn_id.set(None);
                                            }

                                            let next_rev = *cache_stats_rev.peek() + 1;
                                            cache_stats_rev.set(next_rev);
                                            save_vns_or_log(&vns, "Could not delete novel".to_string());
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
                                            let next_rev = *cache_stats_rev.peek() + 1;
                                            cache_stats_rev.set(next_rev);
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
                                                            message: "Could not refresh cover: VN not found".to_string(),
                                                        }),
                                                    );
                                                return;
                                            };
                                            let Some(cover_url) = vn.cover_url.clone() else {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Warning,
                                                            message: "No VNDB cover URL saved for this novel"
                                                                .to_string(),
                                                        }),
                                                    );
                                                return;
                                            };
                                            let old_cover_path = vn.cover_path.clone();
                                            let expected_url = cover_url.clone();
                                            let mut vns_for_cover = vns;
                                            let mut notification_for_cover = notification;
                                            let mut cache_stats_rev_for_refresh = cache_stats_rev;
                                            spawn(async move {
                                                match cache_cover_image(id, cover_url).await {
                                                    Ok(cover_path) => {
                                                        invalidate_cover_cache(&cover_path);
                                                        if let Some(old_path) = old_cover_path.as_deref()
                                                            && old_path != cover_path
                                                        {
                                                            invalidate_cover_cache(old_path);
                                                        }
                                                        let mut updated = false;
                                                        for vn in vns_for_cover.write().iter_mut() {
                                                            if vn.id == id
                                                                && vn.cover_url.as_deref() == Some(expected_url.as_str())
                                                            {
                                                                vn.cover_path = Some(cover_path.clone());
                                                                updated = true;
                                                                break;
                                                            }
                                                        }
                                                        if updated {
                                                            save_vns_or_log(
                                                                &vns_for_cover,
                                                                "Could not save refreshed cover path".to_string(),
                                                            );
                                                            notification_for_cover
                                                                .set(
                                                                    Some(AppNotification {
                                                                        level: NotificationLevel::Info,
                                                                        message: "Cover refreshed from VNDB".to_string(),
                                                                    }),
                                                                );
                                                        }
                                                        let next_rev = *cache_stats_rev_for_refresh.peek() + 1;
                                                        cache_stats_rev_for_refresh.set(next_rev);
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
                            cover_cache_stats: *cached_cover_stats.read(),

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
                                let next_rev = *cache_stats_rev.peek() + 1;
                                cache_stats_rev.set(next_rev);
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
                                                    message: "Library backup exported".to_string(),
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
                                        flush_save_jobs();
                                        match storage::import_library_backup(&path) {
                                            Ok(imported) => {
                                                LIBRARY_SAVE_LOCKED.store(false, Ordering::SeqCst);
                                                for vn in &imported {
                                                    if let Some(ref cp) = vn.cover_path {
                                                        invalidate_cover_cache(cp);
                                                    }
                                                }
                                                *vns.write() = imported;
                                                selected_vn_id.set(None);
                                                let next_rev = *cache_stats_rev.peek() + 1;
                                                cache_stats_rev.set(next_rev);
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Info,
                                                    message: "Library backup restored".to_string(),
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

                            on_clear_cover_cache: move |_| {
                                let active_paths = collect_active_cover_paths(
                                    &vns.read(),
                                    settings.read().custom_background_path.as_deref(),
                                );
                                match clear_unused_cached_covers(&active_paths) {
                                    Ok((result, removed)) => {
                                        for path in removed {
                                            invalidate_cover_cache(&path.to_string_lossy());
                                        }
                                        let next_rev = *cache_stats_rev.peek() + 1;
                                        cache_stats_rev.set(next_rev);
                                        let msg = if result.removed_count == 0 {
                                            "No unused cached covers".to_string()
                                        } else {
                                            let cover_noun = if result.removed_count == 1 {
                                                "cover"
                                            } else {
                                                "covers"
                                            };
                                            format!(
                                                "Cleared {} unused {cover_noun} ({})",
                                                result.removed_count,
                                                format_byte_size(result.freed_bytes)
                                            )
                                        };
                                        notification.set(Some(AppNotification {
                                            level: NotificationLevel::Info,
                                            message: msg,
                                        }));
                                    }
                                    Err(error) => {
                                        notification.set(Some(AppNotification {
                                            level: NotificationLevel::Error,
                                            message: format!("Could not clear cover cache: {error}"),
                                        }));
                                    }
                                }
                            },
                        }
                    }

                }

            }

            if is_add_open {
                div {
                    class: "add-vn-overlay",
                    onmousedown: move |_| {
                        show_add_form.set(false);
                        pending_add_drop.set(None);
                        if let Some(node) = add_button_node.read().clone() {
                            spawn(async move {
                                let _ = node.set_focus(true).await;
                            });
                        }
                    },
                    div {
                        class: "add-vn-modal",
                        role: "dialog",
                        aria_modal: "true",
                        aria_labelledby: "add-vn-dialog-title",
                        onmousedown: move |e| e.stop_propagation(),
                        AddVnForm {
                            blur_nsfw: settings.read().blur_nsfw,
                            existing_titles: vns.read().iter().map(|vn| vn.title.clone()).collect(),
                            existing_vndb_ids: vns.read().iter().filter_map(|vn| vn.vndb_id.clone()).collect(),
                            initial_drop: pending_add_drop.read().clone(),
                            on_close: move |_| {
                                show_add_form.set(false);
                                pending_add_drop.set(None);
                                if let Some(node) = add_button_node.read().clone() {
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                }
                            },
                            on_add: move |new_vn: NewVN| {
                                let is_duplicate_title = vns
                                    .read()
                                    .iter()
                                    .any(|vn| vn.title.trim().eq_ignore_ascii_case(new_vn.title.trim()));
                                let is_duplicate_id = new_vn.vndb_id.as_ref().is_some_and(|id| {
                                    vns.read().iter().any(|vn| vn.vndb_id.as_deref() == Some(id.as_str()))
                                });
                                if is_duplicate_title || is_duplicate_id {
                                    notification.set(Some(AppNotification {
                                        level: NotificationLevel::Warning,
                                        message: format!("\"{}\" is already in your library", new_vn.title),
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
                                    developer: new_vn.developer,
                                    vndb_length_minutes: new_vn.vndb_length_minutes,
                                    game_folder: None,
                                    run_with_locale_emulator: new_vn.run_with_locale_emulator,
                                    is_nsfw: new_vn.is_nsfw,
                                };

                                vns.write().push(new_vn);
                                if settings.read().library_sort_mode == LibrarySortMode::Custom
                                    || !settings.read().custom_order.is_empty()
                                {
                                    settings.write().custom_order.insert(0, next_id);
                                    save_settings_or_log(&settings);
                                }

                                if let Some(cover_url) = cover_url {
                                    let expected_url = cover_url.clone();
                                    let mut vns_for_cover = vns;
                                    let mut cache_stats_rev_for_add = cache_stats_rev;

                                    spawn(async move {
                                        match cache_cover_image(next_id, cover_url).await {
                                            Ok(cover_path) => {
                                                invalidate_cover_cache(&cover_path);
                                                let mut updated = false;
                                                for vn in vns_for_cover.write().iter_mut() {
                                                    if vn.id == next_id
                                                        && vn.cover_url.as_deref() == Some(expected_url.as_str())
                                                        && vn.cover_path.is_none()
                                                    {
                                                        vn.cover_path = Some(cover_path.clone());
                                                        updated = true;
                                                        break;
                                                    }
                                                }
                                                if updated {
                                                    save_vns_or_log(
                                                        &vns_for_cover,
                                                        "Could not save cached cover path".to_string(),
                                                    );
                                                }
                                                let next_rev = *cache_stats_rev_for_add.peek() + 1;
                                                cache_stats_rev_for_add.set(next_rev);
                                            }

                                            Err(error) => {
                                                eprintln!("Could not cache cover image: {error}");
                                            }
                                        }
                                    });
                                }

                                save_vns_or_log(&vns, "Could not save library".to_string());

                                show_add_form.set(false);
                                pending_add_drop.set(None);
                                if let Some(node) = add_button_node.read().clone() {
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                }
                            },
                        }
                    }
                }
            }

            if let Some(active_notification) = notification.read().clone() {
                div {
                    class: match active_notification.level {
                        NotificationLevel::Info => "toast-banner info",
                        NotificationLevel::Warning => "toast-banner warning",
                        NotificationLevel::Error => "toast-banner error",
                    },
                    role: "region",
                    aria_label: "Notifications",
                    aria_live: "polite",
                    onmouseenter: move |_| toast_hovered.set(true),
                    onmouseleave: move |_| toast_hovered.set(false),
                    span { class: "toast-message", "{active_notification.message}" }
                    button {
                        class: "toast-dismiss",
                        r#type: "button",
                        title: "Dismiss notification",
                        aria_label: "Dismiss notification",
                        onclick: move |_| {
                            toast_hovered.set(false);
                            notification.set(None);
                        },
                        CloseIcon { size: 12 }
                    }
                }
            }

        }
    }
}

fn initial_shelf_from_settings(settings: &AppSettings) -> LibraryFilterMode {
    if let Some(status) = settings.filter_status {
        LibraryFilterMode::Status(status)
    } else if settings.filter_favourites_only {
        LibraryFilterMode::Favourites
    } else {
        settings.library_filter_mode.clone()
    }
}

fn shelf_title(shelf: &LibraryFilterMode) -> &'static str {
    match shelf {
        LibraryFilterMode::All => "Library",
        LibraryFilterMode::Favourites => "Favourites",
        LibraryFilterMode::Status(status) => status.as_str(),
    }
}

fn matches_library_filters(
    vn: &VisualNovel,
    search_lower: &str,
    shelf: &LibraryFilterMode,
    tag_filter: Option<&str>,
) -> bool {
    let matches_search =
        search_lower.is_empty() || vn.title.to_lowercase().contains(search_lower);

    let matches_shelf = match shelf {
        LibraryFilterMode::All => true,
        LibraryFilterMode::Favourites => vn.is_favourite,
        LibraryFilterMode::Status(status) => vn.status == Some(*status),
    };

    let matches_tag = match tag_filter {
        Some(tag) => vn.tags.iter().any(|vn_tag| vn_tag.eq_ignore_ascii_case(tag)),
        None => true,
    };

    matches_search && matches_shelf && matches_tag
}

fn apply_shelf_selection(
    shelf: LibraryFilterMode,
    mut current_view: Signal<AppView>,
    mut active_shelf: Signal<LibraryFilterMode>,
    mut settings: Signal<AppSettings>,
) {
    current_view.set(AppView::Library);
    active_shelf.set(shelf.clone());
    {
        let mut s = settings.write();
        match &shelf {
            LibraryFilterMode::All => {
                s.filter_favourites_only = false;
                s.filter_status = None;
            }
            LibraryFilterMode::Favourites => {
                s.filter_favourites_only = true;
                s.filter_status = None;
            }
            LibraryFilterMode::Status(status) => {
                s.filter_favourites_only = false;
                s.filter_status = Some(*status);
            }
        }
        s.library_filter_mode = shelf;
    }
    save_settings_or_log(&settings);
}

fn collect_active_cover_paths(vns: &[VisualNovel], custom_bg: Option<&str>) -> Vec<String> {
    let mut paths: Vec<String> = vns
        .iter()
        .filter_map(|vn| vn.cover_path.clone())
        .collect();
    if let Some(bg) = custom_bg {
        paths.push(bg.to_string());
    }
    paths
}

fn open_vn_folder_by_id(
    id: u64,
    vns: Signal<Vec<VisualNovel>>,
    mut notification: Signal<Option<AppNotification>>,
) {
    let vn = vns.read().iter().find(|vn| vn.id == id).cloned();
    let Some(folder) = vn.as_ref().and_then(game_process::resolve_vn_folder) else {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Warning,
            message: "No game folder configured".to_string(),
        }));
        return;
    };
    if let Err(error) = open_folder(&folder) {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Error,
            message: format!("Could not open game folder: {error}"),
        }));
    }
}

fn launch_vn_by_id(
    id: u64,
    vns: Signal<Vec<VisualNovel>>,
    settings: Signal<AppSettings>,
    mut running_vn_ids: Signal<HashSet<u64>>,
    mut notification: Signal<Option<AppNotification>>,
    session_tx: &tokio::sync::mpsc::UnboundedSender<(u64, Option<PlaySession>)>,
) {
    if running_vn_ids.read().contains(&id) {
        return;
    }
    let vn = vns.read().iter().find(|vn| vn.id == id).cloned();

    let Some(vn) = vn else {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Error,
            message: format!("VN {id} not found"),
        }));
        return;
    };

    let presence_vn = vn.clone();

    if vn.launch_mode == LaunchMode::Steam && vn.steam_app_id.is_none() {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Error,
            message: "Steam App ID not configured".to_string(),
        }));
        return;
    }

    if vn.launch_mode != LaunchMode::Steam && vn.executable_path.is_none() {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Warning,
            message: "No executable path configured".to_string(),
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

    let launch_log_path = match new_launch_log_path(vn.id, vn.title.clone()) {
        Ok(path) => Some(path),
        Err(error) => {
            notification.set(Some(AppNotification {
                level: NotificationLevel::Warning,
                message: format!("Could not create launch log: {error}"),
            }));
            None
        }
    };

    let launch_environment = match parse_launch_environment(vn.launch_environment.clone()) {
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
            let discord_enabled = settings.read().discord_rich_presence_enabled;
            let discord_settings = settings.read().clone();
            let thread_session_tx = session_tx.clone();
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
    if LIBRARY_SAVE_LOCKED.load(Ordering::SeqCst) {
        eprintln!("Skipping library save while initial load error is active");
        return;
    }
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
    if SETTINGS_SAVE_LOCKED.load(Ordering::SeqCst) {
        eprintln!("Skipping settings save while initial load error is active");
        return;
    }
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

fn sort_vns_slice(
    vns: &mut [VisualNovel],
    mode: &LibrarySortMode,
    descending: bool,
    custom_order: &[u64],
) {
    match mode {
        LibrarySortMode::Added => {
            if descending {
                vns.sort_by_key(|a| std::cmp::Reverse(a.id));
            } else {
                vns.sort_by_key(|a| a.id);
            }
        }
        LibrarySortMode::RatingDesc => {
            if descending {
                vns.sort_by_key(|a| std::cmp::Reverse(a.rating.unwrap_or(0)));
            } else {
                vns.sort_by_key(|a| a.rating.unwrap_or(0));
            }
        }
        LibrarySortMode::TitleAsc | LibrarySortMode::TitleDesc => {
            if descending {
                vns.sort_by_cached_key(|a| std::cmp::Reverse(a.title.to_lowercase()));
            } else {
                vns.sort_by_cached_key(|a| a.title.to_lowercase());
            }
        }
        LibrarySortMode::LastPlayed => {
            if descending {
                vns.sort_by_cached_key(|a| std::cmp::Reverse(latest_played_at(a)));
            } else {
                vns.sort_by_cached_key(latest_played_at);
            }
        }
        LibrarySortMode::MostPlaytime => {
            if descending {
                vns.sort_by_cached_key(|a| std::cmp::Reverse(total_playtime_seconds(a)));
            } else {
                vns.sort_by_cached_key(total_playtime_seconds);
            }
        }
        LibrarySortMode::Custom => {
            let order_map: std::collections::HashMap<u64, usize> = custom_order
                .iter()
                .enumerate()
                .map(|(idx, &id)| (id, idx))
                .collect();
            vns.sort_by(|a, b| {
                let pos_a = order_map.get(&a.id).copied();
                let pos_b = order_map.get(&b.id).copied();
                match (pos_a, pos_b) {
                    (Some(ia), Some(ib)) => ia.cmp(&ib),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => b.id.cmp(&a.id),
                }
            });
        }
    }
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
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let finished = Arc::new(AtomicBool::new(false));
        let finished_worker = Arc::clone(&finished);

        let handle = std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                match job {
                    SaveJob::Library { .. } | SaveJob::Settings(_) => {
                        let _ = gate_rx.recv();
                        finished_worker.store(true, Ordering::SeqCst);
                    }
                    SaveJob::Flush(done_tx) => {
                        let _ = done_tx.send(());
                    }
                }
            }
        });

        tx.send(SaveJob::Settings(AppSettings::default())).unwrap();
        let releaser = std::thread::spawn(move || {
            let _ = gate_tx.send(());
        });
        flush_save_jobs_on(&tx);
        assert!(finished.load(Ordering::SeqCst));

        releaser.join().unwrap();
        drop(tx);
        handle.join().unwrap();
    }

    #[test]
    fn test_initial_shelf_resolves_legacy_combined_filters() {
        let fav_only = AppSettings {
            filter_favourites_only: true,
            filter_status: None,
            ..Default::default()
        };
        assert_eq!(initial_shelf_from_settings(&fav_only), LibraryFilterMode::Favourites);

        let status_and_fav = AppSettings {
            filter_favourites_only: true,
            filter_status: Some(NovelStatus::Completed),
            ..Default::default()
        };
        assert_eq!(
            initial_shelf_from_settings(&status_and_fav),
            LibraryFilterMode::Status(NovelStatus::Completed)
        );
    }

    #[test]
    fn test_matches_library_filters_checks_shelf_tag_and_query() {
        let vn = VisualNovel {
            title: "Subarashiki Hibi".to_string(),
            status: Some(NovelStatus::Reading),
            is_favourite: true,
            tags: vec!["Psychological".to_string(), "Drama".to_string()],
            ..Default::default()
        };

        assert!(matches_library_filters(
            &vn,
            "hibi",
            &LibraryFilterMode::Status(NovelStatus::Reading),
            Some("psychological"),
        ));
        assert!(!matches_library_filters(
            &vn,
            "hibi",
            &LibraryFilterMode::Status(NovelStatus::Completed),
            None,
        ));
        assert!(matches_library_filters(
            &vn,
            "",
            &LibraryFilterMode::Favourites,
            Some("Drama"),
        ));
    }

    #[test]
    fn test_sort_vns_slice_custom_order_preserves_manual_and_appends_new() {
        let mut vns = vec![
            VisualNovel { id: 1, title: "Alpha".to_string(), ..Default::default() },
            VisualNovel { id: 2, title: "Beta".to_string(), ..Default::default() },
            VisualNovel { id: 3, title: "Gamma".to_string(), ..Default::default() },
        ];
        sort_vns_slice(&mut vns, &LibrarySortMode::Custom, false, &[2, 1]);
        let ids: Vec<u64> = vns.iter().map(|vn| vn.id).collect();
        assert_eq!(ids, vec![2, 1, 3]);
    }
}
