use crate::models::{LaunchMode, NovelStatus};
use crate::views::dropdown::{Dropdown, DropdownOption};
use crate::views::icons::{
    CloseIcon, CrystalRatingPicker, PlusIcon, ScoreCrystalBadgeIcon, SortArrowIcon,
};
use crate::views::{
    DroppedFileKind, PendingAddPayload, classify_dropped_paths, extract_dropped_paths,
    find_primary_executable_in_folder, launch_mode_options, local_path_to_data_url,
};
use crate::vndb::{
    VndbSearchResult, VndbSortOrder, format_vndb_developers, is_vndb_result_nsfw, search_vns,
};
use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct NewVN {
    pub title: String,
    pub cover_url: Option<String>,
    pub cover_path: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub vndb_id: Option<String>,
    pub released: Option<String>,
    pub developer: Option<String>,
    pub vndb_length_minutes: Option<u32>,
    pub status: Option<NovelStatus>,
    pub rating: Option<u8>,
    pub is_nsfw: bool,
    pub executable_path: Option<String>,
    pub run_with_locale_emulator: bool,
    pub launch_mode: LaunchMode,
    pub steam_app_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddTab {
    Single,
    Folder,
    VndbList,
}

impl AddTab {
    fn next(self) -> Self {
        match self {
            Self::Single => Self::Folder,
            Self::Folder => Self::VndbList,
            Self::VndbList => Self::Single,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Single => Self::VndbList,
            Self::Folder => Self::Single,
            Self::VndbList => Self::Folder,
        }
    }
}

#[component]
pub fn AddVnForm(
    blur_nsfw: bool,
    existing_titles: Vec<String>,
    existing_vndb_ids: Vec<String>,
    initial_drop: Option<PendingAddPayload>,
    on_add: EventHandler<NewVN>,
    on_close: EventHandler<()>,
) -> Element {
    let mut active_tab = use_signal(|| AddTab::Single);
    let mut is_drop_active = use_signal(|| false);

    let mut title = use_signal(String::new);
    let mut description = use_signal(String::new);
    let mut cover_path = use_signal(|| None::<String>);
    let mut cover_url = use_signal(|| None::<String>);
    let description_text = description.read().clone();
    let cover_path_text = cover_path.read().clone();
    let mut tags_text = use_signal(String::new);
    let current_tags_text = tags_text.read().clone();
    let mut selected_status = use_signal(|| Some(NovelStatus::PlanToRead));
    let mut selected_rating = use_signal(|| None::<u8>);
    let mut loaded_is_nsfw = use_signal(|| false);
    let mut executable_path = use_signal(|| None::<String>);
    let mut run_with_locale_emulator = use_signal(|| false);
    let mut launch_mode = use_signal(|| LaunchMode::Native);
    let mut steam_app_id = use_signal(String::new);
    let mut vndb_query = use_signal(String::new);
    let mut vndb_sort = use_signal(|| VndbSortOrder::SearchRank);
    let mut sort_reverse = use_signal(|| false);
    let search_results: Signal<Vec<VndbSearchResult>> = use_signal(Vec::new);
    let mut search_message = use_signal(String::new);
    let mut title_has_error = use_signal(|| false);
    let mut title_error_message = use_signal(|| None::<String>);
    let mut loaded_result_id = use_signal(|| None::<String>);
    let mut loaded_released = use_signal(|| None::<String>);
    let mut loaded_developer = use_signal(|| None::<String>);
    let mut loaded_length_minutes = use_signal(|| None::<u32>);
    let search_request_id = use_signal(|| 0u64);

    let mut scan_folder_path = use_signal(String::new);
    let mut vndb_list_user_id = use_signal(String::new);
    let mut vndb_list_token = use_signal(String::new);

    let initial_drop_applied = use_signal(|| false);
    if !*initial_drop_applied.peek() {
        let mut applied = initial_drop_applied;
        applied.set(true);
        if let Some(payload) = initial_drop {
            if let Some(cover) = payload.cover_path {
                cover_path.set(Some(cover));
                cover_url.set(None);
            }
            if let Some(exe) = payload.executable_path {
                executable_path.set(Some(exe.clone()));
                if let Some(inferred) = infer_title_from_executable_path(&exe) {
                    title.set(inferred.clone());
                    vndb_query.set(inferred.clone());
                    execute_vndb_search(
                        inferred,
                        *vndb_sort.peek(),
                        *sort_reverse.peek(),
                        search_request_id,
                        search_message,
                        search_results,
                        loaded_result_id,
                    );
                }
            }
            if let Some(folder) = payload.folder_path {
                let path = Path::new(&folder);
                if let Some(exe) = find_primary_executable_in_folder(path) {
                    let exe_str = exe.to_string_lossy().to_string();
                    executable_path.set(Some(exe_str.clone()));
                    if let Some(inferred) = infer_title_from_executable_path(&exe_str) {
                        title.set(inferred.clone());
                        vndb_query.set(inferred.clone());
                        execute_vndb_search(
                            inferred,
                            *vndb_sort.peek(),
                            *sort_reverse.peek(),
                            search_request_id,
                            search_message,
                            search_results,
                            loaded_result_id,
                        );
                    }
                } else {
                    scan_folder_path.set(folder);
                    active_tab.set(AddTab::Folder);
                }
            }
        }
    }

    let message_text = search_message.read().clone();
    let results_to_show = search_results.read().clone();
    let results_total = results_to_show.len();
    let current_tab = *active_tab.read();
    let is_steam_mode = *launch_mode.read() == LaunchMode::Steam;

    let mut status_options = vec![DropdownOption::new("none", "No status")];
    status_options.extend(
        NovelStatus::all()
            .iter()
            .map(|s| DropdownOption::new(s.key(), s.as_str())),
    );

    let current_status_val = (*selected_status.read())
        .map(|s| s.key())
        .unwrap_or("none")
        .to_string();

    let sort_options = vec![
        DropdownOption::new("searchrank", "Relevance"),
        DropdownOption::new("rating", "Rating"),
        DropdownOption::new("released", "Newest"),
        DropdownOption::new("title", "Title"),
    ];

    let current_sort_val = match *vndb_sort.read() {
        VndbSortOrder::SearchRank => "searchrank",
        VndbSortOrder::Rating => "rating",
        VndbSortOrder::Released => "released",
        VndbSortOrder::Title => "title",
    }
    .to_string();

    let launch_opts = launch_mode_options();
    let current_launch_mode_val = launch_mode.read().key().to_string();

    let preview_cover_src = cover_path_text
        .as_deref()
        .and_then(local_path_to_data_url)
        .or_else(|| cover_url.read().clone());
    let preview_cover_class = if blur_nsfw && *loaded_is_nsfw.read() {
        "add-vn-thumb-img nsfw-blur"
    } else {
        "add-vn-thumb-img"
    };

    rsx! {
        section {
            class: if *is_drop_active.read() { "add-vn-panel drop-active" } else { "add-vn-panel" },
            tabindex: "-1",
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    on_close.call(());
                }
            },
            ondragover: move |evt| {
                evt.prevent_default();
                evt.stop_propagation();
                is_drop_active.set(true);
            },
            ondragleave: move |_| {
                is_drop_active.set(false);
            },
            ondrop: move |evt| {
                evt.prevent_default();
                evt.stop_propagation();
                is_drop_active.set(false);
                let paths = extract_dropped_paths(&evt);
                match classify_dropped_paths(&paths) {
                    Some(DroppedFileKind::Image(path_str)) => {
                        cover_path.set(Some(path_str));
                        cover_url.set(None);
                        active_tab.set(AddTab::Single);
                    }
                    Some(DroppedFileKind::Executable(path_str)) => {
                        if *launch_mode.read() == LaunchMode::Steam {
                            launch_mode.set(LaunchMode::Native);
                        }
                        executable_path.set(Some(path_str.clone()));
                        active_tab.set(AddTab::Single);
                        if title.read().trim().is_empty()
                            && let Some(inferred) = infer_title_from_executable_path(&path_str)
                        {
                            title.set(inferred.clone());
                            vndb_query.set(inferred.clone());
                            title_has_error.set(false);
                            title_error_message.set(None);
                            execute_vndb_search(
                                inferred,
                                *vndb_sort.read(),
                                *sort_reverse.read(),
                                search_request_id,
                                search_message,
                                search_results,
                                loaded_result_id,
                            );
                        }
                    }
                    Some(DroppedFileKind::Folder(folder_str)) => {
                        if current_tab == AddTab::Folder {
                            scan_folder_path.set(folder_str);
                        } else if let Some(exe) = find_primary_executable_in_folder(Path::new(&folder_str)) {
                            let path_str = exe.to_string_lossy().to_string();
                            if *launch_mode.read() == LaunchMode::Steam {
                                launch_mode.set(LaunchMode::Native);
                            }
                            executable_path.set(Some(path_str.clone()));
                            if title.read().trim().is_empty()
                                && let Some(inferred) = infer_title_from_executable_path(&path_str)
                            {
                                title.set(inferred.clone());
                                vndb_query.set(inferred.clone());
                                title_has_error.set(false);
                                title_error_message.set(None);
                                execute_vndb_search(
                                    inferred,
                                    *vndb_sort.read(),
                                    *sort_reverse.read(),
                                    search_request_id,
                                    search_message,
                                    search_results,
                                    loaded_result_id,
                                );
                            }
                        } else {
                            scan_folder_path.set(folder_str);
                            active_tab.set(AddTab::Folder);
                        }
                    }
                    None => {}
                }
            },

            div { class: "add-vn-header",
                div { class: "add-vn-header-left",
                    h1 { id: "add-vn-dialog-title", "Add visual novel" }
                    div {
                        class: "add-vn-tabs",
                        role: "tablist",
                        aria_label: "Add modes",
                        onkeydown: move |evt| {
                            if evt.key() == Key::ArrowRight {
                                evt.prevent_default();
                                active_tab.set(current_tab.next());
                            } else if evt.key() == Key::ArrowLeft {
                                evt.prevent_default();
                                active_tab.set(current_tab.prev());
                            }
                        },
                        button {
                            class: if current_tab == AddTab::Single { "add-vn-tab active" } else { "add-vn-tab" },
                            r#type: "button",
                            role: "tab",
                            aria_selected: if current_tab == AddTab::Single { "true" } else { "false" },
                            onclick: move |_| active_tab.set(AddTab::Single),
                            "Single title"
                        }
                        button {
                            class: if current_tab == AddTab::Folder { "add-vn-tab active" } else { "add-vn-tab" },
                            r#type: "button",
                            role: "tab",
                            aria_selected: if current_tab == AddTab::Folder { "true" } else { "false" },
                            onclick: move |_| active_tab.set(AddTab::Folder),
                            "Scan folder"
                        }
                        button {
                            class: if current_tab == AddTab::VndbList { "add-vn-tab active" } else { "add-vn-tab" },
                            r#type: "button",
                            role: "tab",
                            aria_selected: if current_tab == AddTab::VndbList { "true" } else { "false" },
                            onclick: move |_| active_tab.set(AddTab::VndbList),
                            "VNDB list"
                        }
                    }
                }
                button {
                    class: "add-vn-close",
                    r#type: "button",
                    aria_label: "Close dialog",
                    onclick: move |_| on_close.call(()),
                    CloseIcon { size: 15 }
                }
            }

            if current_tab == AddTab::Single {
                div {
                    class: if results_total == 0 {
                        "add-vn-body-grid"
                    } else {
                        "add-vn-body-grid has-results"
                    },
                    role: "tabpanel",
                    div { class: "add-vn-form-col",
                        div { class: "add-vn-hero-row",
                            button {
                                class: "add-vn-thumb-picker",
                                r#type: "button",
                                title: "Choose or drop local cover image",
                                aria_label: "Choose local cover image",
                                onclick: move |_| {
                                    crate::views::spawn_file_dialog(
                                        || {
                                            rfd::AsyncFileDialog::new()
                                                .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                                                .pick_file()
                                        },
                                        move |path| {
                                            let path_str = path.to_string_lossy().to_string();
                                            cover_path.set(Some(path_str));
                                            cover_url.set(None);
                                        },
                                    );
                                },
                                if let Some(ref src) = preview_cover_src {
                                    img {
                                        class: "{preview_cover_class}",
                                        src: "{src}",
                                        alt: "Selected cover preview",
                                        draggable: false,
                                    }
                                } else {
                                    span { class: "add-vn-thumb-empty",
                                        PlusIcon { size: 16 }
                                        span { "Cover" }
                                    }
                                }
                            }

                            div { class: "add-vn-hero-fields",
                                input {
                                    id: "add-vn-title-input",
                                    class: if *title_has_error.read() { "field-invalid" } else { "" },
                                    value: "{title}",
                                    placeholder: "Novel title",
                                    aria_label: "Novel title",
                                    aria_invalid: if *title_has_error.read() { "true" } else { "false" },
                                    oninput: move |event| {
                                        let value = event.value();
                                        if !value.trim().is_empty() {
                                            title_has_error.set(false);
                                            title_error_message.set(None);
                                        }
                                        if vndb_query.read().is_empty() {
                                            vndb_query.set(value.clone());
                                        }
                                        title.set(value);
                                    },
                                }
                                if let Some(ref err_msg) = *title_error_message.read() {
                                    p { class: "field-error", role: "alert", "{err_msg}" }
                                }
                                div { class: "add-vn-status-select",
                                    Dropdown {
                                        options: status_options,
                                        selected_value: current_status_val,
                                        on_select: move |val: String| {
                                            selected_status.set(NovelStatus::from_key(&val));
                                        },
                                    }
                                }
                            }
                        }

                        div { class: "add-vn-score-row",
                            span { class: "add-vn-field-label", "Rating" }
                            CrystalRatingPicker {
                                scope_id: "add-vn".to_string(),
                                rating: *selected_rating.read(),
                                on_change: move |next_rating| {
                                    selected_rating.set(next_rating);
                                },
                            }
                        }

                        div { class: "add-vn-source-section",
                            div { class: "add-vn-source-head",
                                label {
                                    class: "add-vn-field-label",
                                    r#for: "add-vn-source-input",
                                    if is_steam_mode { "Steam App ID" } else { "Executable" }
                                }
                                button {
                                    class: "add-vn-mode-link",
                                    r#type: "button",
                                    onclick: move |_| {
                                        if is_steam_mode {
                                            launch_mode.set(LaunchMode::Native);
                                        } else {
                                            launch_mode.set(LaunchMode::Steam);
                                        }
                                    },
                                    if is_steam_mode { "Use local executable" } else { "Use Steam App ID" }
                                }
                            }

                            if is_steam_mode {
                                input {
                                    id: "add-vn-source-input",
                                    r#type: "text",
                                    value: "{steam_app_id.read()}",
                                    placeholder: "e.g. 1989270 or Steam URL",
                                    oninput: move |event| {
                                        steam_app_id.set(event.value());
                                    },
                                    onblur: move |_| {
                                        let parsed = crate::launcher::parse_steam_app_id(&steam_app_id.read());
                                        if let Some(id) = parsed {
                                            steam_app_id.set(id.to_string());
                                        }
                                    },
                                }
                            } else {
                                div { class: "add-vn-input-browse-row",
                                    input {
                                        id: "add-vn-source-input",
                                        value: executable_path.read().clone().unwrap_or_default(),
                                        placeholder: "Path to .exe or drop game file...",
                                        oninput: move |event| {
                                            let value = event.value();
                                            if value.trim().is_empty() {
                                                executable_path.set(None);
                                            } else {
                                                executable_path.set(Some(value));
                                            }
                                        },
                                    }
                                    button {
                                        class: "add-vn-browse-btn",
                                        r#type: "button",
                                        onclick: move |_| {
                                            crate::views::spawn_file_dialog(
                                                || {
                                                    rfd::AsyncFileDialog::new()
                                                        .add_filter("Executable", &["exe", "bin", "sh", "AppImage"])
                                                        .pick_file()
                                                },
                                                move |path| {
                                                    let path_str = path.to_string_lossy().to_string();
                                                    executable_path.set(Some(path_str.clone()));
                                                    if title.read().trim().is_empty()
                                                        && let Some(inferred) = infer_title_from_executable_path(&path_str)
                                                    {
                                                        title.set(inferred.clone());
                                                        vndb_query.set(inferred.clone());
                                                        title_has_error.set(false);
                                                        title_error_message.set(None);
                                                        execute_vndb_search(
                                                            inferred,
                                                            *vndb_sort.read(),
                                                            *sort_reverse.read(),
                                                            search_request_id,
                                                            search_message,
                                                            search_results,
                                                            loaded_result_id,
                                                        );
                                                    }
                                                },
                                            );
                                        },
                                        "Browse"
                                    }
                                }
                            }

                            if cfg!(target_os = "windows") && !is_steam_mode {
                                label { class: "checkbox-row",
                                    input {
                                        class: "setting-checkbox",
                                        r#type: "checkbox",
                                        checked: *run_with_locale_emulator.read(),
                                        onchange: move |event| {
                                            run_with_locale_emulator.set(event.checked());
                                        },
                                    }
                                    span { "Run with Locale Emulator" }
                                }
                            }

                            if cfg!(target_os = "linux") {
                                div { class: "add-vn-field-group",
                                    span { class: "add-vn-field-label", "Launch mode" }
                                    Dropdown {
                                        class: "drop-up".to_string(),
                                        options: launch_opts,
                                        selected_value: current_launch_mode_val,
                                        on_select: move |val: String| {
                                            launch_mode.set(LaunchMode::from_key(&val));
                                        },
                                    }
                                }
                            }
                        }

                        details { class: "add-vn-details",
                            summary { class: "add-vn-details-summary",
                                span { class: "add-vn-details-title", "Tags, synopsis & custom cover" }
                                span { class: "add-vn-details-hint", "Optional" }
                            }
                            div { class: "add-vn-details-body",
                                div { class: "add-vn-field-group",
                                    label { class: "add-vn-field-label", r#for: "add-vn-tags-input", "Tags" }
                                    input {
                                        id: "add-vn-tags-input",
                                        value: "{current_tags_text}",
                                        placeholder: "Action, Romance, Sci-Fi",
                                        oninput: move |event| {
                                            tags_text.set(event.value());
                                        },
                                    }
                                }
                                div { class: "add-vn-field-group",
                                    label { class: "add-vn-field-label", r#for: "add-vn-cover-input", "Custom cover path" }
                                    div { class: "add-vn-input-browse-row",
                                        input {
                                            id: "add-vn-cover-input",
                                            value: cover_path_text.clone().unwrap_or_default(),
                                            placeholder: "Local image path",
                                            oninput: move |event| {
                                                let value = event.value();
                                                if value.trim().is_empty() {
                                                    cover_path.set(None);
                                                } else {
                                                    cover_path.set(Some(value));
                                                    cover_url.set(None);
                                                }
                                            },
                                        }
                                        button {
                                            class: "add-vn-browse-btn",
                                            r#type: "button",
                                            onclick: move |_| {
                                                crate::views::spawn_file_dialog(
                                                    || {
                                                        rfd::AsyncFileDialog::new()
                                                            .add_filter("Image", &["png", "jpg", "jpeg", "webp"])
                                                            .pick_file()
                                                    },
                                                    move |path| {
                                                        let path_str = path.to_string_lossy().to_string();
                                                        cover_path.set(Some(path_str));
                                                        cover_url.set(None);
                                                    },
                                                );
                                            },
                                            "Browse"
                                        }
                                    }
                                }
                                div { class: "add-vn-field-group",
                                    label { class: "add-vn-field-label", r#for: "add-vn-desc-input", "Synopsis" }
                                    textarea {
                                        id: "add-vn-desc-input",
                                        class: "add-vn-desc-input",
                                        value: "{description_text}",
                                        placeholder: "Optional synopsis or notes",
                                        oninput: move |event| {
                                            description.set(event.value());
                                        },
                                    }
                                }
                            }
                        }

                        button {
                            class: "add-vn-submit-button",
                            r#type: "button",
                            onclick: move |_| {
                                let typed_title = title.read().trim().to_string();
                                if typed_title.is_empty() {
                                    title_has_error.set(true);
                                    title_error_message.set(Some("A title is required".to_string()));
                                    return;
                                }
                                if existing_titles
                                    .iter()
                                    .any(|t| t.trim().eq_ignore_ascii_case(&typed_title))
                                {
                                    title_has_error.set(true);
                                    title_error_message.set(Some(format!(
                                        "\"{}\" is already in your library",
                                        typed_title
                                    )));
                                    return;
                                }
                                if let Some(loaded_id) = loaded_result_id.read().as_ref()
                                    && existing_vndb_ids
                                        .iter()
                                        .any(|id| id.eq_ignore_ascii_case(loaded_id))
                                {
                                    title_has_error.set(true);
                                    title_error_message
                                        .set(Some("This visual novel is already in your library".to_string()));
                                    return;
                                }
                                let final_steam_app_id = if *launch_mode.read() == LaunchMode::Steam {
                                    crate::launcher::parse_steam_app_id(&steam_app_id.read())
                                } else {
                                    None
                                };
                                on_add.call(NewVN {
                                    title: typed_title,
                                    cover_url: cover_url.read().clone(),
                                    cover_path: cover_path.read().clone(),
                                    description: if description.read().trim().is_empty() {
                                        None
                                    } else {
                                        Some(description.read().clone())
                                    },
                                    tags: parse_tags(tags_text.read().clone()),
                                    vndb_id: loaded_result_id.read().clone(),
                                    released: loaded_released.read().clone(),
                                    developer: loaded_developer.read().clone(),
                                    vndb_length_minutes: *loaded_length_minutes.read(),
                                    status: *selected_status.read(),
                                    rating: *selected_rating.read(),
                                    is_nsfw: *loaded_is_nsfw.read(),
                                    executable_path: executable_path.read().clone(),
                                    run_with_locale_emulator: if *launch_mode.read() == LaunchMode::Steam {
                                        false
                                    } else {
                                        *run_with_locale_emulator.read()
                                    },
                                    launch_mode: launch_mode.read().clone(),
                                    steam_app_id: final_steam_app_id,
                                });
                            },
                            "Add to library"
                        }
                    }

                    div { class: "add-vn-vndb-col",
                        div { class: "vndb-col-header",
                            span { class: "vndb-results-title", "VNDB matches" }
                            if !message_text.is_empty() {
                                span { class: "vndb-status-text", role: "status", "{message_text}" }
                            }
                        }
                        div { class: "vndb-search-row",
                            input {
                                class: "vndb-search-input",
                                r#type: "search",
                                placeholder: "Search by title or VNDB ID...",
                                aria_label: "Search VNDB by title or ID",
                                value: "{vndb_query}",
                                onmounted: move |evt| {
                                    let node = evt.data();
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                },
                                oninput: move |e| vndb_query.set(e.value()),
                                onkeydown: move |e| {
                                    if e.key() == Key::Enter {
                                        let query = vndb_query.read().clone();
                                        let sort = *vndb_sort.read();
                                        let rev = *sort_reverse.read();
                                        execute_vndb_search(
                                            query,
                                            sort,
                                            rev,
                                            search_request_id,
                                            search_message,
                                            search_results,
                                            loaded_result_id,
                                        );
                                    }
                                },
                            }
                            Dropdown {
                                class: "vndb-sort-dropdown",
                                options: sort_options,
                                selected_value: current_sort_val,
                                on_select: move |val: String| {
                                    let new_sort = match val.as_str() {
                                        "rating" => {
                                            sort_reverse.set(true);
                                            VndbSortOrder::Rating
                                        }
                                        "released" => {
                                            sort_reverse.set(true);
                                            VndbSortOrder::Released
                                        }
                                        "title" => {
                                            sort_reverse.set(false);
                                            VndbSortOrder::Title
                                        }
                                        _ => {
                                            sort_reverse.set(false);
                                            VndbSortOrder::SearchRank
                                        }
                                    };
                                    vndb_sort.set(new_sort);
                                    let rev = *sort_reverse.read();
                                    let query = vndb_query.read().clone();
                                    if !query.trim().is_empty() {
                                        execute_vndb_search(
                                            query,
                                            new_sort,
                                            rev,
                                            search_request_id,
                                            search_message,
                                            search_results,
                                            loaded_result_id,
                                        );
                                    }
                                },
                            }
                            button {
                                class: "vndb-sort-direction-btn",
                                r#type: "button",
                                title: if *sort_reverse.read() { "Sort descending" } else { "Sort ascending" },
                                aria_label: if *sort_reverse.read() { "Sort descending" } else { "Sort ascending" },
                                onclick: move |_| {
                                    let new_rev = !*sort_reverse.read();
                                    sort_reverse.set(new_rev);
                                    let query = vndb_query.read().clone();
                                    if !query.trim().is_empty() {
                                        let sort = *vndb_sort.read();
                                        execute_vndb_search(
                                            query,
                                            sort,
                                            new_rev,
                                            search_request_id,
                                            search_message,
                                            search_results,
                                            loaded_result_id,
                                        );
                                    }
                                },
                                SortArrowIcon { descending: *sort_reverse.read(), size: 14 }
                            }
                            button {
                                class: "vndb-search-btn",
                                r#type: "button",
                                onclick: move |_| {
                                    let query = vndb_query.read().clone();
                                    let sort = *vndb_sort.read();
                                    let rev = *sort_reverse.read();
                                    execute_vndb_search(
                                        query,
                                        sort,
                                        rev,
                                        search_request_id,
                                        search_message,
                                        search_results,
                                        loaded_result_id,
                                    );
                                },
                                "Search"
                            }
                        }

                        if results_total == 0 {
                            div { class: "vndb-empty-hint",
                                p { "Search by title or VNDB ID" }
                            }
                        } else {
                            div { class: "vndb-results-grid",
                                for result in results_to_show {
                                    {
                                        let result_title = result.title.clone();
                                        let result_description = result.description.clone();
                                        let result_cover_url = result.image.clone().and_then(|image| image.url);
                                        let is_nsfw = is_vndb_result_nsfw(&result);
                                        let cover_class = if blur_nsfw && is_nsfw {
                                            "vndb-result-cover nsfw-blur"
                                        } else {
                                            "vndb-result-cover"
                                        };
                                        let result_id = result.id.clone();
                                        let result_developer = format_vndb_developers(&result.developers);
                                        let result_length_minutes = result.length_minutes;
                                        let result_year = result
                                            .released
                                            .as_deref()
                                            .and_then(|r| r.get(..4))
                                            .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
                                            .map(str::to_string);
                                        let result_is_loaded = loaded_result_id.read().as_ref() == Some(&result.id);
                                        let is_already_added = existing_vndb_ids
                                            .iter()
                                            .any(|id| id.eq_ignore_ascii_case(&result.id))
                                            || existing_titles
                                                .iter()
                                                .any(|t| t.trim().eq_ignore_ascii_case(result.title.trim()));
                                        let card_class = if is_already_added {
                                            "vndb-result-card in-library"
                                        } else if result_is_loaded {
                                            "vndb-result-card loaded"
                                        } else {
                                            "vndb-result-card"
                                        };
                                        let mut apply_result = {
                                            let result_title = result_title.clone();
                                            let result_description = result_description.clone();
                                            let result_cover_url = result_cover_url.clone();
                                            let result_id = result_id.clone();
                                            let result_released = result.released.clone();
                                            let result_developer = result_developer.clone();
                                            let tags = result.tags.clone();
                                            move || {
                                                if is_already_added {
                                                    search_message.set(format!(
                                                        "\"{}\" is already in your library",
                                                        result_title
                                                    ));
                                                    return;
                                                }
                                                title.set(result_title.clone());
                                                title_has_error.set(false);
                                                title_error_message.set(None);
                                                description.set(result_description.clone().unwrap_or_default());
                                                cover_url.set(result_cover_url.clone());
                                                cover_path.set(None);

                                                let top_tags = crate::vndb::filter_vndb_tags(&tags, is_nsfw);
                                                if !top_tags.is_empty() {
                                                    tags_text.set(top_tags.join(", "));
                                                }

                                                loaded_is_nsfw.set(is_nsfw);
                                                loaded_released.set(result_released.clone());
                                                loaded_developer.set(result_developer.clone());
                                                loaded_length_minutes.set(result_length_minutes);
                                                loaded_result_id.set(Some(result_id.clone()));
                                                search_message.set(format_results_count(results_total));
                                            }
                                        };
                                        let mut apply_result_key = apply_result.clone();
                                        rsx! {
                                            article {
                                                key: "{result_id}",
                                                class: "{card_class}",
                                                tabindex: "0",
                                                aria_label: "{result.title}",
                                                onclick: move |_| apply_result(),
                                                onkeydown: move |evt| {
                                                    if evt.key() == Key::Enter || evt.key() == Key::Character(" ".to_string()) {
                                                        evt.prevent_default();
                                                        apply_result_key();
                                                    }
                                                },
                                                div { class: "vndb-result-cover-frame",
                                                    if let Some(cover_src) = result_cover_url.clone() {
                                                        img {
                                                            class: "{cover_class}",
                                                            src: "{cover_src}",
                                                            alt: "Cover art for {result.title}",
                                                            draggable: false,
                                                        }
                                                    } else {
                                                        div { class: "vndb-result-cover-placeholder", "No cover" }
                                                    }
                                                    if is_already_added {
                                                        span { class: "vndb-state-badge in-library", "In library" }
                                                    } else if result_is_loaded {
                                                        span { class: "vndb-state-badge loaded", "Loaded" }
                                                    }
                                                    if let Some(rating) = result.rating {
                                                        span { class: "vndb-rating-badge",
                                                            ScoreCrystalBadgeIcon { size: 15 }
                                                            span { "{rating / 10.0:.2}" }
                                                        }
                                                    }
                                                }
                                                div { class: "vndb-result-body",
                                                    h3 { "{result.title}" }
                                                    if result_year.is_some() || result_developer.is_some() {
                                                        div { class: "vndb-result-meta",
                                                            if let Some(ref year) = result_year {
                                                                span { "{year}" }
                                                            }
                                                            if let Some(ref dev) = result_developer {
                                                                span { class: "vndb-result-dev", "{dev}" }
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
                    }
                }
            } else if current_tab == AddTab::Folder {
                div { class: "add-vn-tab-panel", role: "tabpanel",
                    div { class: "vndb-search-row",
                        input {
                            class: "vndb-search-input",
                            value: "{scan_folder_path}",
                            placeholder: "Choose or drop a folder containing visual novels...",
                            aria_label: "Games folder path",
                            oninput: move |e| scan_folder_path.set(e.value()),
                        }
                        button {
                            class: "add-vn-browse-btn",
                            r#type: "button",
                            onclick: move |_| {
                                crate::views::spawn_file_dialog(
                                    || rfd::AsyncFileDialog::new().pick_folder(),
                                    move |path| {
                                        scan_folder_path.set(path.to_string_lossy().to_string());
                                    },
                                );
                            },
                            "Browse"
                        }
                        button {
                            class: "vndb-search-btn",
                            r#type: "button",
                            disabled: true,
                            title: "Batch folder scanning is next in the roadmap",
                            "Scan"
                        }
                    }
                    div { class: "add-vn-tab-empty",
                        p { "Batch folder scanning and automatic VNDB matching will be available in the next update." }
                    }
                }
            } else {
                div { class: "add-vn-tab-panel", role: "tabpanel",
                    div { class: "vndb-search-row",
                        input {
                            class: "vndb-search-input",
                            value: "{vndb_list_user_id}",
                            placeholder: "VNDB user ID (e.g. u12345)",
                            aria_label: "VNDB user ID",
                            oninput: move |e| vndb_list_user_id.set(e.value()),
                        }
                        input {
                            class: "vndb-search-input",
                            r#type: "password",
                            value: "{vndb_list_token}",
                            placeholder: "Optional private list token",
                            aria_label: "VNDB API token",
                            oninput: move |e| vndb_list_token.set(e.value()),
                        }
                        button {
                            class: "vndb-search-btn",
                            r#type: "button",
                            disabled: true,
                            title: "VNDB list import is next in the roadmap",
                            "Fetch list"
                        }
                    }
                    div { class: "add-vn-tab-empty",
                        p { "Importing entries, statuses, and scores from your VNDB list will be available in the next update." }
                    }
                }
            }
        }
    }
}

fn execute_vndb_search(
    query: String,
    sort: VndbSortOrder,
    rev: bool,
    mut search_request_id: Signal<u64>,
    mut search_message: Signal<String>,
    mut search_results: Signal<Vec<VndbSearchResult>>,
    mut loaded_result_id: Signal<Option<String>>,
) {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        search_message.set("Enter a title or VNDB ID to search".to_string());
        return;
    }
    loaded_result_id.set(None);
    search_message.set("Searching VNDB...".to_string());
    let req_id = {
        let next = *search_request_id.read() + 1;
        search_request_id.set(next);
        next
    };
    spawn(async move {
        let res = search_vns(trimmed, sort, rev).await;
        if *search_request_id.read() != req_id {
            return;
        }
        match res {
            Ok(results) => {
                search_message.set(format_results_count(results.len()));
                search_results.set(results);
            }
            Err(error) => {
                search_message.set(format!("VNDB search failed: {error}"));
            }
        }
    });
}

fn infer_title_from_executable_path(path_str: &str) -> Option<String> {
    let path = std::path::Path::new(path_str);
    let mut current = path.parent();
    let skip_names = [
        "bin", "binaries", "game", "games", "system", "win32", "win64", "release", "data", "x86", "x64",
        "windowsnoeditor", "content", "app", "engine",
    ];
    while let Some(parent) = current {
        let name = parent.file_name()?.to_string_lossy();
        if !skip_names.contains(&name.to_lowercase().as_str()) && !name.trim().is_empty() {
            let cleaned = clean_folder_title(&name);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
        current = parent.parent();
    }
    None
}

fn is_version_token(s: &str) -> bool {
    let lower = s.to_lowercase();
    let trimmed = lower.trim();
    if let Some(rest) = trimmed.strip_prefix('v')
        && !rest.is_empty()
        && rest.contains('.')
        && rest.starts_with(|c: char| c.is_ascii_digit())
        && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
        && rest.chars().any(|c| c.is_ascii_digit())
    {
        return true;
    }
    if let Some(rest) = trimmed
        .strip_prefix("ver.")
        .or_else(|| trimmed.strip_prefix("ver"))
    {
        let rest = rest.trim();
        if !rest.is_empty()
            && rest.starts_with(|c: char| c.is_ascii_digit())
            && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
            && rest.chars().any(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    trimmed.contains('.')
        && trimmed.starts_with(|c: char| c.is_ascii_digit())
        && trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
        && trimmed.chars().any(|c| c.is_ascii_digit())
}

fn clean_folder_title(name: &str) -> String {
    let mut result = String::new();
    let mut bracket_depth = 0;
    for ch in name.chars() {
        match ch {
            '[' | '(' | '{' | '【' | '（' => bracket_depth += 1,
            ']' | ')' | '}' | '】' | '）' => {
                if bracket_depth > 0 {
                    bracket_depth -= 1;
                }
            }
            _ if bracket_depth == 0 => result.push(ch),
            _ => {}
        }
    }
    let mut s = result.trim().replace('_', " ");

    if !s.contains(' ') && s.contains('.') {
        let raw_segs: Vec<&str> = s.split('.').collect();
        let has_abbreviation = raw_segs.windows(2).any(|w| {
            w[0].len() == 1
                && w[0].chars().all(|c| c.is_alphabetic())
                && w[1].len() == 1
                && w[1].chars().all(|c| c.is_alphabetic())
        });
        if !has_abbreviation {
            let chars: Vec<char> = s.chars().collect();
            let n = chars.len();
            let mut new_chars = Vec::with_capacity(n);
            for i in 0..n {
                if chars[i] == '.' {
                    let prev_is_digit = i > 0 && chars[i - 1].is_ascii_digit();
                    let next_is_digit = i + 1 < n && chars[i + 1].is_ascii_digit();
                    if prev_is_digit && next_is_digit {
                        new_chars.push('.');
                    } else {
                        new_chars.push(' ');
                    }
                } else {
                    new_chars.push(chars[i]);
                }
            }
            s = new_chars.into_iter().collect();
        }
    }

    let mut tokens: Vec<&str> = s.split_whitespace().collect();
    let mut removed_version = false;
    while let Some(&last) = tokens.last() {
        if is_version_token(last) {
            tokens.pop();
            removed_version = true;
        } else {
            break;
        }
    }
    if removed_version && tokens.last() == Some(&"-") {
        tokens.pop();
    }

    tokens.join(" ")
}

fn parse_tags(text: String) -> Vec<String> {
    text.split(",")
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .collect()
}

fn format_results_count(count: usize) -> String {
    if count == 1 {
        "1 result".to_string()
    } else {
        format!("{count} results")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_infer_title_from_executable_path() {
        assert_eq!(
            infer_title_from_executable_path(r"C:\Games\Steins;Gate\game.exe"),
            Some("Steins;Gate".to_string())
        );
        assert_eq!(
            infer_title_from_executable_path(r"C:\Games\[RJ12345] Mahoyo (v1.0)\bin\game.exe"),
            Some("Mahoyo".to_string())
        );
        assert_eq!(
            infer_title_from_executable_path(r"C:\Games\Fate_Stay_Night\release\fate.exe"),
            Some("Fate Stay Night".to_string())
        );
    }

    #[test]
    fn test_parse_tags() {
        let tags = parse_tags("Action, Sci-Fi, Mystery, , 18+".to_string());
        assert_eq!(tags, vec!["Action", "Sci-Fi", "Mystery", "18+"]);
    }

    #[test]
    fn test_clean_folder_title() {
        assert_eq!(clean_folder_title("Steins;Gate"), "Steins;Gate");
        assert_eq!(clean_folder_title("[RJ12345] Mahoyo (v1.0)"), "Mahoyo");
        assert_eq!(clean_folder_title("【同人】Mahoyo（18禁）"), "Mahoyo");
        assert_eq!(
            clean_folder_title("A.Sky.Full.of.Stars.v1.0"),
            "A Sky Full of Stars"
        );
        assert_eq!(clean_folder_title("Danganronpa V3"), "Danganronpa V3");
        assert_eq!(clean_folder_title("Fate_Stay_Night"), "Fate Stay Night");
        assert_eq!(clean_folder_title("Fate.Stay.Night"), "Fate Stay Night");
        assert_eq!(clean_folder_title("Clannad.v1.05"), "Clannad");
        assert_eq!(clean_folder_title("Q.U.Q"), "Q.U.Q");
        assert_eq!(clean_folder_title("D.C."), "D.C.");
        assert_eq!(clean_folder_title("D.C. ~Da Capo~"), "D.C. ~Da Capo~");
        assert_eq!(
            clean_folder_title("Muv-Luv.Alternative.v1.2"),
            "Muv-Luv Alternative"
        );
        assert_eq!(clean_folder_title("Tsukihime v1.0"), "Tsukihime");
        assert_eq!(
            clean_folder_title("Fate Stay Night - v1.0"),
            "Fate Stay Night"
        );
    }
}
