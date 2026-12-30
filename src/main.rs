mod covers;
mod discord_presence;
mod game_process;
mod launcher;
mod logs;
mod models;
mod storage;
mod system;
mod theme;
mod updater;
mod views;
mod vn_markup;
mod vndb;
mod wine;

use covers::{
    cache_cover_image, clear_unused_cached_covers, cover_cache_stats, find_cached_cover_for_url,
    format_byte_size, validate_and_read_local_image,
};
use discord_presence::DiscordPresence;
#[cfg(target_os = "linux")]
use launcher::install_steam_tool_wrapper;
use launcher::{LaunchOptions, ToolLaunch, launch_executable, launch_steam_tool, parse_launch_environment};

use logs::{launch_logs_dir, new_launch_log_path, update_latest_launch_log};
use models::{
    AppNotification, AppSettings, Collection, LaunchMode, LibraryFilterMode, LibrarySortMode,
    LibraryViewMode, NotificationLevel, NovelStatus, PlaySession, StoryRoute, VisualNovel,
    default_umu_game_id, reorder_custom_ids,
};
use storage::{
    yakata_data_dir, load_library, load_settings, save_library,
    save_settings,
};
use system::{is_flatpak_document_portal_path, open_folder, percent_decode, umu_launcher_is_available};
use theme::{AdaptiveTheme, extract_wallpaper_theme};
use updater::UpdateState;
use views::{
    AddTab, AddVnForm, CollectionCardItem, CollectionModal, CollectionSavePayload, DetailView,
    Dropdown, DropdownOption, LibraryCardItem, LibraryEntry, LibraryView, NewVN,
    PendingAddPayload, SettingsView, collect_dropped_batch, extract_dropped_paths,
    invalidate_cover_cache, local_path_to_asset_url,
    icons::{
        ArrowLeftIcon, BookmarkActionIcon, ChevronDownIcon, CloseIcon, GridViewIcon, ListViewIcon,
        PlusIcon, SortArrowIcon, StackIcon, WindowCloseIcon, WindowMaxIcon, WindowMinIcon,
    },
};

use chrono::Utc;
use dioxus::desktop::{
    Config, WindowBuilder, icon_from_memory,
    tao::{
        dpi::LogicalSize,
        event::{Event, WindowEvent},
        window::ResizeDirection,
    },
    wry::http::Response as HttpResponse,
};
use dioxus::html::input_data::keyboard_types::{Code, Key, Modifiers};
use dioxus::prelude::*;
use std::borrow::{Borrow, Cow};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;

const MAIN_CSS: Asset = asset!("/assets/main.css");
const BG_IMAGE: Asset = asset!("/assets/yakata_bg.jpg");
const LOGO_IMAGE: Asset = asset!("/assets/yakatalogo.png");
const DISPLAY_FONT_LATIN: Asset = asset!("/assets/fonts/CormorantGaramond-SemiBold-Latin.woff2");
const DISPLAY_FONT_LATIN_EXT: Asset =
    asset!("/assets/fonts/CormorantGaramond-SemiBold-LatinExt.woff2");
const DISPLAY_FONT_CYRILLIC: Asset =
    asset!("/assets/fonts/CormorantGaramond-SemiBold-Cyrillic.woff2");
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

fn build_http_response(
    status: u16,
    content_type: &'static str,
    body: Cow<'static, [u8]>,
    cache_immutable: bool,
) -> HttpResponse<Cow<'static, [u8]>> {
    let mut builder = HttpResponse::builder()
        .status(status)
        .header("Content-Type", content_type)
        .header("X-Content-Type-Options", "nosniff");
    if cache_immutable {
        builder = builder.header("Cache-Control", "public, max-age=31536000, immutable");
    }
    builder.body(body).unwrap_or_else(|_| {
        HttpResponse::new(Cow::Borrowed(b"Internal Server Error" as &[u8]))
    })
}

fn extract_yakata_local_path(
    request: &dioxus::desktop::wry::http::Request<Vec<u8>>,
) -> Option<String> {
    if request.uri().path() != "/local" {
        return None;
    }
    let query = request.uri().query()?;
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=')
            && key == "path"
        {
            let decoded = percent_decode(value);
            if !decoded.trim().is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

fn main() {
    let config = Config::new()
        .with_custom_head(r#"<meta name="color-scheme" content="dark"><style>html,body{background-color:#0a080a;margin:0;}.logo-image{max-width:140px;height:auto;}.app-frame{visibility:hidden;}</style>"#.to_string())
        .with_asynchronous_custom_protocol("yakata", |_webview_id, request, responder| {
            let Some(path_str) = extract_yakata_local_path(&request) else {
                responder.respond(build_http_response(
                    404,
                    "text/plain; charset=utf-8",
                    Cow::Borrowed(b"Not Found"),
                    false,
                ));
                return;
            };
            tokio::spawn(async move {
                let response = match tokio::task::spawn_blocking(move || {
                    validate_and_read_local_image(&path_str)
                })
                .await
                {
                    Ok(Ok((bytes, mime))) => {
                        build_http_response(200, mime, Cow::Owned(bytes), true)
                    }
                    Ok(Err(403)) => build_http_response(
                        403,
                        "text/plain; charset=utf-8",
                        Cow::Borrowed(b"Forbidden"),
                        false,
                    ),
                    Ok(Err(413)) => build_http_response(
                        413,
                        "text/plain; charset=utf-8",
                        Cow::Borrowed(b"Payload Too Large"),
                        false,
                    ),
                    Ok(Err(415)) => build_http_response(
                        415,
                        "text/plain; charset=utf-8",
                        Cow::Borrowed(b"Unsupported Media Type"),
                        false,
                    ),
                    _ => build_http_response(
                        404,
                        "text/plain; charset=utf-8",
                        Cow::Borrowed(b"Not Found"),
                        false,
                    ),
                };
                responder.respond(response);
            });
        })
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
fn DisplayFontStyle() -> Element {
    rsx! {
        style {
            r#"
@font-face {{
    font-family: "Cormorant Garamond";
    font-style: normal;
    font-weight: 600;
    font-display: swap;
    src: url('{DISPLAY_FONT_CYRILLIC}') format('woff2');
    unicode-range: U+0301, U+0400-045F, U+0490-0491, U+04B0-04B1, U+2116;
}}
@font-face {{
    font-family: "Cormorant Garamond";
    font-style: normal;
    font-weight: 600;
    font-display: swap;
    src: url('{DISPLAY_FONT_LATIN_EXT}') format('woff2');
    unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C0, U+2113, U+2C60-2C7F, U+A720-A7FF;
}}
@font-face {{
    font-family: "Cormorant Garamond";
    font-style: normal;
    font-weight: 600;
    font-display: swap;
    src: url('{DISPLAY_FONT_LATIN}') format('woff2');
    unicode-range: U+0000-002C, U+002E-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-200F, U+2011-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD;
}}
"#
        }
    }
}

#[component]
fn BackgroundStyle(
    custom_path: Option<String>,
    adaptive_theme: Option<AdaptiveTheme>,
) -> Element {
    let bg_style = match custom_path.as_deref().and_then(local_path_to_asset_url) {
        Some(url) => format!("--app-bg-image: url('{url}');"),
        None => format!("--app-bg-image: url('{BG_IMAGE}');"),
    };
    let theme_vars = adaptive_theme
        .as_ref()
        .map(AdaptiveTheme::to_css_vars)
        .unwrap_or_default();
    rsx! {
        style {
            r#":root, .app-frame {{ {theme_vars} }} .app-frame {{ {bg_style} }}"#
        }
    }
}

#[component]
fn App() -> Element {
    let (mut saved_library, library_load_error) = match load_library() {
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
    let (startup_cover_jobs, startup_covers_modified) =
        repair_missing_cached_covers(&mut saved_library);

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
    let saved_view_mode = saved_settings.library_view_mode;
    let saved_shelf = initial_shelf_from_settings(&saved_settings);

    let mut selected_tag_filter = use_signal(|| None::<String>);
    let selected_tag = selected_tag_filter.read().clone();

    let mut settings = use_signal(move || saved_settings);
    let mut adaptive_theme = use_signal(|| None::<AdaptiveTheme>);
    let mut theme_extract_token = use_signal(|| 0u64);

    let theme_source = use_memo(move || {
        let s = settings.read();
        if s.adapt_theme_to_wallpaper {
            s.custom_background_path.clone()
        } else {
            None
        }
    });

    use_effect(move || {
        let source = theme_source.read().clone();
        let token = theme_extract_token.peek().wrapping_add(1);
        theme_extract_token.set(token);
        let Some(path) = source else {
            adaptive_theme.set(None);
            return;
        };
        spawn(async move {
            let extracted = tokio::task::spawn_blocking(move || {
                extract_wallpaper_theme(std::path::Path::new(&path))
            })
            .await
            .ok()
            .flatten();
            if *theme_extract_token.peek() == token {
                adaptive_theme.set(extracted);
            }
        });
    });

    let mut search_query = use_signal(String::new);
    let mut debounced_search_query = use_signal(String::new);
    let mut search_debounce_token = use_signal(|| 0u64);
    let mut show_add_form = use_signal(|| false);
    let mut add_initial_tab = use_signal(|| AddTab::Single);
    let mut pending_add_drop = use_signal(|| None::<PendingAddPayload>);
    let mut collection_modal_state = use_signal(|| None::<(Option<Collection>, Vec<u64>)>);
    let mut collections_expanded = use_signal(|| true);

    let mut library_sort_mode = use_signal(|| saved_library_sort_mode);
    let selected_sort_mode = library_sort_mode.read().clone();
    let mut sort_descending = use_signal(|| saved_sort_descending);
    let is_sort_descending = *sort_descending.read();
    let mut library_view_mode = use_signal(|| saved_view_mode);
    let current_view_mode = *library_view_mode.read();

    let active_shelf = use_signal(|| saved_shelf);
    let current_shelf = active_shelf.read().clone();

    let mut search_input_node = use_signal(|| None::<Rc<MountedData>>);
    let mut add_button_node = use_signal(|| None::<Rc<MountedData>>);
    let mut empty_add_button_node = use_signal(|| None::<Rc<MountedData>>);
    let mut focus_search_pending = use_signal(|| false);
    let mut cache_stats_rev = use_signal(|| 0u64);
    let mut library_generation = use_signal(|| 0u64);
    let mut vndb_sync_progress = use_signal(|| None::<(usize, usize)>);
    let detected_leproc_path = use_hook(launcher::detect_leproc_path);

    let cached_cover_stats = use_memo(move || {
        let _ = *cache_stats_rev.read();
        let s = settings.peek();
        let active_paths = collect_active_cover_paths(
            &vns.peek(),
            s.custom_background_path.as_deref(),
            &s.collections,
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
            while let Ok(first_job) = job_rx.recv() {
                let mut pending_library: Option<(Vec<VisualNovel>, String)> = None;
                let mut pending_settings: Option<AppSettings> = None;
                let mut pending_flushes: Vec<mpsc::SyncSender<()>> = Vec::new();

                let mut ingest = |job: SaveJob| match job {
                    SaveJob::Library { data, error_message } => {
                        pending_library = Some((data, error_message));
                    }
                    SaveJob::Settings(s) => {
                        pending_settings = Some(s);
                    }
                    SaveJob::Flush(done_tx) => {
                        pending_flushes.push(done_tx);
                    }
                };

                ingest(first_job);
                while let Ok(next_job) = job_rx.try_recv() {
                    ingest(next_job);
                }

                if let Some((data, error_message)) = pending_library {
                    if LIBRARY_SAVE_LOCKED.load(Ordering::SeqCst) {
                        eprintln!("Skipping queued library save while initial load error is active");
                    } else if let Err(error) = save_library(data) {
                        eprintln!("{error_message}: {error}");
                        let _ = err_tx.send(format!("{error_message}: {error}"));
                    }
                }
                if let Some(settings_data) = pending_settings {
                    if SETTINGS_SAVE_LOCKED.load(Ordering::SeqCst) {
                        eprintln!("Skipping queued settings save while initial load error is active");
                    } else if let Err(error) = save_settings(settings_data) {
                        eprintln!("Could not save settings: {error}");
                        let _ = err_tx.send(format!("Could not save settings: {error}"));
                    }
                }
                for done_tx in pending_flushes {
                    let _ = done_tx.send(());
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
        if startup_covers_modified && !LIBRARY_SAVE_LOCKED.load(Ordering::SeqCst) {
            let _ = job_tx.send(SaveJob::Library {
                data: vns.peek().clone(),
                error_message: "Could not save updated cover paths".to_string(),
            });
        }
        if !startup_cover_jobs.is_empty() && !LIBRARY_SAVE_LOCKED.load(Ordering::SeqCst) {
            spawn_cover_cache_jobs(startup_cover_jobs, vns, cache_stats_rev);
        }
        job_tx
    });

    let mut toast_hovered = use_signal(|| false);
    let mut notification_token = use_signal(|| 0u64);
    use_effect(move || {
        let current = notification.read().clone();
        let current_token = *notification_token.peek() + 1;
        notification_token.set(current_token);
        let Some(notif) = current else {
            toast_hovered.set(false);
            return;
        };
        if notif.level == NotificationLevel::Error {
            toast_hovered.set(false);
            return;
        }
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
                        if (search && !search.closest('[inert]')) {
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
        let (tx, mut rx) =
            tokio::sync::mpsc::unbounded_channel::<(u64, u64, Option<PlaySession>)>();
        let mut vns_signal = vns;
        let mut running_signal = running_vn_ids;
        let gen_signal = library_generation;
        let save_tx = save_tx_for_sessions;
        spawn(async move {
            while let Some((launch_gen, vn_id, maybe_session)) = rx.recv().await {
                running_signal.write().remove(&vn_id);
                if launch_gen != *gen_signal.peek() {
                    continue;
                }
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

    let mut update_state = use_signal(|| UpdateState::Idle);
    use_hook(|| {
        let mut update_signal = update_state;
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            if let Some(tag) = system::check_latest_github_release().await
                && *update_signal.peek() == UpdateState::Idle
            {
                update_signal.set(UpdateState::Available(tag));
            }
        });
    });

    let mut current_view = use_signal(|| AppView::Library);
    let selected_view = current_view.read().clone();

    let library_summary = use_memo(move || {
        let vns_guard = vns.read();
        let total = vns_guard.len();
        let favs = vns_guard.iter().filter(|vn| vn.is_favourite).count();
        let statuses: Vec<(NovelStatus, usize)> = NovelStatus::all()
            .iter()
            .map(|status| {
                let count = vns_guard
                    .iter()
                    .filter(|vn| vn.status == Some(*status))
                    .count();
                (*status, count)
            })
            .collect();
        let mut tags: Vec<String> = vns_guard
            .iter()
            .flat_map(|vn| vn.tags.iter().cloned())
            .collect();
        tags.sort_by_key(|tag| tag.to_lowercase());
        tags.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        (total, favs, statuses, tags)
    });

    let filtered_entries = use_memo(move || {
        let search_text = debounced_search_query.read().to_lowercase();
        let current_shelf = active_shelf.read().clone();
        let selected_tag = selected_tag_filter.read().clone();
        let sort_mode = library_sort_mode.read().clone();
        let is_desc = *sort_descending.read();
        let settings_guard = settings.read();
        let custom_order = settings_guard.custom_order.clone();
        let collections = settings_guard.collections.clone();
        drop(settings_guard);

        let vns_guard = vns.read();
        let mut matched: Vec<&VisualNovel> = vns_guard
            .iter()
            .filter(|vn| {
                matches_library_filters(
                    vn,
                    &search_text,
                    &current_shelf,
                    selected_tag.as_deref(),
                    &collections,
                )
            })
            .collect();
        sort_vns_slice(&mut matched, &sort_mode, is_desc, &custom_order);

        let collapse_collections = current_shelf == LibraryFilterMode::All
            && search_text.trim().is_empty()
            && selected_tag.is_none();
        let entries = build_library_entries(&matched, &collections, collapse_collections);
        (entries, matched.len())
    });

    let (total_vns_count, fav_vns_count, status_counts, available_tags) =
        library_summary.read().clone();
    let (entries, matched_novels_count) = filtered_entries.read().clone();
    let is_filtered_empty = entries.is_empty();
    let is_add_open = *show_add_form.read();
    let is_collection_modal_open = collection_modal_state.read().is_some();
    let is_any_modal_open = is_add_open || is_collection_modal_open;
    let collections_snapshot = settings.read().collections.clone();
    let valid_vn_ids_set: HashSet<u64> = vns.read().iter().map(|vn| vn.id).collect();
    let sidebar_collections: Vec<(u64, String, usize)> = collections_snapshot
        .iter()
        .map(|col| {
            let count = col
                .vn_ids
                .iter()
                .filter(|id| valid_vn_ids_set.contains(id))
                .count();
            (col.id, col.name.clone(), count)
        })
        .collect();
    let active_collection_id = match current_shelf {
        LibraryFilterMode::Collection(cid) => Some(cid),
        _ => None,
    };
    let shelf_heading = shelf_title(&current_shelf, &collections_snapshot);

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
    let session_tx_for_grid = session_tx;

    let vndb_auto_sync_tx = use_hook(|| {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<VndbAutoSyncJob>();
        let mut notif = notification;
        spawn(async move {
            while let Some(job) = rx.recv().await {
                if let Err(err) =
                    vndb::update_user_list_entry(&job.vndb_id, job.patch, &job.token).await
                {
                    notif.set(Some(AppNotification {
                        level: NotificationLevel::Warning,
                        message: format!("VNDB sync failed for \"{}\": {err}", job.title),
                    }));
                }
            }
        });
        tx
    });
    let vndb_sync_tx_grid = vndb_auto_sync_tx.clone();
    let vndb_sync_tx_status = vndb_auto_sync_tx.clone();
    let vndb_sync_tx_rating = vndb_auto_sync_tx;

    let frame_class = if settings.read().translucent_panels {
        "app-frame translucent-panels"
    } else {
        "app-frame"
    };

    rsx! {
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        DisplayFontStyle {}
        BackgroundStyle {
            custom_path: settings.read().custom_background_path.clone(),
            adaptive_theme: adaptive_theme.read().clone(),
        }

        main {
            class: "{frame_class}",
            tabindex: "-1",
            ondragover: move |evt| {
                evt.prevent_default();
            },
            ondrop: move |evt| {
                evt.prevent_default();
                if *show_add_form.read()
                    || collection_modal_state.read().is_some()
                    || *current_view.read() != AppView::Library
                {
                    return;
                }
                let batch = collect_dropped_batch(&extract_dropped_paths(&evt));
                if !batch.is_empty() {
                    let payload = PendingAddPayload {
                        executable_paths: batch.executables,
                        folder_paths: batch.folders,
                        cover_path: batch.images.into_iter().next(),
                    };
                    add_initial_tab.set(AddTab::Single);
                    pending_add_drop.set(Some(payload));
                    show_add_form.set(true);
                }
            },
            onkeydown: move |evt| {
                let mod_pressed = evt.modifiers().contains(Modifiers::CONTROL)
                    || evt.modifiers().contains(Modifiers::META);
                if mod_pressed && evt.code() == Code::KeyF {
                    evt.prevent_default();
                    if *show_add_form.read()
                        || collection_modal_state.read().is_some()
                        || vns.read().is_empty()
                    {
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
                } else if evt.key() == Key::Escape && collection_modal_state.read().is_some() {
                    collection_modal_state.set(None);
                } else if evt.key() == Key::Escape && *show_add_form.read() {
                    show_add_form.set(false);
                    pending_add_drop.set(None);
                    let focus_target = add_button_node
                        .read()
                        .clone()
                        .or_else(|| empty_add_button_node.read().clone());
                    if let Some(node) = focus_target {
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

            div {
                class: "win-titlebar",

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
                inert: if is_any_modal_open { Some("") } else { None::<&str> },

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
                        div { class: "sidebar-divider" }
                        {
                            let has_collections = !sidebar_collections.is_empty();
                            rsx! {
                                div { class: "sidebar-collections-header",
                                    button {
                                        class: "sidebar-collections-toggle",
                                        r#type: "button",
                                        aria_expanded: if *collections_expanded.read() { "true" } else { "false" },
                                        onclick: move |_| {
                                            if has_collections {
                                                collections_expanded.toggle();
                                            } else {
                                                collection_modal_state.set(Some((None, Vec::new())));
                                            }
                                        },
                                        span { class: "sidebar-section-label", "Collections" }
                                        if has_collections {
                                            span { class: "sidebar-section-chevron",
                                                ChevronDownIcon {
                                                    open: *collections_expanded.read(),
                                                    size: 13,
                                                    collapsed_right: true,
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "sidebar-add-col-btn",
                                        r#type: "button",
                                        "data-tooltip": "New collection",
                                        "data-tooltip-align": "right",
                                        aria_label: "New collection",
                                        onclick: move |_| {
                                            collection_modal_state.set(Some((None, Vec::new())));
                                        },
                                        PlusIcon { size: 12 }
                                    }
                                }
                            }
                        }
                        if *collections_expanded.read() {
                            for (col_id, col_name, col_count) in sidebar_collections.iter().cloned() {
                                {
                                    let is_col_active = selected_view == AppView::Library
                                        && current_shelf == LibraryFilterMode::Collection(col_id);
                                    rsx! {
                                        button {
                                            key: "col-{col_id}",
                                            class: if is_col_active {
                                                "nav-item shelf-item active"
                                            } else {
                                                "nav-item shelf-item"
                                            },
                                            onclick: move |_| {
                                                apply_shelf_selection(
                                                    LibraryFilterMode::Collection(col_id),
                                                    current_view,
                                                    active_shelf,
                                                    settings,
                                                );
                                            },
                                            span { class: "shelf-label shelf-label-with-icon",
                                                span { class: "shelf-bookmark-icon",
                                                    StackIcon { size: 12 }
                                                }
                                                span { class: "shelf-name-text", "{col_name}" }
                                            }
                                            span { class: "shelf-count", "{col_count}" }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "sidebar-bottom",
                        if let Some(tag) = update_state.read().available_tag().map(str::to_string) {
                            {
                                let current_update = update_state.read().clone();
                                let is_busy = current_update.is_busy();
                                let update_label = match &current_update {
                                    UpdateState::Downloading {
                                        percent: Some(pct),
                                        ..
                                    } => format!("Downloading {pct}%"),
                                    UpdateState::Downloading { percent: None, .. } => {
                                        "Downloading...".to_string()
                                    }
                                    UpdateState::Installing(t) => format!("Installing {t}..."),
                                    _ => format!("Update {tag}"),
                                };
                                let click_tag = tag.clone();
                                rsx! {
                                    div { class: "sidebar-update-wrapper",
                                        button {
                                            class: "sidebar-update-item",
                                            disabled: is_busy,
                                            aria_label: "Download and install {tag}",
                                            onclick: move |_| {
                                                start_release_install(
                                                    click_tag.clone(),
                                                    running_vn_ids,
                                                    update_state,
                                                    notification,
                                                );
                                            },
                                            "{update_label}"
                                        }
                                    }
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
                                            let val = event.value();
                                            search_query.set(val.clone());
                                            let token = *search_debounce_token.peek() + 1;
                                            search_debounce_token.set(token);
                                            if val.trim().is_empty() || total_vns_count <= 150 {
                                                debounced_search_query.set(val);
                                            } else {
                                                spawn(async move {
                                                    tokio::time::sleep(std::time::Duration::from_millis(140)).await;
                                                    if *search_debounce_token.peek() == token {
                                                        debounced_search_query.set(val);
                                                    }
                                                });
                                            }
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
                                                reset_library_scroll();
                                            },
                                        }

                                        button {
                                            class: "topbar-sort-direction-btn",
                                            r#type: "button",
                                            disabled: selected_sort_mode == LibrarySortMode::Custom,
                                            "data-tooltip": if selected_sort_mode == LibrarySortMode::Custom {
                                                if current_view_mode == LibraryViewMode::Grid {
                                                    "Drag cards to reorder"
                                                } else {
                                                    "Switch to Grid view to reorder"
                                                }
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
                                                reset_library_scroll();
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
                                                        reset_library_scroll();
                                                    },
                                                }
                                            }
                                        }
                                    }

                                    div {
                                        class: "topbar-view-toggle",
                                        role: "group",
                                        aria_label: "Library view",
                                        button {
                                            class: if current_view_mode == LibraryViewMode::Grid {
                                                "topbar-view-btn active"
                                            } else {
                                                "topbar-view-btn"
                                            },
                                            r#type: "button",
                                            "data-tooltip": "Grid view",
                                            aria_label: "Grid view",
                                            aria_pressed: if current_view_mode == LibraryViewMode::Grid { "true" } else { "false" },
                                            onclick: move |_| {
                                                if *library_view_mode.peek() != LibraryViewMode::Grid {
                                                    library_view_mode.set(LibraryViewMode::Grid);
                                                    settings.write().library_view_mode = LibraryViewMode::Grid;
                                                    save_settings_or_log(&settings);
                                                    reset_library_scroll();
                                                }
                                            },
                                            GridViewIcon { size: 14 }
                                        }
                                        button {
                                            class: if current_view_mode == LibraryViewMode::List {
                                                "topbar-view-btn active"
                                            } else {
                                                "topbar-view-btn"
                                            },
                                            r#type: "button",
                                            "data-tooltip": "List view",
                                            "data-tooltip-align": "right",
                                            aria_label: "List view",
                                            aria_pressed: if current_view_mode == LibraryViewMode::List { "true" } else { "false" },
                                            onclick: move |_| {
                                                if *library_view_mode.peek() != LibraryViewMode::List {
                                                    library_view_mode.set(LibraryViewMode::List);
                                                    settings.write().library_view_mode = LibraryViewMode::List;
                                                    save_settings_or_log(&settings);
                                                    reset_library_scroll();
                                                }
                                            },
                                            ListViewIcon { size: 14 }
                                        }
                                    }

                                    span { class: "topbar-divider", "aria-hidden": "true" }

                                    button {
                                        class: "topbar-add-button",
                                        r#type: "button",
                                        aria_label: "Add visual novel",
                                        onmounted: move |evt| {
                                            add_button_node.set(Some(evt.data()));
                                        },
                                        onclick: move |_| {
                                            add_initial_tab.set(AddTab::Single);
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
                                            matched_novels_count,
                                            total_vns_count,
                                        );
                                        rsx! {
                                            div { class: "library-header",
                                                div { class: "library-heading-left",
                                                    if active_collection_id.is_some() {
                                                        button {
                                                            class: "library-back-btn",
                                                            r#type: "button",
                                                            "data-tooltip": "Back to all novels",
                                                            "data-tooltip-align": "left",
                                                            aria_label: "Back to all novels",
                                                            onclick: move |_| {
                                                                apply_shelf_selection(
                                                                    LibraryFilterMode::All,
                                                                    current_view,
                                                                    active_shelf,
                                                                    settings,
                                                                );
                                                            },
                                                            ArrowLeftIcon { size: 14 }
                                                        }
                                                    }
                                                    h2 { "{shelf_heading}" }
                                                    span { class: "library-count", "{count_label}" }
                                                    if let Some(col_id) = active_collection_id {
                                                        button {
                                                            class: "library-edit-col-btn",
                                                            r#type: "button",
                                                            aria_label: "Edit collection",
                                                            onclick: move |_| {
                                                                if let Some(col) = settings
                                                                    .read()
                                                                    .collections
                                                                    .iter()
                                                                    .find(|c| c.id == col_id)
                                                                    .cloned()
                                                                {
                                                                    collection_modal_state.set(Some((Some(col), Vec::new())));
                                                                }
                                                            },
                                                            "Edit"
                                                        }
                                                    }
                                                    if let Some(ref tag) = selected_tag {
                                                        button {
                                                            class: "library-clear-tag",
                                                            r#type: "button",
                                                            "data-tooltip": "Clear tag filter",
                                                            aria_label: "Clear tag filter {tag}",
                                                            onclick: move |_| {
                                                                selected_tag_filter.set(None);
                                                                reset_library_scroll();
                                                            },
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
                                    entries: entries.clone(),
                                    view_mode: current_view_mode,
                                    collections: collections_snapshot
                                        .iter()
                                        .map(|c| (c.id, c.name.clone()))
                                        .collect(),
                                    total_vns_count,
                                    has_active_filter: !debounced_search_query.read().trim().is_empty()
                                        || selected_tag.is_some(),
                                    is_collection_view: active_collection_id.is_some(),
                                    selected_vn_id: selected_vn_id_value,
                                    running_vn_ids: running_vn_ids.read().clone(),
                                    blur_nsfw: settings.read().blur_nsfw,

                                    on_select: move |id| {
                                        selected_vn_id.set(Some(id));
                                    },

                                    on_open_collection: move |col_id| {
                                        apply_shelf_selection(
                                            LibraryFilterMode::Collection(col_id),
                                            current_view,
                                            active_shelf,
                                            settings,
                                        );
                                    },

                                    on_edit_collection: move |col_id| {
                                        if let Some(col) = settings
                                            .read()
                                            .collections
                                            .iter()
                                            .find(|c| c.id == col_id)
                                            .cloned()
                                        {
                                            collection_modal_state.set(Some((Some(col), Vec::new())));
                                        }
                                    },

                                    on_delete_collection: move |col_id| {
                                        delete_collection_by_id(
                                            col_id,
                                            settings,
                                            active_shelf,
                                            current_view,
                                            notification,
                                            cache_stats_rev,
                                        );
                                    },

                                    on_toggle_vn_collection: move |(col_id, vn_id): (u64, u64)| {
                                        toggle_vn_in_collection(settings, col_id, vn_id);
                                    },

                                    on_new_collection_with_vn: move |vn_id| {
                                        collection_modal_state.set(Some((None, vec![vn_id])));
                                    },

                                    on_reorder: move |(dragged_id, before_id): (u64, Option<u64>)| {
                                        let cur_mode = library_sort_mode.read().clone();
                                        let cur_desc = *sort_descending.read();
                                        let cur_custom = settings.read().custom_order.clone();
                                        let vns_guard = vns.read();
                                        let mut all_sorted: Vec<&VisualNovel> = vns_guard.iter().collect();
                                        sort_vns_slice(&mut all_sorted, &cur_mode, cur_desc, &cur_custom);
                                        let all_ordered_ids: Vec<u64> = all_sorted.iter().map(|vn| vn.id).collect();
                                        drop(vns_guard);
                                        let visible_vn_ids: Vec<u64> = filtered_entries
                                            .read()
                                            .0
                                            .iter()
                                            .filter_map(|e| match e {
                                                LibraryEntry::Novel(card) => Some(card.id),
                                                LibraryEntry::Collection(_) => None,
                                            })
                                            .collect();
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
                                            *library_generation.peek(),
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
                                        maybe_auto_sync_vndb(
                                            vns,
                                            settings,
                                            &vndb_sync_tx_grid,
                                            id,
                                            vndb::VndbSyncPatch {
                                                status: Some(Some(NovelStatus::Completed)),
                                                vote: vndb::VndbVoteUpdate::Unchanged,
                                            },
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

                                    on_delete: move |id| {
                                        delete_vn_by_id(
                                            id,
                                            vns,
                                            settings,
                                            selected_vn_id,
                                            cache_stats_rev,
                                        );
                                    },

                                    on_open_add_tab: move |tab| {
                                        pending_add_drop.set(None);
                                        add_initial_tab.set(tab);
                                        show_add_form.set(true);
                                    },

                                    on_empty_button_mounted: move |node| {
                                        empty_add_button_node.set(Some(node));
                                    },

                                    on_reset_filters: move |_| {
                                        let next_tok = *search_debounce_token.peek() + 1;
                                        search_debounce_token.set(next_tok);
                                        search_query.set(String::new());
                                        debounced_search_query.set(String::new());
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
                                        vn_collections: collections_snapshot
                                            .iter()
                                            .filter(|c| c.vn_ids.contains(&vn.id))
                                            .map(|c| (c.id, c.name.clone()))
                                            .collect(),
                                        all_collections: collections_snapshot
                                            .iter()
                                            .map(|c| (c.id, c.name.clone(), c.vn_ids.contains(&vn.id)))
                                            .collect(),
                                        can_sync_vndb: vn.vndb_id.is_some()
                                            && !settings.read().vndb_api_token.trim().is_empty(),
                                        vn,
                                        blur_nsfw: settings.read().blur_nsfw,
                                        wine_runners: wine_runners.clone(),
                                        proton_runners: proton_runners.clone(),
                                        steam_prefixes: steam_prefixes.clone(),
                                        steam_launch_option: steam_launch_option.clone(),
                                        on_open_collection: move |col_id| {
                                            apply_shelf_selection(
                                                LibraryFilterMode::Collection(col_id),
                                                current_view,
                                                active_shelf,
                                                settings,
                                            );
                                        },
                                        on_toggle_collection: move |(col_id, vn_id)| {
                                            toggle_vn_in_collection(settings, col_id, vn_id);
                                        },
                                        on_create_collection_for_vn: move |vn_id| {
                                            collection_modal_state.set(Some((None, vec![vn_id])));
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
                                            reset_library_scroll();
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
                                                            message: "Flatpak returned a temporary portal path. Move the game to a regular folder like ~/Games and pick it again."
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
                                                *library_generation.peek(),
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
                                                            message: "Could not run tool: novel not found".to_string(),
                                                        }),
                                                    );

                                                return;
                                            };
                                            if vn.launch_mode == LaunchMode::Proton && !umu_launcher_is_available() {
                                                notification
                                                    .set(
                                                        Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: "Could not run tool: UMU Launcher not found. Install umu-launcher to run tools with Proton."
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
                                                                message: "Could not run tool: Steam App ID not configured".to_string(),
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
                                                    launch_arguments: String::new(),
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
                                                        message: format!("Queued tool inside {}'s Steam environment", vn.title),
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
                                                            eprintln!("Could not wait for tool process: {error}");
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
                                            delete_vn_by_id(
                                                id,
                                                vns,
                                                settings,
                                                selected_vn_id,
                                                cache_stats_rev,
                                            );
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
                                                            message: "Flatpak returned a temporary portal path for this image. Grant Yakata access to the folder and pick it again."
                                                                .to_string(),
                                                        }),
                                                    );
                                                return;
                                            }
                                            if !trimmed_cover_path.is_empty() {
                                                invalidate_cover_cache(&trimmed_cover_path);
                                            }
                                            update_vn_and_save(
                                                &mut vns,
                                                id,
                                                move |vn| {
                                                    if let Some(old_path) = vn.cover_path.as_deref() {
                                                        invalidate_cover_cache(old_path);
                                                    }
                                                    vn.cover_path = if trimmed_cover_path.is_empty() {
                                                        None
                                                    } else {
                                                        Some(trimmed_cover_path)
                                                    };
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
                                                            message: "Could not refresh cover: novel not found".to_string(),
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
                                                match cache_cover_image(cover_url, true).await {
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

                                        on_sync_vndb: move |id| {
                                            let token = settings.peek().vndb_api_token.trim().to_string();
                                            if token.is_empty() {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Warning,
                                                    message: "Set a VNDB API token in Settings first".to_string(),
                                                }));
                                                return;
                                            }
                                            let target = vns
                                                .peek()
                                                .iter()
                                                .find(|vn| vn.id == id)
                                                .map(|vn| (vn.title.clone(), vn.vndb_id.clone(), vn.status, vn.rating));
                                            let Some((title, Some(vndb_id), status, rating)) = target else {
                                                return;
                                            };
                                            if status.is_none() && rating.is_none() {
                                                notification.set(Some(AppNotification {
                                                    level: NotificationLevel::Info,
                                                    message: format!("Set a status or rating for \"{title}\" before syncing to VNDB"),
                                                }));
                                                return;
                                            }
                                            let patch = vndb::VndbSyncPatch {
                                                status: status.map(Some),
                                                vote: match rating {
                                                    Some(r) => vndb::VndbVoteUpdate::Set(r),
                                                    None => vndb::VndbVoteUpdate::Unchanged,
                                                },
                                            };
                                            let mut notif = notification;
                                            spawn(async move {
                                                match vndb::update_user_list_entry(&vndb_id, patch, &token).await {
                                                    Ok(()) => {
                                                        notif.set(Some(AppNotification {
                                                            level: NotificationLevel::Info,
                                                            message: format!("Synced \"{title}\" to VNDB"),
                                                        }));
                                                    }
                                                    Err(err) => {
                                                        notif.set(Some(AppNotification {
                                                            level: NotificationLevel::Error,
                                                            message: format!("Could not sync \"{title}\" to VNDB: {err}"),
                                                        }));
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
                                            maybe_auto_sync_vndb(
                                                vns,
                                                settings,
                                                &vndb_sync_tx_status,
                                                id,
                                                vndb::VndbSyncPatch {
                                                    status: Some(status),
                                                    vote: vndb::VndbVoteUpdate::Unchanged,
                                                },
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
                                            maybe_auto_sync_vndb(
                                                vns,
                                                settings,
                                                &vndb_sync_tx_rating,
                                                id,
                                                vndb::VndbSyncPatch {
                                                    status: None,
                                                    vote: match rating {
                                                        Some(r) => vndb::VndbVoteUpdate::Set(r),
                                                        None => vndb::VndbVoteUpdate::Clear,
                                                    },
                                                },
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
                            discord_app_name: settings.read().discord_app_name.clone(),
                            discord_status_text: settings.read().discord_status_text.clone(),
                            discord_show_active_route: settings.read().discord_show_active_route,
                            discord_custom_cover_url: settings.read().discord_custom_cover_url.clone(),
                            data_dir_text,
                            custom_background_path: settings.read().custom_background_path.clone(),
                            adapt_theme_to_wallpaper: settings.read().adapt_theme_to_wallpaper,
                            translucent_panels: settings.read().translucent_panels,
                            leproc_path: settings.read().leproc_path.clone(),
                            detected_leproc_path: detected_leproc_path.clone(),
                            blur_nsfw: settings.read().blur_nsfw,
                            vndb_api_token: settings.read().vndb_api_token.clone(),
                            vndb_auto_sync: settings.read().vndb_auto_sync,
                            vndb_syncable_count: vns
                                .read()
                                .iter()
                                .filter(|vn| {
                                    vn.vndb_id.is_some()
                                        && (vn.status.is_some() || vn.rating.is_some())
                                })
                                .count(),
                            vndb_sync_progress: *vndb_sync_progress.read(),
                            update_state: update_state.read().clone(),
                            cover_cache_stats: *cached_cover_stats.read(),

                            on_discord_rich_presence_change: move |enabled| {
                                settings.write().discord_rich_presence_enabled = enabled;
                                save_settings_or_log(&settings);
                            },

                            on_discord_app_name_change: move |app_name| {
                                settings.write().discord_app_name = app_name;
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

                            on_adapt_theme_change: move |enabled| {
                                settings.write().adapt_theme_to_wallpaper = enabled;
                                save_settings_or_log(&settings);
                            },

                            on_translucent_panels_change: move |enabled| {
                                settings.write().translucent_panels = enabled;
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

                            on_vndb_token_change: move |token: String| {
                                let trimmed = token.trim().to_string();
                                if settings.peek().vndb_api_token != trimmed {
                                    settings.write().vndb_api_token = trimmed;
                                    save_settings_or_log(&settings);
                                }
                            },

                            on_vndb_auto_sync_change: move |enabled| {
                                settings.write().vndb_auto_sync = enabled;
                                save_settings_or_log(&settings);
                            },

                            on_vndb_sync_all: move |token: String| {
                                if vndb_sync_progress.peek().is_some() {
                                    return;
                                }
                                let trimmed = token.trim().to_string();
                                if trimmed.is_empty() {
                                    notification.set(Some(AppNotification {
                                        level: NotificationLevel::Warning,
                                        message: "Enter a VNDB API token first".to_string(),
                                    }));
                                    return;
                                }
                                let jobs: Vec<(String, vndb::VndbSyncPatch)> = vns
                                    .peek()
                                    .iter()
                                    .filter_map(|vn| {
                                        let vndb_id = vn.vndb_id.as_ref()?.clone();
                                        if vn.status.is_none() && vn.rating.is_none() {
                                            return None;
                                        }
                                        Some((
                                            vndb_id,
                                            vndb::VndbSyncPatch {
                                                status: vn.status.map(Some),
                                                vote: match vn.rating {
                                                    Some(r) => vndb::VndbVoteUpdate::Set(r),
                                                    None => vndb::VndbVoteUpdate::Unchanged,
                                                },
                                            },
                                        ))
                                    })
                                    .collect();
                                if jobs.is_empty() {
                                    notification.set(Some(AppNotification {
                                        level: NotificationLevel::Info,
                                        message: "No VNDB-linked novels have a status or rating to sync".to_string(),
                                    }));
                                    return;
                                }
                                let total = jobs.len();
                                vndb_sync_progress.set(Some((0, total)));
                                let mut progress_sig = vndb_sync_progress;
                                let mut notif = notification;
                                spawn(async move {
                                    let mut synced = 0usize;
                                    let mut failed = 0usize;
                                    let mut rate_limited = false;
                                    let mut auth_error: Option<String> = None;
                                    let mut last_err = String::new();
                                    for (idx, (vndb_id, patch)) in jobs.into_iter().enumerate() {
                                        match vndb::update_user_list_entry(&vndb_id, patch, &trimmed).await {
                                            Ok(()) => {
                                                synced += 1;
                                            }
                                            Err(vndb::VndbSyncError::Unauthorized(msg)) => {
                                                auth_error = Some(msg);
                                                break;
                                            }
                                            Err(vndb::VndbSyncError::RateLimited) => {
                                                rate_limited = true;
                                                break;
                                            }
                                            Err(vndb::VndbSyncError::Message(msg)) => {
                                                failed += 1;
                                                last_err = msg;
                                            }
                                        }
                                        progress_sig.set(Some((idx + 1, total)));
                                        if idx + 1 < total {
                                            tokio::time::sleep(std::time::Duration::from_millis(160)).await;
                                        }
                                    }
                                    progress_sig.set(None);
                                    let total_noun = if total == 1 { "novel" } else { "novels" };
                                    if let Some(msg) = auth_error {
                                        notif.set(Some(AppNotification {
                                            level: NotificationLevel::Error,
                                            message: msg,
                                        }));
                                    } else if rate_limited {
                                        notif.set(Some(AppNotification {
                                            level: NotificationLevel::Warning,
                                            message: format!("Synced {synced} of {total} {total_noun} (VNDB rate limit reached)"),
                                        }));
                                    } else if failed > 0 {
                                        notif.set(Some(AppNotification {
                                            level: NotificationLevel::Warning,
                                            message: format!("Synced {synced} of {total} {total_noun} ({failed} failed: {last_err})"),
                                        }));
                                    } else {
                                        let noun = if synced == 1 { "novel" } else { "novels" };
                                        notif.set(Some(AppNotification {
                                            level: NotificationLevel::Info,
                                            message: format!("Synced {synced} {noun} to VNDB"),
                                        }));
                                    }
                                });
                            },

                            on_check_updates: move |_| {
                                if update_state.peek().is_busy() {
                                    return;
                                }
                                let previous = update_state.peek().clone();
                                update_state.set(UpdateState::Checking);
                                let mut state_sig = update_state;
                                let mut notif = notification;
                                spawn(async move {
                                    match system::check_latest_github_release_result().await {
                                        Ok(Some(tag)) => {
                                            state_sig.set(UpdateState::Available(tag));
                                        }
                                        Ok(None) => {
                                            state_sig.set(UpdateState::UpToDate);
                                        }
                                        Err(err) => {
                                            state_sig.set(previous);
                                            notif.set(Some(AppNotification {
                                                level: NotificationLevel::Error,
                                                message: format!("Could not check for updates: {err}"),
                                            }));
                                        }
                                    }
                                });
                            },

                            on_install_update: move |tag: String| {
                                start_release_install(tag, running_vn_ids, update_state, notification);
                            },

                            on_open_data_folder: move |_| {
                                match yakata_data_dir() {
                                    Ok(path) => {
                                        if let Err(error) = open_folder(&path) {
                                            eprintln!("Could not open data folder: {error}");
                                            notification.set(Some(AppNotification {
                                                level: NotificationLevel::Error,
                                                message: format!("Could not open data folder: {error}"),
                                            }));
                                        }
                                    }
                                    Err(error) => {
                                        eprintln!("Could not find data folder: {error}");
                                        notification.set(Some(AppNotification {
                                            level: NotificationLevel::Error,
                                            message: format!("Could not find data folder: {error}"),
                                        }));
                                    }
                                }
                            },

                            on_open_logs_folder: move |_| {
                                match launch_logs_dir() {
                                    Ok(path) => {
                                        if let Err(error) = open_folder(&path) {
                                            eprintln!("Could not open logs folder: {error}");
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
                                        eprintln!("Could not find logs folder: {error}");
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
                                        match storage::export_library_backup(
                                            &path,
                                            &vns.read(),
                                            &settings.read().collections,
                                        ) {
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
                                if !running_vn_ids.read().is_empty() {
                                    notification.set(Some(AppNotification {
                                        level: NotificationLevel::Warning,
                                        message: "Close running visual novels before importing a backup"
                                            .to_string(),
                                    }));
                                    return;
                                }
                                crate::views::spawn_file_dialog(
                                    || {
                                        rfd::AsyncFileDialog::new()
                                            .add_filter("JSON", &["json"])
                                            .pick_file()
                                    },
                                    move |path| {
                                        flush_save_jobs();
                                        match storage::import_library_backup(&path) {
                                            Ok((mut imported, imported_collections)) => {
                                                LIBRARY_SAVE_LOCKED.store(false, Ordering::SeqCst);
                                                let next_gen = *library_generation.peek() + 1;
                                                library_generation.set(next_gen);
                                                let (repair_jobs, covers_modified) =
                                                    repair_missing_cached_covers(&mut imported);
                                                for vn in &imported {
                                                    if let Some(ref cp) = vn.cover_path {
                                                        invalidate_cover_cache(cp);
                                                    }
                                                }
                                                let imported_ids: HashSet<u64> =
                                                    imported.iter().map(|vn| vn.id).collect();
                                                *vns.write() = imported;
                                                if covers_modified || !repair_jobs.is_empty() {
                                                    save_vns_or_log(
                                                        &vns,
                                                        "Could not update imported cover paths"
                                                            .to_string(),
                                                    );
                                                }
                                                if !repair_jobs.is_empty() {
                                                    spawn_cover_cache_jobs(
                                                        repair_jobs,
                                                        vns,
                                                        cache_stats_rev,
                                                    );
                                                }
                                                let mut settings_dirty = false;
                                                {
                                                    let mut s = settings.write();
                                                    let prev_order_len = s.custom_order.len();
                                                    s.custom_order
                                                        .retain(|id| imported_ids.contains(id));
                                                    if s.custom_order.len() != prev_order_len {
                                                        settings_dirty = true;
                                                    }
                                                    if let Some(cols) = imported_collections {
                                                        for old_col in &s.collections {
                                                            if let Some(ref cp) = old_col.cover_path {
                                                                invalidate_cover_cache(cp);
                                                            }
                                                        }
                                                        for new_col in &cols {
                                                            if let Some(ref cp) = new_col.cover_path {
                                                                invalidate_cover_cache(cp);
                                                            }
                                                        }
                                                        s.collections = cols;
                                                        settings_dirty = true;
                                                    } else {
                                                        for col in &mut s.collections {
                                                            let before = col.vn_ids.len();
                                                            col.vn_ids.retain(|id| imported_ids.contains(id));
                                                            if col.vn_ids.len() != before {
                                                                settings_dirty = true;
                                                            }
                                                        }
                                                    }
                                                }
                                                let mut shelf_sig = active_shelf;
                                                let active_col = match *shelf_sig.peek() {
                                                    LibraryFilterMode::Collection(cid) => Some(cid),
                                                    _ => None,
                                                };
                                                if let Some(cid) = active_col
                                                    && !settings.read().collections.iter().any(|c| c.id == cid)
                                                {
                                                    shelf_sig.set(LibraryFilterMode::All);
                                                }
                                                if settings_dirty {
                                                    save_settings_or_log(&settings);
                                                }
                                                selected_tag_filter.set(None);
                                                selected_vn_id.set(None);
                                                reset_library_scroll();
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
                                let s = settings.read();
                                let active_paths = collect_active_cover_paths(
                                    &vns.read(),
                                    s.custom_background_path.as_deref(),
                                    &s.collections,
                                );
                                drop(s);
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
                        let focus_target = add_button_node
                            .read()
                            .clone()
                            .or_else(|| empty_add_button_node.read().clone());
                        if let Some(node) = focus_target {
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
                            saved_vndb_token: settings.read().vndb_api_token.clone(),
                            existing_titles: vns.read().iter().map(|vn| vn.title.clone()).collect(),
                            existing_vndb_ids: vns.read().iter().filter_map(|vn| vn.vndb_id.clone()).collect(),
                            existing_executables: vns.read().iter().filter_map(|vn| vn.executable_path.clone()).collect(),
                            initial_tab: *add_initial_tab.read(),
                            initial_drop: pending_add_drop.read().clone(),
                            on_close: move |_| {
                                show_add_form.set(false);
                                pending_add_drop.set(None);
                                let focus_target = add_button_node
                                    .read()
                                    .clone()
                                    .or_else(|| empty_add_button_node.read().clone());
                                if let Some(node) = focus_target {
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                }
                            },
                            on_add: move |items: Vec<NewVN>| {
                                let total_requested = items.len();
                                let mut next_id = vns
                                    .read()
                                    .iter()
                                    .map(|vn| vn.id)
                                    .max()
                                    .unwrap_or(0)
                                    .checked_add(1)
                                    .unwrap_or(1);

                                let mut added_entries: Vec<VisualNovel> = Vec::new();
                                let mut added_ids: Vec<u64> = Vec::new();
                                let mut cover_jobs: Vec<(u64, String)> = Vec::new();
                                let mut skipped = 0usize;

                                {
                                    let existing = vns.read();
                                    for item in items {
                                        let dup_existing = existing.iter().any(|vn| {
                                            vn.title.trim().eq_ignore_ascii_case(item.title.trim())
                                                || item.vndb_id.as_ref().is_some_and(|id| {
                                                    vn.vndb_id
                                                        .as_deref()
                                                        .is_some_and(|cur| cur.eq_ignore_ascii_case(id))
                                                })
                                        });
                                        let dup_batch = added_entries.iter().any(|vn| {
                                            vn.title.trim().eq_ignore_ascii_case(item.title.trim())
                                                || item.vndb_id.as_ref().is_some_and(|id| {
                                                    vn.vndb_id
                                                        .as_deref()
                                                        .is_some_and(|cur| cur.eq_ignore_ascii_case(id))
                                                })
                                        });
                                        if dup_existing || dup_batch {
                                            skipped += 1;
                                            continue;
                                        }

                                        let id = next_id;
                                        next_id = next_id.saturating_add(1);
                                        if item.cover_path.is_none()
                                            && let Some(ref cover_url) = item.cover_url
                                        {
                                            cover_jobs.push((id, cover_url.clone()));
                                        }
                                        added_ids.push(id);
                                        added_entries.push(VisualNovel {
                                            id,
                                            title: item.title,
                                            cover_url: item.cover_url,
                                            description: item.description,
                                            is_favourite: false,
                                            tags: item.tags,
                                            cover_path: item.cover_path,
                                            executable_path: item.executable_path,
                                            launch_mode: item.launch_mode,
                                            steam_app_id: item.steam_app_id,
                                            wine_binary: None,
                                            wine_prefix: None,
                                            wine_locale: None,
                                            launch_arguments: String::new(),
                                            launch_environment: String::new(),
                                            proton_path: None,
                                            umu_game_id: default_umu_game_id(),
                                            notes: item.notes,
                                            routes: Vec::new(),
                                            active_route: None,
                                            play_sessions: Vec::new(),
                                            status: item.status,
                                            rating: item.rating,
                                            vndb_id: item.vndb_id,
                                            released: item.released,
                                            developer: item.developer,
                                            vndb_length_minutes: item.vndb_length_minutes,
                                            game_folder: None,
                                            run_with_locale_emulator: item.run_with_locale_emulator,
                                            is_nsfw: item.is_nsfw,
                                        });
                                    }
                                }

                                if added_entries.is_empty() {
                                    if skipped > 0 {
                                        notification.set(Some(AppNotification {
                                            level: NotificationLevel::Warning,
                                            message: if total_requested == 1 {
                                                "This visual novel is already in your library".to_string()
                                            } else {
                                                "All selected entries are already in your library".to_string()
                                            },
                                        }));
                                    }
                                    return;
                                }

                                let added_count = added_entries.len();
                                vns.write().extend(added_entries);

                                if settings.read().library_sort_mode == LibrarySortMode::Custom
                                    || !settings.read().custom_order.is_empty()
                                {
                                    let mut settings_guard = settings.write();
                                    for (pos, new_id) in added_ids.into_iter().enumerate() {
                                        settings_guard.custom_order.insert(pos, new_id);
                                    }
                                    drop(settings_guard);
                                    save_settings_or_log(&settings);
                                }

                                spawn_cover_cache_jobs(cover_jobs, vns, cache_stats_rev);

                                save_vns_or_log(&vns, "Could not save library".to_string());

                                if total_requested > 1 || skipped > 0 {
                                    let msg = if skipped > 0 {
                                        format!("Imported {added_count} ({skipped} skipped)")
                                    } else {
                                        format!("Imported {added_count} visual novels")
                                    };
                                    notification.set(Some(AppNotification {
                                        level: NotificationLevel::Info,
                                        message: msg,
                                    }));
                                }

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

            if let Some((editing_col, preselected_vns)) = collection_modal_state.read().clone() {
                {
                    let mut all_novels_list: Vec<(u64, String)> = vns
                        .read()
                        .iter()
                        .map(|vn| (vn.id, vn.title.clone()))
                        .collect();
                    all_novels_list.sort_by_key(|(_, title)| title.to_lowercase());
                    rsx! {
                        CollectionModal {
                            editing: editing_col,
                            initial_vn_ids: preselected_vns,
                            all_novels: all_novels_list,
                            on_save: move |payload: CollectionSavePayload| {
                                let mut saved_id = None;
                                let mut old_cover_to_invalidate: Option<String> = None;
                                let new_cover = payload
                                    .cover_path
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|p| !p.is_empty() && !is_flatpak_document_portal_path(p))
                                    .map(str::to_string);
                                {
                                    let mut guard = settings.write();
                                    if let Some(target_id) = payload.id {
                                        if let Some(col) = guard.collections.iter_mut().find(|c| c.id == target_id) {
                                            old_cover_to_invalidate = col.cover_path.clone();
                                            col.name = payload.name.clone();
                                            col.collapse_in_all = payload.collapse_in_all;
                                            col.cover_path = new_cover.clone();
                                            col.vn_ids = payload.vn_ids.clone();
                                            saved_id = Some(target_id);
                                        }
                                    } else {
                                        let next_id = guard
                                            .collections
                                            .iter()
                                            .map(|c| c.id)
                                            .max()
                                            .unwrap_or(0)
                                            .saturating_add(1);
                                        guard.collections.push(Collection {
                                            id: next_id,
                                            name: payload.name.clone(),
                                            collapse_in_all: payload.collapse_in_all,
                                            cover_path: new_cover.clone(),
                                            vn_ids: payload.vn_ids.clone(),
                                        });
                                        saved_id = Some(next_id);
                                    }
                                }
                                if let Some(ref old_cp) = old_cover_to_invalidate {
                                    invalidate_cover_cache(old_cp);
                                }
                                if let Some(ref new_cp) = new_cover {
                                    invalidate_cover_cache(new_cp);
                                }
                                let next_rev = *cache_stats_rev.peek() + 1;
                                cache_stats_rev.set(next_rev);
                                save_settings_or_log(&settings);
                                collection_modal_state.set(None);
                                collections_expanded.set(true);
                                if payload.id.is_none() && let Some(new_id) = saved_id {
                                    notification.set(Some(AppNotification {
                                        level: NotificationLevel::Info,
                                        message: format!("Created collection \"{}\"", payload.name),
                                    }));
                                    if !payload.collapse_in_all {
                                        apply_shelf_selection(
                                            LibraryFilterMode::Collection(new_id),
                                            current_view,
                                            active_shelf,
                                            settings,
                                        );
                                    }
                                }
                            },
                            on_delete: move |col_id: u64| {
                                collection_modal_state.set(None);
                                delete_collection_by_id(
                                    col_id,
                                    settings,
                                    active_shelf,
                                    current_view,
                                    notification,
                                    cache_stats_rev,
                                );
                            },
                            on_close: move |_| {
                                collection_modal_state.set(None);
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
                        "data-tooltip": "Dismiss notification",
                        "data-tooltip-align": "right",
                        "data-tooltip-pos": "top",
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

fn shelf_title(shelf: &LibraryFilterMode, collections: &[Collection]) -> String {
    match shelf {
        LibraryFilterMode::All => "Library".to_string(),
        LibraryFilterMode::Favourites => "Favourites".to_string(),
        LibraryFilterMode::Status(status) => status.as_str().to_string(),
        LibraryFilterMode::Collection(col_id) => collections
            .iter()
            .find(|c| c.id == *col_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Collection".to_string()),
    }
}

fn matches_library_filters(
    vn: &VisualNovel,
    search_lower: &str,
    shelf: &LibraryFilterMode,
    tag_filter: Option<&str>,
    collections: &[Collection],
) -> bool {
    let matches_search =
        search_lower.is_empty() || vn.title.to_lowercase().contains(search_lower);

    let matches_shelf = match shelf {
        LibraryFilterMode::All => true,
        LibraryFilterMode::Favourites => vn.is_favourite,
        LibraryFilterMode::Status(status) => vn.status == Some(*status),
        LibraryFilterMode::Collection(col_id) => collections
            .iter()
            .find(|c| c.id == *col_id)
            .is_some_and(|c| c.vn_ids.contains(&vn.id)),
    };

    let matches_tag = match tag_filter {
        Some(tag) => vn.tags.iter().any(|vn_tag| vn_tag.eq_ignore_ascii_case(tag)),
        None => true,
    };

    matches_search && matches_shelf && matches_tag
}

fn make_library_card_item(vn: &VisualNovel, collections: &[Collection]) -> LibraryCardItem {
    let playtime_secs = total_playtime_seconds(vn);
    let playtime_text = if playtime_secs > 0 {
        views::detail::format_playtime(playtime_secs)
    } else {
        String::new()
    };
    LibraryCardItem {
        id: vn.id,
        title: vn.title.clone(),
        cover_url: vn.cover_url.clone(),
        cover_path: vn.cover_path.clone(),
        is_favourite: vn.is_favourite,
        rating: vn.rating,
        effective_nsfw: vn.effective_nsfw(),
        is_completed: vn.status == Some(NovelStatus::Completed),
        can_launch: if vn.launch_mode == LaunchMode::Steam {
            vn.steam_app_id.is_some()
        } else {
            vn.executable_path.is_some()
        },
        has_folder: vn
            .game_folder
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || vn
                .executable_path
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || (vn.launch_mode == LaunchMode::Steam && vn.steam_app_id.is_some()),
        status_label: vn.status.map(|s| s.as_str()),
        released_year: views::detail::extract_release_year(vn.released.as_deref())
            .map(str::to_string),
        developer: vn
            .developer
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        avg_length: vn
            .vndb_length_minutes
            .filter(|&mins| mins > 0)
            .map(views::detail::format_approx_length),
        playtime_text,
        collection_ids: collections
            .iter()
            .filter(|c| c.vn_ids.contains(&vn.id))
            .map(|c| c.id)
            .collect(),
    }
}

fn build_library_entries(
    matched: &[&VisualNovel],
    collections: &[Collection],
    collapse_collections: bool,
) -> Vec<LibraryEntry> {
    let matched_ids: HashSet<u64> = if collapse_collections && !collections.is_empty() {
        matched.iter().map(|vn| vn.id).collect()
    } else {
        HashSet::new()
    };
    let collapsing: Vec<&Collection> = if collapse_collections {
        collections
            .iter()
            .filter(|c| c.collapse_in_all && c.vn_ids.iter().any(|id| matched_ids.contains(id)))
            .collect()
    } else {
        Vec::new()
    };
    if collapsing.is_empty() {
        return matched
            .iter()
            .map(|vn| LibraryEntry::Novel(make_library_card_item(vn, collections)))
            .collect();
    }

    let mut emitted_cols = HashSet::<u64>::new();
    let mut entries = Vec::with_capacity(matched.len());

    for &vn in matched {
        let mut matched_any_col = false;
        for col in collapsing.iter().filter(|c| c.vn_ids.contains(&vn.id)) {
            matched_any_col = true;
            if emitted_cols.insert(col.id) {
                let members: Vec<&VisualNovel> = matched
                    .iter()
                    .copied()
                    .filter(|m| col.vn_ids.contains(&m.id))
                    .collect();
                let custom_cover = col
                    .cover_path
                    .as_ref()
                    .filter(|p| std::path::Path::new(p.as_str()).is_file());
                let (cover_path, cover_url, effective_nsfw) = if let Some(cp) = custom_cover {
                    (Some(cp.clone()), None, false)
                } else if let Some(first) = members.first() {
                    (
                        first.cover_path.clone(),
                        first.cover_url.clone(),
                        first.effective_nsfw(),
                    )
                } else {
                    (None, None, false)
                };
                entries.push(LibraryEntry::Collection(CollectionCardItem {
                    id: col.id,
                    name: col.name.clone(),
                    count: members.len(),
                    cover_url,
                    cover_path,
                    effective_nsfw,
                }));
            }
        }
        if !matched_any_col {
            entries.push(LibraryEntry::Novel(make_library_card_item(vn, collections)));
        }
    }

    entries
}

fn toggle_vn_in_collection(mut settings: Signal<AppSettings>, col_id: u64, vn_id: u64) {
    let mut changed = false;
    {
        let mut guard = settings.write();
        if let Some(col) = guard.collections.iter_mut().find(|c| c.id == col_id) {
            if let Some(pos) = col.vn_ids.iter().position(|&id| id == vn_id) {
                col.vn_ids.remove(pos);
            } else {
                col.vn_ids.push(vn_id);
            }
            changed = true;
        }
    }
    if changed {
        save_settings_or_log(&settings);
    }
}

fn delete_vn_by_id(
    id: u64,
    mut vns: Signal<Vec<VisualNovel>>,
    mut settings: Signal<AppSettings>,
    mut selected_vn_id: Signal<Option<u64>>,
    mut cache_stats_rev: Signal<u64>,
) {
    let deleted_cover = vns
        .read()
        .iter()
        .find(|vn| vn.id == id)
        .and_then(|vn| vn.cover_path.clone());
    vns.write().retain(|vn| vn.id != id);
    if let Some(ref path_str) = deleted_cover {
        invalidate_cover_cache(path_str);
        if let Ok(cache_dir) = covers::cover_cache_dir()
            && let (Ok(file_canon), Ok(cache_canon)) = (
                std::path::Path::new(path_str).canonicalize(),
                cache_dir.canonicalize(),
            )
            && file_canon.starts_with(&cache_canon)
        {
            let s = settings.read();
            let still_referenced = vns.read().iter().any(|vn| {
                vn.cover_path
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).canonicalize().ok())
                    == Some(file_canon.clone())
            }) || s
                .custom_background_path
                .as_deref()
                .and_then(|p| std::path::Path::new(p).canonicalize().ok())
                == Some(file_canon.clone())
                || s.collections.iter().any(|col| {
                    col.cover_path
                        .as_deref()
                        .and_then(|p| std::path::Path::new(p).canonicalize().ok())
                        == Some(file_canon.clone())
                });
            drop(s);
            if !still_referenced {
                let _ = std::fs::remove_file(&file_canon);
            }
        }
    }
    let mut settings_changed = false;
    {
        let mut s = settings.write();
        if s.custom_order.contains(&id) {
            s.custom_order.retain(|&item_id| item_id != id);
            settings_changed = true;
        }
        for col in &mut s.collections {
            let before = col.vn_ids.len();
            col.vn_ids.retain(|&item_id| item_id != id);
            if col.vn_ids.len() != before {
                settings_changed = true;
            }
        }
    }
    if settings_changed {
        save_settings_or_log(&settings);
    }

    if *selected_vn_id.peek() == Some(id) {
        selected_vn_id.set(None);
    }

    let next_rev = *cache_stats_rev.peek() + 1;
    cache_stats_rev.set(next_rev);
    save_vns_or_log(&vns, "Could not delete novel".to_string());
}

fn delete_collection_by_id(
    col_id: u64,
    mut settings: Signal<AppSettings>,
    active_shelf: Signal<LibraryFilterMode>,
    current_view: Signal<AppView>,
    mut notification: Signal<Option<AppNotification>>,
    mut cache_stats_rev: Signal<u64>,
) {
    let removed = settings
        .read()
        .collections
        .iter()
        .find(|c| c.id == col_id)
        .map(|c| (c.name.clone(), c.cover_path.clone()));
    settings.write().collections.retain(|c| c.id != col_id);
    if let Some((_, Some(ref cp))) = removed {
        invalidate_cover_cache(cp);
    }
    let next_rev = *cache_stats_rev.peek() + 1;
    cache_stats_rev.set(next_rev);
    if *active_shelf.read() == LibraryFilterMode::Collection(col_id) {
        apply_shelf_selection(LibraryFilterMode::All, current_view, active_shelf, settings);
    }
    save_settings_or_log(&settings);
    if let Some((name, _)) = removed {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Info,
            message: format!("Deleted collection \"{name}\""),
        }));
    }
}

fn reset_library_scroll() {
    let _ = document::eval(
        "document.querySelector('.library-section')?.scrollTo(0, 0); window.__yakataRefreshGridWindow?.();",
    );
}

fn apply_shelf_selection(
    shelf: LibraryFilterMode,
    mut current_view: Signal<AppView>,
    mut active_shelf: Signal<LibraryFilterMode>,
    mut settings: Signal<AppSettings>,
) {
    current_view.set(AppView::Library);
    active_shelf.set(shelf.clone());
    let persisted_changed = {
        let mut s = settings.write();
        let (next_fav, next_status) = match &shelf {
            LibraryFilterMode::All | LibraryFilterMode::Collection(_) => (false, None),
            LibraryFilterMode::Favourites => (true, None),
            LibraryFilterMode::Status(status) => (false, Some(*status)),
        };
        let changed = s.filter_favourites_only != next_fav || s.filter_status != next_status;
        s.filter_favourites_only = next_fav;
        s.filter_status = next_status;
        s.library_filter_mode = shelf;
        changed
    };
    if persisted_changed {
        save_settings_or_log(&settings);
    }
    reset_library_scroll();
}

fn collect_active_cover_paths(
    vns: &[VisualNovel],
    custom_bg: Option<&str>,
    collections: &[Collection],
) -> Vec<String> {
    let mut paths: Vec<String> = Vec::with_capacity(vns.len() + collections.len() + 1);
    for vn in vns {
        if let Some(ref cp) = vn.cover_path {
            paths.push(cp.clone());
        } else if let Some(ref url) = vn.cover_url
            && let Some(cached) = find_cached_cover_for_url(url)
        {
            paths.push(cached.to_string_lossy().to_string());
        }
    }
    for col in collections {
        if let Some(ref cp) = col.cover_path {
            paths.push(cp.clone());
        }
    }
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
    launch_generation: u64,
    vns: Signal<Vec<VisualNovel>>,
    settings: Signal<AppSettings>,
    mut running_vn_ids: Signal<HashSet<u64>>,
    mut notification: Signal<Option<AppNotification>>,
    session_tx: &tokio::sync::mpsc::UnboundedSender<(u64, u64, Option<PlaySession>)>,
) {
    if running_vn_ids.read().contains(&id) {
        return;
    }
    let vn = vns.read().iter().find(|vn| vn.id == id).cloned();

    let Some(vn) = vn else {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Error,
            message: "Novel not found".to_string(),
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
            message: "Could not launch: UMU Launcher not found. Install umu-launcher to run games with Proton.".to_string(),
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
                message: format!("Could not launch: {error}"),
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
                    && log_path.is_file()
                    && let Err(error) = update_latest_launch_log(&log_path)
                {
                    eprintln!("Could not update latest launch log: {error}");
                }
                let recorded_session = match wait_result {
                    Ok(duration_seconds) => {
                        if duration_seconds >= 10 {
                            eprintln!(
                                "VN {vn_id} closed after {duration_seconds} seconds.",
                            );
                            Some(PlaySession {
                                vn_id,
                                started_at: started_at.clone(),
                                duration_seconds,
                                notes: None,
                            })
                        } else {
                            eprintln!(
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
                let _ = thread_session_tx.send((launch_generation, vn_id, recorded_session));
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
                message: format!("Could not launch: {error}"),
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

struct VndbAutoSyncJob {
    title: String,
    vndb_id: String,
    patch: vndb::VndbSyncPatch,
    token: String,
}

fn maybe_auto_sync_vndb(
    vns: Signal<Vec<VisualNovel>>,
    settings: Signal<AppSettings>,
    tx: &tokio::sync::mpsc::UnboundedSender<VndbAutoSyncJob>,
    id: u64,
    patch: vndb::VndbSyncPatch,
) {
    let (auto_sync, token) = {
        let s = settings.peek();
        (s.vndb_auto_sync, s.vndb_api_token.trim().to_string())
    };
    if !auto_sync || token.is_empty() {
        return;
    }
    let target = vns
        .peek()
        .iter()
        .find(|vn| vn.id == id)
        .and_then(|vn| vn.vndb_id.as_ref().map(|vid| (vn.title.clone(), vid.clone())));
    let Some((title, vndb_id)) = target else {
        return;
    };
    let _ = tx.send(VndbAutoSyncJob {
        title,
        vndb_id,
        patch,
        token,
    });
}

fn start_release_install(
    tag: String,
    running_vn_ids: Signal<HashSet<u64>>,
    mut update_state: Signal<UpdateState>,
    mut notification: Signal<Option<AppNotification>>,
) {
    if !running_vn_ids.read().is_empty() {
        notification.set(Some(AppNotification {
            level: NotificationLevel::Warning,
            message: "Close running visual novels before updating Yakata".to_string(),
        }));
        return;
    }
    if update_state.peek().is_busy() {
        return;
    }
    update_state.set(UpdateState::Downloading {
        tag: tag.clone(),
        percent: None,
    });
    spawn(async move {
        let mut progress_state = update_state;
        let tag_for_progress = tag.clone();
        match updater::download_and_verify_release(&tag, move |percent| {
            progress_state.set(UpdateState::Downloading {
                tag: tag_for_progress.clone(),
                percent,
            });
        })
        .await
        {
            Ok(verified) => {
                if !running_vn_ids.read().is_empty() {
                    if let Some(dir) = verified.file_path.parent() {
                        let _ = std::fs::remove_dir_all(dir);
                    }
                    update_state.set(UpdateState::Available(tag));
                    notification.set(Some(AppNotification {
                        level: NotificationLevel::Warning,
                        message: "Close running visual novels before updating Yakata".to_string(),
                    }));
                    return;
                }
                update_state.set(UpdateState::Installing(tag.clone()));
                flush_save_jobs();
                match updater::launch_verified_update(&verified) {
                    Ok(()) => {
                        std::process::exit(0);
                    }
                    Err(err) => {
                        if let Some(dir) = verified.file_path.parent() {
                            let _ = std::fs::remove_dir_all(dir);
                        }
                        update_state.set(UpdateState::Available(tag));
                        notification.set(Some(AppNotification {
                            level: NotificationLevel::Error,
                            message: err,
                        }));
                    }
                }
            }
            Err(err) => {
                update_state.set(UpdateState::Available(tag));
                notification.set(Some(AppNotification {
                    level: NotificationLevel::Error,
                    message: format!("Update failed: {err}"),
                }));
            }
        }
    });
}

fn save_vns_or_log(vns: &Signal<Vec<VisualNovel>>, error_message: String) {
    if LIBRARY_SAVE_LOCKED.load(Ordering::SeqCst) {
        eprintln!("Skipping library save while initial load error is active");
        return;
    }
    if let Some(tx) = try_consume_context::<std::sync::mpsc::Sender<SaveJob>>()
        .or_else(|| SAVE_JOB_TX.get().cloned())
    {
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
    if let Some(tx) = try_consume_context::<std::sync::mpsc::Sender<SaveJob>>()
        .or_else(|| SAVE_JOB_TX.get().cloned())
    {
        let _ = tx.send(SaveJob::Settings(settings.read().clone()));
    } else if let Err(error) = save_settings(settings.read().clone()) {
        eprintln!("Could not save settings: {error}");
    }
}

fn latest_played_at(vn: &VisualNovel) -> String {
    vn.play_sessions
        .iter()
        .map(|session| session.started_at.as_str())
        .max()
        .unwrap_or_default()
        .to_string()
}

fn total_playtime_seconds(vn: &VisualNovel) -> u64 {
    vn.play_sessions
        .iter()
        .map(|session| session.duration_seconds)
        .sum()
}

fn repair_missing_cached_covers(vns: &mut [VisualNovel]) -> (Vec<(u64, String)>, bool) {
    let mut jobs = Vec::new();
    let mut modified = false;
    for vn in vns.iter_mut() {
        if vn
            .cover_path
            .as_deref()
            .is_some_and(|path| !std::path::Path::new(path).is_file())
        {
            vn.cover_path = None;
            modified = true;
        }
        if vn.cover_path.is_none()
            && let Some(ref url) = vn.cover_url
            && !url.trim().is_empty()
        {
            if let Some(existing) = find_cached_cover_for_url(url) {
                vn.cover_path = Some(existing.to_string_lossy().to_string());
                modified = true;
            } else {
                jobs.push((vn.id, url.clone()));
            }
        }
    }
    (jobs, modified)
}

fn spawn_cover_cache_jobs(
    cover_jobs: Vec<(u64, String)>,
    mut vns_for_cover: Signal<Vec<VisualNovel>>,
    mut cache_stats_rev: Signal<u64>,
) {
    if cover_jobs.is_empty() {
        return;
    }
    let job_count = cover_jobs.len();
    let queue = Arc::new(tokio::sync::Mutex::new(VecDeque::from(cover_jobs)));
    let (done_tx, mut done_rx) =
        tokio::sync::mpsc::unbounded_channel::<Option<(u64, String, String)>>();
    let worker_count = job_count.clamp(1, 6);
    for _ in 0..worker_count {
        let queue = Arc::clone(&queue);
        let tx = done_tx.clone();
        tokio::spawn(async move {
            loop {
                let next = { queue.lock().await.pop_front() };
                let Some((target_id, expected_url)) = next else {
                    break;
                };
                match cache_cover_image(expected_url.clone(), false).await {
                    Ok(cover_path) => {
                        invalidate_cover_cache(&cover_path);
                        let _ = tx.send(Some((target_id, expected_url, cover_path)));
                    }
                    Err(error) => {
                        eprintln!("Could not cache cover image: {error}");
                        let _ = tx.send(None);
                    }
                }
            }
        });
    }
    drop(done_tx);
    spawn(async move {
        let mut pending_updates = Vec::new();
        while let Some(item) = done_rx.recv().await {
            if let Some(update) = item {
                pending_updates.push(update);
            }
            if pending_updates.len() >= 15 {
                let batch = std::mem::take(&mut pending_updates);
                apply_cached_cover_batch(&mut vns_for_cover, &mut cache_stats_rev, batch);
            }
        }
        if !pending_updates.is_empty() {
            apply_cached_cover_batch(&mut vns_for_cover, &mut cache_stats_rev, pending_updates);
        }
    });
}

fn apply_cached_cover_batch(
    vns: &mut Signal<Vec<VisualNovel>>,
    cache_stats_rev: &mut Signal<u64>,
    batch: Vec<(u64, String, String)>,
) {
    let mut updates: HashMap<u64, (String, String)> = HashMap::with_capacity(batch.len());
    for (id, expected_url, cover_path) in batch {
        updates.insert(id, (expected_url, cover_path));
    }
    let mut any_updated = false;
    {
        let mut guard = vns.write();
        for vn in guard.iter_mut() {
            if let Some((expected_url, cover_path)) = updates.get(&vn.id)
                && vn.cover_url.as_deref() == Some(expected_url.as_str())
                && vn.cover_path.is_none()
            {
                vn.cover_path = Some(cover_path.clone());
                any_updated = true;
            }
        }
    }
    if any_updated {
        save_vns_or_log(vns, "Could not save cached cover paths".to_string());
    }
    let next_rev = *cache_stats_rev.peek() + 1;
    cache_stats_rev.set(next_rev);
}

fn sort_vns_slice<T: Borrow<VisualNovel>>(
    vns: &mut [T],
    mode: &LibrarySortMode,
    descending: bool,
    custom_order: &[u64],
) {
    match mode {
        LibrarySortMode::Added => {
            if descending {
                vns.sort_by_key(|a| std::cmp::Reverse(a.borrow().id));
            } else {
                vns.sort_by_key(|a| a.borrow().id);
            }
        }
        LibrarySortMode::RatingDesc => {
            if descending {
                vns.sort_by_key(|a| std::cmp::Reverse(a.borrow().rating.unwrap_or(0)));
            } else {
                vns.sort_by_key(|a| a.borrow().rating.unwrap_or(0));
            }
        }
        LibrarySortMode::TitleAsc | LibrarySortMode::TitleDesc => {
            if descending {
                vns.sort_by_cached_key(|a| std::cmp::Reverse(a.borrow().title.to_lowercase()));
            } else {
                vns.sort_by_cached_key(|a| a.borrow().title.to_lowercase());
            }
        }
        LibrarySortMode::LastPlayed => {
            if descending {
                vns.sort_by_cached_key(|a| std::cmp::Reverse(latest_played_at(a.borrow())));
            } else {
                vns.sort_by_cached_key(|a| latest_played_at(a.borrow()));
            }
        }
        LibrarySortMode::MostPlaytime => {
            if descending {
                vns.sort_by_cached_key(|a| std::cmp::Reverse(total_playtime_seconds(a.borrow())));
            } else {
                vns.sort_by_cached_key(|a| total_playtime_seconds(a.borrow()));
            }
        }
        LibrarySortMode::Custom => {
            let order_map: HashMap<u64, usize> = custom_order
                .iter()
                .enumerate()
                .map(|(idx, &id)| (id, idx))
                .collect();
            vns.sort_by(|a, b| {
                let a = a.borrow();
                let b = b.borrow();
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
            &[],
        ));
        assert!(!matches_library_filters(
            &vn,
            "hibi",
            &LibraryFilterMode::Status(NovelStatus::Completed),
            None,
            &[],
        ));
        assert!(matches_library_filters(
            &vn,
            "",
            &LibraryFilterMode::Favourites,
            Some("Drama"),
            &[],
        ));
    }

    #[test]
    fn test_build_library_entries_collapses_grouped_collections_without_duplicates() {
        let a = VisualNovel { id: 1, title: "Higurashi Ch.1".to_string(), ..Default::default() };
        let b = VisualNovel { id: 2, title: "Higurashi Ch.2".to_string(), ..Default::default() };
        let c = VisualNovel { id: 3, title: "Fata Morgana".to_string(), ..Default::default() };
        let cols = vec![
            Collection {
                id: 10,
                name: "Higurashi".to_string(),
                collapse_in_all: true,
                cover_path: None,
                vn_ids: vec![1, 2],
            },
            Collection {
                id: 11,
                name: "Favorites 2026".to_string(),
                collapse_in_all: false,
                cover_path: None,
                vn_ids: vec![1, 3],
            },
        ];
        let matched = vec![&a, &b, &c];

        let collapsed = build_library_entries(&matched, &cols, true);
        assert_eq!(collapsed.len(), 2);
        assert!(matches!(collapsed[0], LibraryEntry::Collection(ref col) if col.id == 10 && col.count == 2));
        assert!(matches!(collapsed[1], LibraryEntry::Novel(ref vn) if vn.id == 3));

        // When filtering/searching, individual novels stay visible.
        let uncollapsed = build_library_entries(&matched, &cols, false);
        assert_eq!(uncollapsed.len(), 3);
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

    #[test]
    fn test_repair_missing_cached_covers_clears_stale_path_and_queues_redownload() {
        let mut vns = vec![
            VisualNovel {
                id: 10,
                title: "Missing local cover".to_string(),
                cover_path: Some(r"C:\nonexistent_yakata_cover_dir\10.jpg".to_string()),
                cover_url: Some("https://t.vndb.org/cv/10/10.jpg".to_string()),
                ..Default::default()
            },
            VisualNovel {
                id: 11,
                title: "No remote url".to_string(),
                cover_path: Some(r"C:\nonexistent_yakata_cover_dir\11.jpg".to_string()),
                cover_url: None,
                ..Default::default()
            },
        ];
        let (jobs, modified) = repair_missing_cached_covers(&mut vns);
        assert!(modified);
        assert!(vns[0].cover_path.is_none());
        assert!(vns[1].cover_path.is_none());
        assert_eq!(
            jobs,
            vec![(10, "https://t.vndb.org/cv/10/10.jpg".to_string())]
        );
    }
}
