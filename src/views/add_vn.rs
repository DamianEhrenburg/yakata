use crate::models::{LaunchMode, NovelStatus};
use crate::views::dropdown::{Dropdown, DropdownOption};
use crate::views::icons::{
    ChevronDownIcon, CloseIcon, CrystalRatingPicker, PlusIcon, ScoreCrystalBadgeIcon, SortArrowIcon,
};
use crate::views::{
    PendingAddPayload, ScannedGameFolder, collect_dropped_batch, extract_dropped_paths,
    find_cover_image_in_folder, find_primary_executable_in_folder, launch_mode_options,
    local_path_to_asset_url, scan_game_folders,
};
use crate::vndb::{
    VndbMatchError, VndbSearchResult, VndbSortOrder, fetch_user_list, format_vndb_developers,
    has_vndb_blacklist_label, is_vndb_result_nsfw, map_vndb_labels_to_status,
    map_vndb_vote_to_rating, search_vns, search_vns_ranked_matches,
};
use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;
use std::collections::HashSet;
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
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq)]
struct ScanFolderItem {
    key: usize,
    title: String,
    raw_folder_name: String,
    executable_path: String,
    cover_path: Option<String>,
    selected: bool,
    exe_in_library: bool,
    in_library: bool,
    vndb_match: Option<VndbSearchResult>,
    vndb_alternatives: Vec<VndbSearchResult>,
    alternatives_open: bool,
    match_failed: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct VndbListRow {
    vn: VndbSearchResult,
    status: Option<NovelStatus>,
    rating: Option<u8>,
    notes: String,
    selected: bool,
    in_library: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddTab {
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

    fn element_id(self) -> &'static str {
        match self {
            Self::Single => "add-vn-tab-single",
            Self::Folder => "add-vn-tab-folder",
            Self::VndbList => "add-vn-tab-vndb",
        }
    }
}

#[component]
pub fn AddVnForm(
    blur_nsfw: bool,
    saved_vndb_token: String,
    existing_titles: Vec<String>,
    existing_vndb_ids: Vec<String>,
    existing_executables: Vec<String>,
    #[props(default = AddTab::Single)] initial_tab: AddTab,
    initial_drop: Option<PendingAddPayload>,
    on_add: EventHandler<Vec<NewVN>>,
    on_close: EventHandler<()>,
) -> Element {
    let mut active_tab = use_signal(|| initial_tab);
    let mut is_drop_active = use_signal(|| false);
    let mut drag_depth = use_signal(|| 0usize);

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
    let mut steam_id_error = use_signal(|| None::<String>);
    let mut broken_search_covers = use_signal(HashSet::<String>::new);
    let mut loaded_result_id = use_signal(|| None::<String>);
    let mut loaded_released = use_signal(|| None::<String>);
    let mut loaded_developer = use_signal(|| None::<String>);
    let mut loaded_length_minutes = use_signal(|| None::<u32>);
    let search_request_id = use_signal(|| 0u64);

    let mut scan_folder_path = use_signal(String::new);
    let mut scan_items: Signal<Vec<ScanFolderItem>> = use_signal(Vec::new);
    let mut scan_status = use_signal(String::new);
    let mut scan_batch_status = use_signal(|| Some(NovelStatus::PlanToRead));
    let mut scan_locale_emulator = use_signal(|| false);
    let mut scan_is_matching = use_signal(|| false);
    let mut scan_request_id = use_signal(|| 0u64);

    let mut vndb_list_user_id = use_signal(String::new);
    let mut vndb_list_token = use_signal(move || saved_vndb_token.clone());
    let mut vndb_list_rows: Signal<Vec<VndbListRow>> = use_signal(Vec::new);
    let mut vndb_list_filter = use_signal(|| "all".to_string());
    let mut vndb_list_query = use_signal(String::new);
    let mut vndb_list_debounced_query = use_signal(String::new);
    let mut vndb_list_debounce_token = use_signal(|| 0u64);
    let mut vndb_list_window = use_signal(|| (0usize, 60usize));
    let vndb_list_status = use_signal(String::new);
    let vndb_list_loading = use_signal(|| false);
    let vndb_list_request_id = use_signal(|| 0u64);

    let _vndb_list_virt = use_future(move || {
        let mut window_signal = vndb_list_window;
        async move {
            let mut eval = document::eval(
                r#"
                window.__yakataSendVndbListWindow = (start, end) => {
                    dioxus.send([start, end]);
                };
                if (!window.__yakataVndbListVirtBound) {
                    window.__yakataVndbListVirtBound = true;
                    const ITEM_PITCH = 62;
                    let rafPending = false;
                    let lastStart = -1;
                    let lastEnd = -1;
                    function measure() {
                        rafPending = false;
                        const el = document.getElementById('vndb-batch-list');
                        if (!el || el.dataset.virtual !== '1') {
                            lastStart = -1;
                            lastEnd = -1;
                            return;
                        }
                        const total = parseInt(el.dataset.total || '0', 10);
                        const h = el.clientHeight || 420;
                        const maxSt = Math.max(0, total * ITEM_PITCH - h);
                        const st = Math.min(Math.max(0, el.scrollTop || 0), maxSt);
                        const start = Math.min(total, Math.max(0, Math.floor(st / ITEM_PITCH) - 12));
                        const end = Math.min(total, Math.ceil((st + h) / ITEM_PITCH) + 12);
                        if (start !== lastStart || end !== lastEnd) {
                            lastStart = start;
                            lastEnd = end;
                            window.__yakataSendVndbListWindow?.(start, end);
                        }
                    }
                    function schedule() {
                        if (!rafPending) {
                            rafPending = true;
                            requestAnimationFrame(measure);
                        }
                    }
                    document.addEventListener('scroll', (e) => {
                        if (e.target && e.target.id === 'vndb-batch-list') schedule();
                    }, true);
                    window.__yakataRefreshVndbListWindow = () => {
                        lastStart = -1;
                        lastEnd = -1;
                        schedule();
                    };
                    new ResizeObserver(() => schedule()).observe(document.body);
                    new MutationObserver(() => schedule()).observe(document.body, {
                        attributes: true,
                        subtree: true,
                        attributeFilter: ['data-total', 'data-virtual'],
                    });
                }
                window.__yakataRefreshVndbListWindow?.();
                "#,
            );
            while let Ok(range) = eval.recv::<(usize, usize)>().await {
                if *window_signal.peek() != range {
                    window_signal.set(range);
                }
            }
        }
    });

    let titles_for_init = existing_titles.clone();
    let exes_for_init = existing_executables.clone();
    let mut pending_initial_drop = use_signal(|| initial_drop);
    use_effect(move || {
        if let Some(payload) = pending_initial_drop.write().take() {
            apply_dropped_payload(
                payload,
                false,
                &titles_for_init,
                &exes_for_init,
                active_tab,
                launch_mode,
                cover_path,
                cover_url,
                executable_path,
                title,
                vndb_query,
                title_has_error,
                title_error_message,
                search_request_id,
                search_message,
                search_results,
                loaded_result_id,
                vndb_sort,
                sort_reverse,
                scan_folder_path,
                scan_items,
                scan_status,
                scan_is_matching,
                scan_request_id,
            );
        }
    });

    let message_text = search_message.read().clone();
    let results_to_show = search_results.read().clone();
    let results_total = results_to_show.len();
    let current_tab = *active_tab.read();
    let is_steam_mode = *launch_mode.read() == LaunchMode::Steam;

    let status_options: Vec<DropdownOption> = NovelStatus::all()
        .iter()
        .map(|s| DropdownOption::new(s.key(), s.as_str()))
        .collect();

    let current_status_val = (*selected_status.read())
        .map(|s| s.key())
        .unwrap_or(NovelStatus::PlanToRead.key())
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
        .and_then(local_path_to_asset_url)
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
            ondragenter: move |evt| {
                evt.prevent_default();
                evt.stop_propagation();
                let next = drag_depth.peek().saturating_add(1);
                drag_depth.set(next);
                if !*is_drop_active.peek() {
                    is_drop_active.set(true);
                }
            },
            ondragover: move |evt| {
                evt.prevent_default();
                evt.stop_propagation();
                if !*is_drop_active.peek() {
                    is_drop_active.set(true);
                }
            },
            ondragleave: move |_| {
                let next = drag_depth.peek().saturating_sub(1);
                drag_depth.set(next);
                if next == 0 && *is_drop_active.peek() {
                    is_drop_active.set(false);
                }
            },
            ondrop: {
                let titles_for_drop = existing_titles.clone();
                let exes_for_drop = existing_executables.clone();
                move |evt| {
                    evt.prevent_default();
                    evt.stop_propagation();
                    drag_depth.set(0);
                    is_drop_active.set(false);
                    let batch = collect_dropped_batch(&extract_dropped_paths(&evt));
                    if batch.is_empty() {
                        return;
                    }
                    let payload = PendingAddPayload {
                        executable_paths: batch.executables,
                        folder_paths: batch.folders,
                        cover_path: batch.images.into_iter().next(),
                    };
                    apply_dropped_payload(
                        payload,
                        current_tab == AddTab::Folder,
                        &titles_for_drop,
                        &exes_for_drop,
                        active_tab,
                        launch_mode,
                        cover_path,
                        cover_url,
                        executable_path,
                        title,
                        vndb_query,
                        title_has_error,
                        title_error_message,
                        search_request_id,
                        search_message,
                        search_results,
                        loaded_result_id,
                        vndb_sort,
                        sort_reverse,
                        scan_folder_path,
                        scan_items,
                        scan_status,
                        scan_is_matching,
                        scan_request_id,
                    );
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
                                let next = current_tab.next();
                                active_tab.set(next);
                                let _ = document::eval(&format!(
                                    "document.getElementById('{}')?.focus();",
                                    next.element_id()
                                ));
                            } else if evt.key() == Key::ArrowLeft {
                                evt.prevent_default();
                                let prev = current_tab.prev();
                                active_tab.set(prev);
                                let _ = document::eval(&format!(
                                    "document.getElementById('{}')?.focus();",
                                    prev.element_id()
                                ));
                            }
                        },
                        button {
                            id: "add-vn-tab-single",
                            class: if current_tab == AddTab::Single { "add-vn-tab active" } else { "add-vn-tab" },
                            r#type: "button",
                            role: "tab",
                            tabindex: if current_tab == AddTab::Single { "0" } else { "-1" },
                            aria_selected: if current_tab == AddTab::Single { "true" } else { "false" },
                            onclick: move |_| active_tab.set(AddTab::Single),
                            "Single title"
                        }
                        button {
                            id: "add-vn-tab-folder",
                            class: if current_tab == AddTab::Folder { "add-vn-tab active" } else { "add-vn-tab" },
                            r#type: "button",
                            role: "tab",
                            tabindex: if current_tab == AddTab::Folder { "0" } else { "-1" },
                            aria_selected: if current_tab == AddTab::Folder { "true" } else { "false" },
                            onclick: move |_| active_tab.set(AddTab::Folder),
                            "Scan folder"
                        }
                        button {
                            id: "add-vn-tab-vndb",
                            class: if current_tab == AddTab::VndbList { "add-vn-tab active" } else { "add-vn-tab" },
                            r#type: "button",
                            role: "tab",
                            tabindex: if current_tab == AddTab::VndbList { "0" } else { "-1" },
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
                                                .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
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
                                        if loaded_result_id.peek().is_some() {
                                            loaded_result_id.set(None);
                                            loaded_released.set(None);
                                            loaded_developer.set(None);
                                            loaded_length_minutes.set(None);
                                            loaded_is_nsfw.set(false);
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
                                compact: true,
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
                                        steam_id_error.set(None);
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
                                    class: if steam_id_error.read().is_some() { "field-invalid" } else { "" },
                                    r#type: "text",
                                    value: "{steam_app_id.read()}",
                                    placeholder: "e.g. 1989270 or Steam URL",
                                    aria_invalid: if steam_id_error.read().is_some() { "true" } else { "false" },
                                    oninput: move |event| {
                                        steam_id_error.set(None);
                                        steam_app_id.set(event.value());
                                    },
                                    onblur: move |_| {
                                        let parsed = crate::launcher::parse_steam_app_id(&steam_app_id.read());
                                        if let Some(id) = parsed {
                                            steam_id_error.set(None);
                                            steam_app_id.set(id.to_string());
                                        }
                                    },
                                }
                                if let Some(ref err_msg) = *steam_id_error.read() {
                                    p { class: "field-error", role: "alert", "{err_msg}" }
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
                                                        .add_filter("Executables", &["exe", "bat", "cmd", "bin", "sh", "AppImage"])
                                                        .add_filter("All files", &["*"])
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
                                span { class: "add-vn-details-title",
                                    ChevronDownIcon { open: false, size: 13, collapsed_right: true }
                                    span { "Tags, description & custom cover" }
                                }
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
                                                            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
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
                                    label { class: "add-vn-field-label", r#for: "add-vn-desc-input", "Description" }
                                    textarea {
                                        id: "add-vn-desc-input",
                                        class: "add-vn-desc-input",
                                        value: "{description_text}",
                                        placeholder: "Optional description",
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
                            onclick: {
                                let titles_for_single = existing_titles.clone();
                                let ids_for_single = existing_vndb_ids.clone();
                                move |_| {
                                    let typed_title = title.read().trim().to_string();
                                    if typed_title.is_empty() {
                                        title_has_error.set(true);
                                        title_error_message.set(Some("A title is required".to_string()));
                                        return;
                                    }
                                    if is_vn_in_library(
                                        &typed_title,
                                        loaded_result_id.read().as_deref(),
                                        None,
                                        &titles_for_single,
                                        &ids_for_single,
                                        &[],
                                    ) {
                                        title_has_error.set(true);
                                        title_error_message.set(Some(format!(
                                            "\"{}\" is already in your library",
                                            typed_title
                                        )));
                                        return;
                                    }
                                    let is_steam_selected = *launch_mode.read() == LaunchMode::Steam;
                                    let final_steam_app_id = if is_steam_selected {
                                        let raw_id = steam_app_id.read();
                                        let parsed = crate::launcher::parse_steam_app_id(&raw_id);
                                        if !raw_id.trim().is_empty() && parsed.is_none() {
                                            steam_id_error.set(Some(
                                                "Invalid Steam App ID. Enter numbers or a store.steampowered.com/app/... URL".to_string(),
                                            ));
                                            return;
                                        }
                                        steam_id_error.set(None);
                                        parsed
                                    } else {
                                        None
                                    };
                                    on_add.call(vec![NewVN {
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
                                        executable_path: if is_steam_selected {
                                            None
                                        } else {
                                            executable_path.read().clone()
                                        },
                                        run_with_locale_emulator: if is_steam_selected {
                                            false
                                        } else {
                                            *run_with_locale_emulator.read()
                                        },
                                        launch_mode: launch_mode.read().clone(),
                                        steam_app_id: final_steam_app_id,
                                        notes: String::new(),
                                    }]);
                                }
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
                                p { "Search VNDB by title or ID." }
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
                                                tags_text.set(top_tags.join(", "));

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
                                                    if let Some(cover_src) = result_cover_url
                                                        .clone()
                                                        .filter(|u| !broken_search_covers.read().contains(u))
                                                    {
                                                        {
                                                            let err_url = cover_src.clone();
                                                            rsx! {
                                                                img {
                                                                    class: "{cover_class}",
                                                                    src: "{cover_src}",
                                                                    alt: "Cover art for {result.title}",
                                                                    draggable: false,
                                                                    onerror: move |_| {
                                                                        broken_search_covers.write().insert(err_url.clone());
                                                                    },
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        div { class: "vndb-result-cover-placeholder", "No cover" }
                                                    }
                                                }
                                                div { class: "vndb-result-body",
                                                    h3 { "{result.title}" }
                                                    if result_year.is_some()
                                                        || result_developer.is_some()
                                                        || result.rating.is_some()
                                                    {
                                                        div { class: "vndb-result-meta",
                                                            if let Some(ref year) = result_year {
                                                                span { "{year}" }
                                                            }
                                                            if let Some(ref dev) = result_developer {
                                                                span { class: "vndb-result-dev", "{dev}" }
                                                            }
                                                            if let Some(rating) = result.rating {
                                                                span {
                                                                    class: "vndb-result-rating",
                                                                    title: "VNDB average rating",
                                                                    "{rating / 10.0:.2}"
                                                                }
                                                            }
                                                        }
                                                    }
                                                    if is_already_added {
                                                        span { class: "vndb-result-status in-library", "In library" }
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
                {
                    let folder_rows = scan_items.read().clone();
                    let folder_has_rows = !folder_rows.is_empty();
                    let folder_selected_count = folder_rows.iter().filter(|i| i.selected && !i.in_library).count();
                    let folder_status_text = scan_status.read().clone();
                    let matching_busy = *scan_is_matching.read();
                    let scan_status_val = (*scan_batch_status.read())
                        .map(|s| s.key())
                        .unwrap_or(NovelStatus::PlanToRead.key())
                        .to_string();
                    let titles_for_browse = existing_titles.clone();
                    let exes_for_browse = existing_executables.clone();
                    let titles_for_scan = existing_titles.clone();
                    let exes_for_scan = existing_executables.clone();
                    let ids_for_match = existing_vndb_ids.clone();
                    let titles_for_match = existing_titles.clone();
                    rsx! {
                        div {
                            class: if folder_has_rows { "add-vn-tab-panel has-results" } else { "add-vn-tab-panel" },
                            role: "tabpanel",
                            form {
                                class: "vndb-search-row",
                                onsubmit: move |evt| {
                                    evt.prevent_default();
                                    let path = scan_folder_path.read().clone();
                                    populate_scan_items(
                                        &path,
                                        &titles_for_scan,
                                        &exes_for_scan,
                                        scan_items,
                                        scan_status,
                                        scan_is_matching,
                                        scan_request_id,
                                    );
                                },
                                input {
                                    class: "vndb-search-input",
                                    r#type: "text",
                                    value: "{scan_folder_path}",
                                    placeholder: "Choose or drop a folder containing visual novels...",
                                    aria_label: "Games folder path",
                                    autocapitalize: "none",
                                    spellcheck: "false",
                                    oninput: move |e| scan_folder_path.set(e.value()),
                                }
                                button {
                                    class: "add-vn-browse-btn",
                                    r#type: "button",
                                    onclick: move |_| {
                                        let titles = titles_for_browse.clone();
                                        let exes = exes_for_browse.clone();
                                        crate::views::spawn_file_dialog(
                                            || rfd::AsyncFileDialog::new().pick_folder(),
                                            move |path| {
                                                let path_str = path.to_string_lossy().to_string();
                                                scan_folder_path.set(path_str.clone());
                                                populate_scan_items(
                                                    &path_str,
                                                    &titles,
                                                    &exes,
                                                    scan_items,
                                                    scan_status,
                                                    scan_is_matching,
                                                    scan_request_id,
                                                );
                                            },
                                        );
                                    },
                                    "Browse"
                                }
                                button {
                                    class: "vndb-search-btn",
                                    r#type: "submit",
                                    "Scan"
                                }
                            }

                            if !folder_has_rows {
                                div { class: "add-vn-tab-empty",
                                    if folder_status_text.is_empty() {
                                        p { "Select or drop a games folder to find installed novels." }
                                    } else {
                                        p { "{folder_status_text}" }
                                    }
                                }
                            } else {
                                div { class: "batch-toolbar",
                                    div { class: "batch-toolbar-left",
                                        button {
                                            class: "batch-link-btn",
                                            r#type: "button",
                                            onclick: move |_| {
                                                for item in scan_items.write().iter_mut() {
                                                    if !item.in_library {
                                                        item.selected = true;
                                                    }
                                                }
                                            },
                                            "Select all"
                                        }
                                        button {
                                            class: "batch-link-btn",
                                            r#type: "button",
                                            onclick: move |_| {
                                                for item in scan_items.write().iter_mut() {
                                                    item.selected = false;
                                                }
                                            },
                                            "Deselect"
                                        }
                                        button {
                                            class: "batch-link-btn",
                                            r#type: "button",
                                            onclick: move |_| {
                                                let next_req = *scan_request_id.peek() + 1;
                                                scan_request_id.set(next_req);
                                                scan_is_matching.set(false);
                                                scan_items.set(Vec::new());
                                                scan_folder_path.set(String::new());
                                                scan_status.set(String::new());
                                            },
                                            "Clear list"
                                        }
                                        if !folder_status_text.is_empty() {
                                            span { class: "batch-status-summary", role: "status", "{folder_status_text}" }
                                        }
                                    }
                                    div { class: "batch-toolbar-right",
                                        button {
                                            class: "add-vn-browse-btn",
                                            r#type: "button",
                                            disabled: matching_busy || folder_selected_count == 0,
                                            onclick: move |_| {
                                                execute_batch_vndb_match(
                                                    scan_items,
                                                    scan_status,
                                                    scan_is_matching,
                                                    scan_request_id,
                                                    titles_for_match.clone(),
                                                    ids_for_match.clone(),
                                                );
                                            },
                                            if matching_busy { "Matching..." } else { "Match VNDB" }
                                        }
                                    }
                                }

                                div { class: "batch-list", role: "list",
                                    for (idx, item) in folder_rows.iter().enumerate() {
                                        {
                                            let row_key = item.key;
                                            let exe_name = Path::new(&item.executable_path)
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("")
                                                .to_string();
                                            let matched_year = item
                                                .vndb_match
                                                .as_ref()
                                                .and_then(|vn| vn.released.as_deref())
                                                .and_then(|d| d.get(..4))
                                                .unwrap_or("");
                                            let matched_dev = item
                                                .vndb_match
                                                .as_ref()
                                                .and_then(|vn| format_vndb_developers(&vn.developers))
                                                .unwrap_or_default();
                                            let row_disabled = item.in_library;
                                            let can_switch = item.vndb_alternatives.len() > 1 && !item.exe_in_library;
                                            let titles_for_title_edit = existing_titles.clone();
                                            rsx! {
                                                div {
                                                    key: "{row_key}",
                                                    class: if row_disabled { "batch-row in-library" } else { "batch-row" },
                                                    role: "listitem",
                                                    input {
                                                        class: "setting-checkbox batch-checkbox",
                                                        r#type: "checkbox",
                                                        checked: item.selected && !row_disabled,
                                                        disabled: row_disabled,
                                                        aria_label: "Include {item.title}",
                                                        onchange: move |e| {
                                                            if let Some(entry) = scan_items.write().get_mut(idx) {
                                                                entry.selected = e.checked();
                                                            }
                                                        },
                                                    }
                                                    div { class: "batch-row-main",
                                                        input {
                                                            class: "batch-title-input",
                                                            value: "{item.title}",
                                                            disabled: item.exe_in_library,
                                                            aria_label: "Title for {item.raw_folder_name}",
                                                            oninput: move |e| {
                                                                let new_val = e.value();
                                                                let title_in_lib = is_vn_in_library(
                                                                    &new_val,
                                                                    None,
                                                                    None,
                                                                    &titles_for_title_edit,
                                                                    &[],
                                                                    &[],
                                                                );
                                                                if let Some(entry) = scan_items.write().get_mut(idx) {
                                                                    entry.title = new_val;
                                                                    entry.vndb_match = None;
                                                                    entry.vndb_alternatives.clear();
                                                                    entry.alternatives_open = false;
                                                                    entry.match_failed = false;
                                                                    entry.in_library = entry.exe_in_library || title_in_lib;
                                                                    entry.selected = !entry.in_library;
                                                                }
                                                            },
                                                        }
                                                        div { class: "batch-row-meta",
                                                            if !exe_name.is_empty() {
                                                                span { "{exe_name}" }
                                                            }
                                                            if item.cover_path.is_some()
                                                                && item
                                                                    .vndb_match
                                                                    .as_ref()
                                                                    .and_then(|m| m.image.as_ref())
                                                                    .is_none()
                                                            {
                                                                span { "Local cover" }
                                                            }
                                                            if !matched_year.is_empty() {
                                                                span { class: "batch-meta-accent", "{matched_year}" }
                                                            }
                                                            if !matched_dev.is_empty() {
                                                                span { class: "batch-meta-accent", "{matched_dev}" }
                                                            }
                                                        }
                                                        if item.alternatives_open && can_switch {
                                                            {
                                                                let current_match_id = item.vndb_match.as_ref().map(|m| m.id.clone());
                                                                let alts = item.vndb_alternatives.clone();
                                                                let titles_check = existing_titles.clone();
                                                                let ids_check = existing_vndb_ids.clone();
                                                                rsx! {
                                                                    div { class: "batch-alt-list", role: "listbox", aria_label: "Alternative VNDB matches",
                                                                        for alt in alts {
                                                                            {
                                                                                let alt_id = alt.id.clone();
                                                                                let alt_title = alt.title.clone();
                                                                                let alt_year = alt.released.as_deref().and_then(|d| d.get(..4)).unwrap_or("");
                                                                                let alt_dev = format_vndb_developers(&alt.developers).unwrap_or_default();
                                                                                let alt_meta = [alt_year.to_string(), alt_dev]
                                                                                    .into_iter()
                                                                                    .filter(|s| !s.is_empty())
                                                                                    .collect::<Vec<_>>()
                                                                                    .join(" / ");
                                                                                let is_current = current_match_id.as_deref() == Some(alt_id.as_str());
                                                                                let alt_in_lib = is_vn_in_library(
                                                                                    &alt_title,
                                                                                    Some(&alt_id),
                                                                                    None,
                                                                                    &titles_check,
                                                                                    &ids_check,
                                                                                    &[],
                                                                                );
                                                                                let alt_for_click = alt.clone();
                                                                                rsx! {
                                                                                    button {
                                                                                        key: "{alt_id}",
                                                                                        class: if is_current { "batch-alt-option active" } else { "batch-alt-option" },
                                                                                        r#type: "button",
                                                                                        role: "option",
                                                                                        aria_selected: is_current,
                                                                                        onclick: move |_| {
                                                                                            if let Some(entry) = scan_items.write().get_mut(idx) {
                                                                                                let already = entry.exe_in_library || alt_in_lib;
                                                                                                entry.title = alt_for_click.title.clone();
                                                                                                entry.vndb_match = Some(alt_for_click.clone());
                                                                                                entry.alternatives_open = false;
                                                                                                entry.match_failed = false;
                                                                                                entry.in_library = already;
                                                                                                entry.selected = !already;
                                                                                            }
                                                                                        },
                                                                                        span { class: "batch-alt-title", "{alt_title}" }
                                                                                        div { class: "batch-alt-right",
                                                                                            if alt_in_lib {
                                                                                                span { class: "batch-alt-in-lib", "In library" }
                                                                                            }
                                                                                            if !alt_meta.is_empty() {
                                                                                                span { class: "batch-alt-meta", "{alt_meta}" }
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
                                                    div { class: "batch-row-right",
                                                        if row_disabled {
                                                            span { class: "batch-state-badge muted", "In library" }
                                                        } else if item.vndb_match.is_some() {
                                                            span { class: "batch-state-badge matched", "VNDB matched" }
                                                        } else if item.match_failed {
                                                            span { class: "batch-state-badge muted", "No VNDB match" }
                                                        }
                                                        if can_switch {
                                                            button {
                                                                class: "batch-alt-toggle",
                                                                r#type: "button",
                                                                aria_expanded: item.alternatives_open,
                                                                onclick: move |_| {
                                                                    if let Some(entry) = scan_items.write().get_mut(idx) {
                                                                        entry.alternatives_open = !entry.alternatives_open;
                                                                    }
                                                                },
                                                                if item.alternatives_open { "Hide" } else { "Switch" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                div { class: "batch-footer",
                                    div { class: "batch-footer-options",
                                        div {
                                            class: "batch-status-dropdown",
                                            title: "Apply status to all selected novels",
                                            Dropdown {
                                                class: "drop-up".to_string(),
                                                options: status_options.clone(),
                                                selected_value: scan_status_val,
                                                on_select: move |val: String| {
                                                    scan_batch_status.set(NovelStatus::from_key(&val));
                                                },
                                            }
                                        }
                                        if cfg!(target_os = "windows") {
                                            label {
                                                class: "checkbox-row",
                                                title: "Launch all selected novels with Locale Emulator",
                                                input {
                                                    class: "setting-checkbox",
                                                    r#type: "checkbox",
                                                    checked: *scan_locale_emulator.read(),
                                                    onchange: move |e| scan_locale_emulator.set(e.checked()),
                                                }
                                                span { "Locale Emulator" }
                                            }
                                        }
                                    }
                                    button {
                                        class: "add-vn-submit-button batch-import-btn",
                                        r#type: "button",
                                        disabled: folder_selected_count == 0 || matching_busy,
                                        onclick: move |_| {
                                            let batch_status = *scan_batch_status.read();
                                            let use_le = *scan_locale_emulator.read();
                                            let payload: Vec<NewVN> = scan_items
                                                .read()
                                                .iter()
                                                .filter(|item| item.selected && !item.in_library && !item.title.trim().is_empty())
                                                .map(|item| {
                                                    if let Some(ref matched) = item.vndb_match {
                                                        let mut new_vn = new_vn_from_vndb_result(
                                                            matched,
                                                            batch_status,
                                                            None,
                                                            String::new(),
                                                        );
                                                        if new_vn.cover_url.is_none()
                                                            && let Some(ref local_cover) = item.cover_path
                                                        {
                                                            new_vn.cover_path = Some(local_cover.clone());
                                                        }
                                                        new_vn.executable_path = Some(item.executable_path.clone());
                                                        new_vn.run_with_locale_emulator = use_le;
                                                        new_vn
                                                    } else {
                                                        NewVN {
                                                            title: item.title.trim().to_string(),
                                                            cover_url: None,
                                                            cover_path: item.cover_path.clone(),
                                                            description: None,
                                                            tags: Vec::new(),
                                                            vndb_id: None,
                                                            released: None,
                                                            developer: None,
                                                            vndb_length_minutes: None,
                                                            status: batch_status,
                                                            rating: None,
                                                            is_nsfw: crate::models::is_nsfw_title(&item.title),
                                                            executable_path: Some(item.executable_path.clone()),
                                                            run_with_locale_emulator: use_le,
                                                            launch_mode: LaunchMode::Native,
                                                            steam_app_id: None,
                                                            notes: String::new(),
                                                        }
                                                    }
                                                })
                                                .collect();
                                            if !payload.is_empty() {
                                                on_add.call(payload);
                                            }
                                        },
                                        "Import {folder_selected_count}"
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                {
                    let rows = vndb_list_rows.read().clone();
                    let rows_total = rows.len();
                    let list_has_rows = !rows.is_empty();
                    let show_list_search = rows_total > 15;
                    let active_filter = vndb_list_filter.read().clone();
                    let active_list_query = vndb_list_debounced_query.read().clone();
                    let visible_indices: Vec<usize> = rows
                        .iter()
                        .enumerate()
                        .filter(|(_, row)| vndb_row_matches_filter(row, &active_filter, &active_list_query))
                        .map(|(i, _)| i)
                        .collect();
                    let visible_total = visible_indices.len();
                    let is_virtual_list = visible_total > 80;
                    let (win_start, win_end) = *vndb_list_window.read();
                    let render_start = if is_virtual_list { win_start.min(visible_total) } else { 0 };
                    let render_end = if is_virtual_list {
                        win_end.clamp(render_start, visible_total)
                    } else {
                        visible_total
                    };
                    let top_spacer_px = if is_virtual_list && render_start > 0 {
                        (render_start * 62).saturating_sub(6)
                    } else {
                        0
                    };
                    let bottom_spacer_px = if is_virtual_list && render_end < visible_total {
                        ((visible_total - render_end) * 62).saturating_sub(6)
                    } else {
                        0
                    };
                    let list_selected_count = visible_indices
                        .iter()
                        .filter(|&&i| rows[i].selected && !rows[i].in_library)
                        .count();
                    let list_loading = *vndb_list_loading.read();
                    let list_status_text = vndb_list_status.read().clone();
                    let mut filter_options = vec![DropdownOption::new("all", "All statuses")];
                    filter_options.extend(
                        NovelStatus::all()
                            .iter()
                            .map(|s| DropdownOption::new(s.key(), s.as_str())),
                    );
                    let titles_for_fetch = existing_titles.clone();
                    let ids_for_fetch = existing_vndb_ids.clone();
                    rsx! {
                        div {
                            class: if list_has_rows { "add-vn-tab-panel has-results" } else { "add-vn-tab-panel" },
                            role: "tabpanel",
                            form {
                                class: "vndb-search-row",
                                onsubmit: move |evt| {
                                    evt.prevent_default();
                                    vndb_list_query.set(String::new());
                                    vndb_list_debounced_query.set(String::new());
                                    vndb_list_window.set((0, 60));
                                    let uid = vndb_list_user_id.read().clone();
                                    let token = vndb_list_token.read().clone();
                                    execute_vndb_list_fetch(
                                        uid,
                                        token,
                                        vndb_list_request_id,
                                        vndb_list_loading,
                                        vndb_list_status,
                                        vndb_list_rows,
                                        titles_for_fetch.clone(),
                                        ids_for_fetch.clone(),
                                    );
                                },
                                input {
                                    class: "vndb-search-input",
                                    r#type: "text",
                                    value: "{vndb_list_user_id}",
                                    placeholder: "VNDB user ID (e.g. u12345)",
                                    aria_label: "VNDB user ID",
                                    autocapitalize: "none",
                                    spellcheck: "false",
                                    oninput: move |e| vndb_list_user_id.set(e.value()),
                                }
                                input {
                                    class: "vndb-search-input",
                                    r#type: "password",
                                    value: "{vndb_list_token}",
                                    placeholder: "Optional private list token",
                                    aria_label: "VNDB API token",
                                    autocomplete: "off",
                                    spellcheck: "false",
                                    oninput: move |e| vndb_list_token.set(e.value()),
                                }
                                button {
                                    class: "vndb-search-btn",
                                    r#type: "submit",
                                    disabled: list_loading,
                                    if list_loading { "Fetching..." } else { "Fetch list" }
                                }
                            }

                            if !list_has_rows {
                                div { class: "add-vn-tab-empty",
                                    if list_status_text.is_empty() {
                                        p { "Enter a VNDB user ID or profile URL to load a list." }
                                    } else {
                                        p { "{list_status_text}" }
                                    }
                                }
                            } else {
                                div { class: "batch-toolbar",
                                    div { class: "batch-toolbar-left",
                                        button {
                                            class: "batch-link-btn",
                                            r#type: "button",
                                            onclick: {
                                                let vis = visible_indices.clone();
                                                move |_| {
                                                    let mut guard = vndb_list_rows.write();
                                                    for &idx in &vis {
                                                        if let Some(row) = guard.get_mut(idx)
                                                            && !row.in_library
                                                        {
                                                            row.selected = true;
                                                        }
                                                    }
                                                }
                                            },
                                            "Select all"
                                        }
                                        button {
                                            class: "batch-link-btn",
                                            r#type: "button",
                                            onclick: {
                                                let vis = visible_indices.clone();
                                                move |_| {
                                                    let mut guard = vndb_list_rows.write();
                                                    for &idx in &vis {
                                                        if let Some(row) = guard.get_mut(idx) {
                                                            row.selected = false;
                                                        }
                                                    }
                                                }
                                            },
                                            "Clear"
                                        }
                                        if !list_status_text.is_empty() {
                                            span { class: "batch-status-summary", role: "status", "{list_status_text}" }
                                        }
                                    }
                                    div { class: "batch-toolbar-right",
                                        if show_list_search {
                                            input {
                                                class: "batch-filter-search",
                                                r#type: "search",
                                                value: "{vndb_list_query}",
                                                placeholder: "Filter titles...",
                                                aria_label: "Filter fetched VNDB list",
                                                oninput: move |e| {
                                                    let val = e.value();
                                                    vndb_list_query.set(val.clone());
                                                    let token = *vndb_list_debounce_token.peek() + 1;
                                                    vndb_list_debounce_token.set(token);
                                                    if val.trim().is_empty() || rows_total <= 150 {
                                                        vndb_list_debounced_query.set(val);
                                                        vndb_list_window.set((0, 60));
                                                        let _ = document::eval("const el = document.getElementById('vndb-batch-list'); if (el) el.scrollTop = 0; window.__yakataRefreshVndbListWindow?.();");
                                                    } else {
                                                        spawn(async move {
                                                            tokio::time::sleep(std::time::Duration::from_millis(140)).await;
                                                            if *vndb_list_debounce_token.peek() == token {
                                                                vndb_list_debounced_query.set(val);
                                                                vndb_list_window.set((0, 60));
                                                                let _ = document::eval("const el = document.getElementById('vndb-batch-list'); if (el) el.scrollTop = 0; window.__yakataRefreshVndbListWindow?.();");
                                                            }
                                                        });
                                                    }
                                                },
                                            }
                                        }
                                        div { class: "batch-filter-dropdown",
                                            Dropdown {
                                                options: filter_options,
                                                selected_value: active_filter.clone(),
                                                on_select: move |val: String| {
                                                    vndb_list_filter.set(val);
                                                    vndb_list_window.set((0, 60));
                                                    let _ = document::eval("const el = document.getElementById('vndb-batch-list'); if (el) el.scrollTop = 0; window.__yakataRefreshVndbListWindow?.();");
                                                },
                                            }
                                        }
                                    }
                                }

                                div {
                                    id: "vndb-batch-list",
                                    class: if is_virtual_list { "batch-list virtualized" } else { "batch-list" },
                                    role: "list",
                                    "data-virtual": if is_virtual_list { "1" } else { "0" },
                                    "data-total": "{visible_total}",
                                    onmounted: move |_| {
                                        let _ = document::eval("window.__yakataRefreshVndbListWindow?.();");
                                    },
                                    if top_spacer_px > 0 {
                                        div {
                                            class: "batch-list-spacer",
                                            style: "height: {top_spacer_px}px;",
                                            "aria-hidden": "true",
                                        }
                                    }
                                    for idx in visible_indices[render_start..render_end].iter().copied() {
                                        {
                                            let row = &rows[idx];
                                            let vn_id = row.vn.id.clone();
                                            let year = row.vn.released.as_deref().and_then(|d| d.get(..4)).unwrap_or("");
                                            let dev = format_vndb_developers(&row.vn.developers).unwrap_or_default();
                                            let status_label = row.status.map(|s| s.as_str());
                                            let row_disabled = row.in_library;
                                            rsx! {
                                                label {
                                                    key: "{vn_id}",
                                                    class: if row_disabled { "batch-row in-library" } else { "batch-row clickable" },
                                                    role: "listitem",
                                                    input {
                                                        class: "setting-checkbox batch-checkbox",
                                                        r#type: "checkbox",
                                                        checked: row.selected && !row_disabled,
                                                        disabled: row_disabled,
                                                        onchange: move |e| {
                                                            if let Some(entry) = vndb_list_rows.write().get_mut(idx) {
                                                                entry.selected = e.checked();
                                                            }
                                                        },
                                                    }
                                                    div { class: "batch-row-main",
                                                        span { class: "batch-row-title", "{row.vn.title}" }
                                                        if !year.is_empty() || !dev.is_empty() {
                                                            div { class: "batch-row-meta",
                                                                if !year.is_empty() {
                                                                    span { "{year}" }
                                                                }
                                                                if !dev.is_empty() {
                                                                    span { "{dev}" }
                                                                }
                                                            }
                                                        }
                                                    }
                                                    div { class: "batch-row-right",
                                                        if let Some(score) = row.rating {
                                                            span { class: "batch-score-chip",
                                                                ScoreCrystalBadgeIcon { size: 12 }
                                                                span { "{score}" }
                                                            }
                                                        }
                                                        if let Some(label) = status_label {
                                                            span { class: "batch-state-badge", "{label}" }
                                                        }
                                                        if row_disabled {
                                                            span { class: "batch-state-badge muted", "In library" }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if bottom_spacer_px > 0 {
                                        div {
                                            class: "batch-list-spacer",
                                            style: "height: {bottom_spacer_px}px;",
                                            "aria-hidden": "true",
                                        }
                                    }
                                }

                                div { class: "batch-footer",
                                    span { class: "batch-footer-hint", "{visible_indices.len()} shown" }
                                    button {
                                        class: "add-vn-submit-button batch-import-btn",
                                        r#type: "button",
                                        disabled: list_selected_count == 0 || list_loading,
                                        onclick: move |_| {
                                            let vis = visible_indices.clone();
                                            let guard = vndb_list_rows.read();
                                            let payload: Vec<NewVN> = vis
                                                .into_iter()
                                                .filter_map(|i| guard.get(i))
                                                .filter(|row| row.selected && !row.in_library)
                                                .map(|row| {
                                                    new_vn_from_vndb_result(
                                                        &row.vn,
                                                        row.status,
                                                        row.rating,
                                                        row.notes.clone(),
                                                    )
                                                })
                                                .collect();
                                            if !payload.is_empty() {
                                                on_add.call(payload);
                                            }
                                        },
                                        "Import {list_selected_count}"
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

fn is_vn_in_library(
    title: &str,
    vndb_id: Option<&str>,
    executable_path: Option<&str>,
    existing_titles: &[String],
    existing_vndb_ids: &[String],
    existing_executables: &[String],
) -> bool {
    let trimmed_title = title.trim();
    if !trimmed_title.is_empty()
        && existing_titles
            .iter()
            .any(|t| t.trim().eq_ignore_ascii_case(trimmed_title))
    {
        return true;
    }
    if let Some(id) = vndb_id
        && existing_vndb_ids.iter().any(|existing| existing.eq_ignore_ascii_case(id))
    {
        return true;
    }
    if let Some(exe) = executable_path {
        let trimmed_exe = exe.trim();
        if !trimmed_exe.is_empty()
            && existing_executables
                .iter()
                .any(|existing| existing.trim().eq_ignore_ascii_case(trimmed_exe))
        {
            return true;
        }
    }
    false
}

fn new_vn_from_vndb_result(
    result: &VndbSearchResult,
    status: Option<NovelStatus>,
    rating: Option<u8>,
    notes: String,
) -> NewVN {
    let is_nsfw = is_vndb_result_nsfw(result);
    NewVN {
        title: result.title.clone(),
        cover_url: result.image.as_ref().and_then(|img| img.url.clone()),
        cover_path: None,
        description: result
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        tags: crate::vndb::filter_vndb_tags(&result.tags, is_nsfw),
        vndb_id: Some(result.id.clone()),
        released: result.released.clone(),
        developer: format_vndb_developers(&result.developers),
        vndb_length_minutes: result.length_minutes,
        status,
        rating,
        is_nsfw,
        executable_path: None,
        run_with_locale_emulator: false,
        launch_mode: LaunchMode::Native,
        steam_app_id: None,
        notes,
    }
}

fn vndb_row_matches_filter(row: &VndbListRow, filter_key: &str, query: &str) -> bool {
    let status_ok = filter_key == "all"
        || row
            .status
            .is_some_and(|status| status.key() == filter_key);
    if !status_ok {
        return false;
    }
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return true;
    }
    if row.vn.title.to_ascii_lowercase().contains(&needle) {
        return true;
    }
    if row
        .vn
        .developers
        .iter()
        .any(|dev| dev.name.to_ascii_lowercase().contains(&needle))
    {
        return true;
    }
    row.vn
        .released
        .as_deref()
        .is_some_and(|rel| rel.contains(&needle))
}

#[allow(clippy::too_many_arguments)]
fn apply_dropped_payload(
    payload: PendingAddPayload,
    prefer_folder_tab: bool,
    existing_titles: &[String],
    existing_executables: &[String],
    mut active_tab: Signal<AddTab>,
    mut launch_mode: Signal<LaunchMode>,
    mut cover_path: Signal<Option<String>>,
    mut cover_url: Signal<Option<String>>,
    mut executable_path: Signal<Option<String>>,
    mut title: Signal<String>,
    mut vndb_query: Signal<String>,
    mut title_has_error: Signal<bool>,
    mut title_error_message: Signal<Option<String>>,
    search_request_id: Signal<u64>,
    search_message: Signal<String>,
    search_results: Signal<Vec<VndbSearchResult>>,
    loaded_result_id: Signal<Option<String>>,
    vndb_sort: Signal<VndbSortOrder>,
    sort_reverse: Signal<bool>,
    scan_folder_path: Signal<String>,
    scan_items: Signal<Vec<ScanFolderItem>>,
    scan_status: Signal<String>,
    scan_is_matching: Signal<bool>,
    scan_request_id: Signal<u64>,
) {
    let source_count = payload.folder_paths.len() + payload.executable_paths.len();

    if source_count == 0 {
        if let Some(cover) = payload.cover_path {
            cover_path.set(Some(cover));
            cover_url.set(None);
            active_tab.set(AddTab::Single);
        }
        return;
    }

    if prefer_folder_tab || source_count > 1 {
        active_tab.set(AddTab::Folder);
        let next_dir = infer_drop_folder_display(&payload.folder_paths, &payload.executable_paths);
        let appending = !scan_items.peek().is_empty();
        let added = populate_scan_items_from_sources(
            &payload.folder_paths,
            &payload.executable_paths,
            appending,
            existing_titles,
            existing_executables,
            scan_items,
            scan_status,
            scan_is_matching,
            scan_request_id,
        );
        update_scan_folder_path_after_drop(scan_folder_path, &next_dir, appending, added);
        return;
    }

    if let Some(cover) = payload.cover_path {
        cover_path.set(Some(cover));
        cover_url.set(None);
    }

    if let Some(exe) = payload.executable_paths.into_iter().next() {
        if *launch_mode.peek() == LaunchMode::Steam {
            launch_mode.set(LaunchMode::Native);
        }
        executable_path.set(Some(exe.clone()));
        if cover_path.peek().is_none()
            && let Some(parent) = Path::new(&exe).parent()
            && let Some(cover) = find_cover_image_in_folder(parent)
        {
            cover_path.set(Some(cover.to_string_lossy().to_string()));
            cover_url.set(None);
        }
        active_tab.set(AddTab::Single);
        if let Some(inferred) = infer_title_from_executable_path(&exe) {
            title.set(inferred.clone());
            vndb_query.set(inferred.clone());
            title_has_error.set(false);
            title_error_message.set(None);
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
        return;
    }

    if let Some(folder) = payload.folder_paths.into_iter().next() {
        let path = Path::new(&folder);
        if !prefer_folder_tab && let Some(exe) = find_primary_executable_in_folder(path) {
            if *launch_mode.peek() == LaunchMode::Steam {
                launch_mode.set(LaunchMode::Native);
            }
            let exe_str = exe.to_string_lossy().to_string();
            executable_path.set(Some(exe_str.clone()));
            if cover_path.peek().is_none()
                && let Some(cover) = find_cover_image_in_folder(path)
            {
                cover_path.set(Some(cover.to_string_lossy().to_string()));
                cover_url.set(None);
            }
            active_tab.set(AddTab::Single);
            if let Some(inferred) = infer_title_from_executable_path(&exe_str) {
                title.set(inferred.clone());
                vndb_query.set(inferred.clone());
                title_has_error.set(false);
                title_error_message.set(None);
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
            active_tab.set(AddTab::Folder);
            let appending = !scan_items.peek().is_empty();
            let added = populate_scan_items_from_sources(
                std::slice::from_ref(&folder),
                &[],
                appending,
                existing_titles,
                existing_executables,
                scan_items,
                scan_status,
                scan_is_matching,
                scan_request_id,
            );
            update_scan_folder_path_after_drop(scan_folder_path, &folder, appending, added);
        }
    }
}

fn normalize_exe_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

fn infer_drop_folder_display(folders: &[String], executables: &[String]) -> String {
    if folders.len() == 1 && executables.is_empty() {
        let dir = Path::new(&folders[0]);
        if dir.is_dir() && find_primary_executable_in_folder(dir).is_none() {
            return folders[0].clone();
        }
    }
    folders
        .first()
        .or_else(|| executables.first())
        .and_then(|p| Path::new(p).parent())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn update_scan_folder_path_after_drop(
    mut scan_folder_path: Signal<String>,
    next_dir: &str,
    appending: bool,
    added: usize,
) {
    if !appending {
        scan_folder_path.set(next_dir.to_string());
    } else if added > 0 {
        let current_dir = scan_folder_path.peek().trim().to_string();
        if !current_dir.is_empty()
            && !next_dir.is_empty()
            && normalize_exe_key(&current_dir) != normalize_exe_key(next_dir)
        {
            scan_folder_path.set(String::new());
        }
    }
}

fn append_scanned_entries(
    existing_items: &mut Vec<ScanFolderItem>,
    scanned: Vec<ScannedGameFolder>,
    existing_titles: &[String],
    existing_executables: &[String],
) -> usize {
    let mut seen_exes: HashSet<String> = existing_items
        .iter()
        .map(|item| normalize_exe_key(&item.executable_path))
        .collect();
    let mut seen_titles: HashSet<String> = existing_items
        .iter()
        .map(|item| item.title.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    let mut next_key = existing_items
        .iter()
        .map(|item| item.key)
        .max()
        .map_or(0, |k| k + 1);
    let mut added = 0usize;

    for entry in scanned {
        let normalized_exe = normalize_exe_key(&entry.executable_path);
        if !seen_exes.insert(normalized_exe) {
            continue;
        }
        let cleaned = clean_folder_title(&entry.raw_folder_name);
        let display_title = if cleaned.is_empty() {
            entry.raw_folder_name.clone()
        } else {
            cleaned
        };
        let normalized_title = display_title.trim().to_lowercase();
        if !normalized_title.is_empty() && !seen_titles.insert(normalized_title) {
            continue;
        }
        let exe_in_library = is_vn_in_library(
            "",
            None,
            Some(&entry.executable_path),
            &[],
            &[],
            existing_executables,
        );
        let already = exe_in_library
            || is_vn_in_library(
                &display_title,
                None,
                None,
                existing_titles,
                &[],
                &[],
            );
        existing_items.push(ScanFolderItem {
            key: next_key,
            title: display_title,
            raw_folder_name: entry.raw_folder_name,
            executable_path: entry.executable_path,
            cover_path: entry.cover_path,
            selected: !already,
            exe_in_library,
            in_library: already,
            vndb_match: None,
            vndb_alternatives: Vec::new(),
            alternatives_open: false,
            match_failed: false,
        });
        next_key += 1;
        added += 1;
    }

    added
}

#[allow(clippy::too_many_arguments)]
fn populate_scan_items_from_sources(
    folders: &[String],
    executables: &[String],
    append: bool,
    existing_titles: &[String],
    existing_executables: &[String],
    mut scan_items: Signal<Vec<ScanFolderItem>>,
    mut scan_status: Signal<String>,
    mut scan_is_matching: Signal<bool>,
    mut scan_request_id: Signal<u64>,
) -> usize {
    let mut scanned = Vec::new();
    for folder_str in folders {
        let dir = Path::new(folder_str);
        if !dir.is_dir() {
            continue;
        }
        if let Some(exe) = find_primary_executable_in_folder(dir) {
            let raw_name = dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(folder_str.as_str())
                .to_string();
            let cover_path =
                find_cover_image_in_folder(dir).map(|p| p.to_string_lossy().to_string());
            scanned.push(ScannedGameFolder {
                raw_folder_name: raw_name,
                executable_path: exe.to_string_lossy().to_string(),
                cover_path,
            });
        } else {
            scanned.extend(scan_game_folders(dir));
        }
    }

    for exe_str in executables {
        let exe_path = Path::new(exe_str);
        if !exe_path.is_file() {
            continue;
        }
        let raw_name = infer_raw_folder_name_from_exe(exe_str).unwrap_or_else(|| {
            exe_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled")
                .to_string()
        });
        let parent_dir = exe_path.parent();
        let cover_path = parent_dir
            .and_then(find_cover_image_in_folder)
            .map(|p| p.to_string_lossy().to_string());
        scanned.push(ScannedGameFolder {
            raw_folder_name: raw_name,
            executable_path: exe_str.clone(),
            cover_path,
        });
    }

    if scanned.is_empty() {
        if !append {
            let next_req = *scan_request_id.peek() + 1;
            scan_request_id.set(next_req);
            scan_is_matching.set(false);
            scan_items.set(Vec::new());
        }
        scan_status.set("No game executables found in dropped items.".to_string());
        return 0;
    }

    if append {
        let mut guard = scan_items.write();
        let added = append_scanned_entries(&mut guard, scanned, existing_titles, existing_executables);
        let total = guard.len();
        let in_lib_count = guard.iter().filter(|item| item.in_library).count();
        drop(guard);

        if added == 0 {
            scan_status.set("Dropped items are already in the list.".to_string());
            return 0;
        }

        let next_req = *scan_request_id.peek() + 1;
        scan_request_id.set(next_req);
        scan_is_matching.set(false);
        if in_lib_count > 0 {
            scan_status.set(format!("+{added} added ({total} total, {in_lib_count} in library)"));
        } else {
            scan_status.set(format!("+{added} added ({total} total)"));
        }
        return added;
    }

    let next_req = *scan_request_id.peek() + 1;
    scan_request_id.set(next_req);
    scan_is_matching.set(false);

    let mut items = Vec::with_capacity(scanned.len());
    let added = append_scanned_entries(&mut items, scanned, existing_titles, existing_executables);
    let total = items.len();
    let in_lib_count = items.iter().filter(|item| item.in_library).count();
    scan_items.set(items);
    if in_lib_count > 0 {
        scan_status.set(format!("{total} found ({in_lib_count} in library)"));
    } else {
        scan_status.set(format!("{total} found"));
    }
    added
}

fn populate_scan_items(
    folder_path: &str,
    existing_titles: &[String],
    existing_executables: &[String],
    mut scan_items: Signal<Vec<ScanFolderItem>>,
    mut scan_status: Signal<String>,
    mut scan_is_matching: Signal<bool>,
    mut scan_request_id: Signal<u64>,
) {
    let next_req = *scan_request_id.peek() + 1;
    scan_request_id.set(next_req);
    scan_is_matching.set(false);

    let trimmed = folder_path.trim();
    if trimmed.is_empty() {
        scan_items.set(Vec::new());
        scan_status.set("Choose or drop a folder first.".to_string());
        return;
    }

    let path = Path::new(trimmed);
    if !path.is_dir() {
        scan_items.set(Vec::new());
        scan_status.set("Selected path is not a folder.".to_string());
        return;
    }

    let scanned = scan_game_folders(path);
    if scanned.is_empty() {
        scan_items.set(Vec::new());
        scan_status.set("No game executables found in subfolders.".to_string());
        return;
    }

    let mut items = Vec::with_capacity(scanned.len());
    append_scanned_entries(&mut items, scanned, existing_titles, existing_executables);
    let total = items.len();
    let in_lib_count = items.iter().filter(|item| item.in_library).count();
    scan_items.set(items);
    if in_lib_count > 0 {
        scan_status.set(format!("{total} found ({in_lib_count} in library)"));
    } else {
        scan_status.set(format!("{total} found"));
    }
}

fn execute_batch_vndb_match(
    mut scan_items: Signal<Vec<ScanFolderItem>>,
    mut scan_status: Signal<String>,
    mut scan_is_matching: Signal<bool>,
    mut scan_request_id: Signal<u64>,
    existing_titles: Vec<String>,
    existing_vndb_ids: Vec<String>,
) {
    let targets: Vec<(usize, String, String)> = scan_items
        .read()
        .iter()
        .enumerate()
        .filter(|(_, item)| item.selected && !item.in_library && item.vndb_match.is_none() && !item.title.trim().is_empty())
        .map(|(i, item)| (i, item.title.trim().to_string(), item.raw_folder_name.clone()))
        .collect();

    if targets.is_empty() {
        scan_status.set("All selected entries are already matched.".to_string());
        return;
    }

    let req_id = {
        let next = *scan_request_id.read() + 1;
        scan_request_id.set(next);
        next
    };
    scan_is_matching.set(true);

    spawn(async move {
        let total = targets.len();
        let mut matched_count = 0usize;

        for (step, (idx, query, raw_folder_name)) in targets.into_iter().enumerate() {
            if *scan_request_id.read() != req_id {
                return;
            }
            if step > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                if *scan_request_id.read() != req_id {
                    return;
                }
            }
            scan_status.set(format!("Matching {} / {total} on VNDB...", step + 1));

            let candidates = folder_search_candidates(&query, &raw_folder_name);
            let res = search_vns_ranked_matches(&candidates, 5).await;
            if *scan_request_id.read() != req_id {
                return;
            }

            match res {
                Ok(mut matches) if !matches.is_empty() => {
                    let best = matches.remove(0);
                    let mut all_options = Vec::with_capacity(matches.len() + 1);
                    all_options.push(best.clone());
                    all_options.extend(matches);

                    let already = is_vn_in_library(
                        &best.title,
                        Some(&best.id),
                        None,
                        &existing_titles,
                        &existing_vndb_ids,
                        &[],
                    );
                    let mut guard = scan_items.write();
                    let dup_in_queue = guard.iter().enumerate().any(|(other_idx, other)| {
                        other_idx != idx
                            && other.selected
                            && (other.title.trim().eq_ignore_ascii_case(best.title.trim())
                                || other
                                    .vndb_match
                                    .as_ref()
                                    .is_some_and(|m| m.id.eq_ignore_ascii_case(&best.id)))
                    });
                    if let Some(entry) = guard.get_mut(idx) {
                        let final_already = entry.exe_in_library || already;
                        entry.title = best.title.clone();
                        entry.vndb_match = Some(best);
                        entry.vndb_alternatives = all_options;
                        entry.alternatives_open = false;
                        entry.match_failed = false;
                        entry.in_library = final_already;
                        entry.selected = !final_already && !dup_in_queue;
                        matched_count += 1;
                    }
                }
                Err(VndbMatchError::RateLimited) => {
                    scan_is_matching.set(false);
                    scan_status.set("VNDB rate limit reached. Try again in a moment.".to_string());
                    return;
                }
                Ok(_) | Err(VndbMatchError::Request(_)) => {
                    if let Some(entry) = scan_items.write().get_mut(idx) {
                        entry.match_failed = true;
                    }
                }
            }
        }

        scan_is_matching.set(false);
        scan_status.set(format!("Matched {matched_count} of {total} on VNDB"));
    });
}

#[allow(clippy::too_many_arguments)]
fn execute_vndb_list_fetch(
    user_id: String,
    token: String,
    mut vndb_list_request_id: Signal<u64>,
    mut vndb_list_loading: Signal<bool>,
    mut vndb_list_status: Signal<String>,
    mut vndb_list_rows: Signal<Vec<VndbListRow>>,
    existing_titles: Vec<String>,
    existing_vndb_ids: Vec<String>,
) {
    let req_id = {
        let next = *vndb_list_request_id.read() + 1;
        vndb_list_request_id.set(next);
        next
    };
    vndb_list_loading.set(true);
    vndb_list_status.set("Fetching VNDB list...".to_string());

    spawn(async move {
        let token_opt = if token.trim().is_empty() {
            None
        } else {
            Some(token)
        };
        let res = fetch_user_list(user_id, token_opt).await;
        if *vndb_list_request_id.read() != req_id {
            return;
        }
        vndb_list_loading.set(false);

        match res {
            Ok((entries, truncated)) => {
                let mut rows = Vec::new();
                let mut new_count = 0usize;
                for entry in entries {
                    if has_vndb_blacklist_label(&entry.labels) {
                        continue;
                    }
                    let Some(vn) = entry.vn else {
                        continue;
                    };
                    let in_lib = is_vn_in_library(
                        &vn.title,
                        Some(&vn.id),
                        None,
                        &existing_titles,
                        &existing_vndb_ids,
                        &[],
                    );
                    if !in_lib {
                        new_count += 1;
                    }
                    rows.push(VndbListRow {
                        status: map_vndb_labels_to_status(&entry.labels),
                        rating: map_vndb_vote_to_rating(entry.vote),
                        notes: entry.notes.unwrap_or_default().trim().to_string(),
                        selected: !in_lib,
                        in_library: in_lib,
                        vn,
                    });
                }
                if rows.is_empty() {
                    vndb_list_status.set("No visual novel entries found in this VNDB list.".to_string());
                } else if truncated {
                    vndb_list_status.set(format!("{} loaded ({new_count} new, capped at 2000)", rows.len()));
                } else {
                    vndb_list_status.set(format!("{} loaded ({new_count} new)", rows.len()));
                }
                vndb_list_rows.set(rows);
            }
            Err(error) => {
                vndb_list_rows.set(Vec::new());
                vndb_list_status.set(error);
            }
        }
    });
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

fn infer_raw_folder_name_from_exe(path_str: &str) -> Option<String> {
    let path = std::path::Path::new(path_str);
    let mut current = path.parent();
    let skip_names = [
        "bin", "binaries", "game", "games", "system", "win32", "win64", "release", "data", "x86", "x64",
        "windowsnoeditor", "content", "app", "engine",
    ];
    while let Some(parent) = current {
        let name = parent.file_name()?.to_string_lossy();
        if !skip_names.contains(&name.to_lowercase().as_str()) && !name.trim().is_empty() {
            return Some(name.to_string());
        }
        current = parent.parent();
    }
    None
}

fn infer_title_from_executable_path(path_str: &str) -> Option<String> {
    let raw = infer_raw_folder_name_from_exe(path_str)?;
    let cleaned = clean_folder_title(&raw);
    if !cleaned.is_empty() {
        Some(cleaned)
    } else {
        None
    }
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

fn split_word_boundaries(input: &str, split_camel: bool) -> String {
    let chars: Vec<char> = input.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(n + 8);
    let mut alpha_run = 0usize;

    for i in 0..n {
        let curr = chars[i];
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        let next = chars.get(i + 1).copied();

        let insert_space = match prev {
            Some(p) if split_camel && p.is_lowercase() && curr.is_uppercase() => true,
            Some(p)
                if split_camel
                    && p.is_uppercase()
                    && curr.is_uppercase()
                    && next.is_some_and(char::is_lowercase) =>
            {
                true
            }
            Some(p) if p.is_alphabetic() && curr.is_ascii_digit() && alpha_run >= 2 => true,
            _ => false,
        };

        if insert_space {
            out.push(' ');
            alpha_run = 0;
        }

        out.push(curr);
        if curr.is_alphabetic() {
            alpha_run += 1;
        } else {
            alpha_run = 0;
        }
    }

    out
}

fn is_leading_noise_token(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "rus" | "ru" | "eng" | "jpn" | "cn" | "chs" | "cht"
    )
}

fn is_trailing_noise_token(tok: &str) -> bool {
    is_version_token(tok)
        || matches!(
            tok.to_ascii_lowercase().as_str(),
            "pc" | "win"
                | "windows"
                | "rus"
                | "ru"
                | "en"
                | "eng"
                | "jp"
                | "jpn"
                | "cn"
                | "chs"
                | "cht"
                | "repack"
                | "gog"
                | "steam"
                | "portable"
                | "rip"
                | "dlc"
                | "patch"
                | "uncensored"
                | "censored"
                | "multilang"
                | "multi"
                | "anniversary"
                | "10th"
                | "15th"
                | "20th"
                | "25th"
                | "30th"
                | "remastered"
                | "hd"
                | "ver"
        )
}

fn clean_folder_title_with_split(name: &str, split_camel: bool) -> String {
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

    s = split_word_boundaries(&s, split_camel);

    let mut tokens: Vec<&str> = s.split_whitespace().collect();
    while tokens.len() > 1 && is_leading_noise_token(tokens[0]) {
        tokens.remove(0);
    }

    let mut removed_trailing = false;
    while tokens.len() > 1 {
        let last = tokens[tokens.len() - 1];
        if last == "-" && removed_trailing {
            tokens.pop();
            continue;
        }
        if last.eq_ignore_ascii_case("edition")
            && matches!(
                tokens[tokens.len() - 2].to_ascii_lowercase().as_str(),
                "10th"
                    | "15th"
                    | "20th"
                    | "25th"
                    | "30th"
                    | "anniversary"
                    | "complete"
                    | "deluxe"
                    | "definitive"
                    | "ultimate"
                    | "hd"
                    | "steam"
                    | "gog"
                    | "special"
                    | "collectors"
            )
        {
            tokens.pop();
            removed_trailing = true;
            continue;
        }
        if is_trailing_noise_token(last) {
            tokens.pop();
            removed_trailing = true;
        } else {
            break;
        }
    }

    tokens.join(" ")
}

fn clean_folder_title(name: &str) -> String {
    clean_folder_title_with_split(name, true)
}

pub(crate) fn folder_search_candidates(title: &str, raw_folder_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push_unique = |cand: String| {
        let trimmed = cand.trim().to_string();
        if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
            out.push(trimmed);
        }
    };

    push_unique(title.to_string());
    if !raw_folder_name.trim().is_empty() {
        push_unique(clean_folder_title_with_split(raw_folder_name, false));
        push_unique(clean_folder_title_with_split(raw_folder_name, true));
    }

    for sep in [" - ", " ~ ", ": "] {
        if let Some((prefix, _)) = title.split_once(sep)
            && prefix.trim().len() >= 3
        {
            push_unique(prefix.trim().to_string());
            break;
        }
    }

    out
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
        assert_eq!(clean_folder_title("SubaHibi10th"), "Suba Hibi");
        assert_eq!(
            clean_folder_title("TheHouseInFataMorganaPC_RUS_EN_1.0"),
            "The House In Fata Morgana"
        );
        assert_eq!(
            clean_folder_title("Rus Black Souls II (+3 DLC)"),
            "Black Souls II"
        );
        assert_eq!(clean_folder_title("HENPRI"), "HENPRI");
    }

    #[test]
    fn test_folder_search_candidates_includes_unsplit_alias() {
        let cands = folder_search_candidates("Suba Hibi", "SubaHibi10th");
        assert_eq!(cands, vec!["Suba Hibi", "SubaHibi"]);
    }

    #[test]
    fn test_is_vn_in_library_matches_title_id_or_executable() {
        let titles = vec!["Fata Morgana no Yakata".to_string()];
        let ids = vec!["v12402".to_string()];
        let exes = vec![r"D:\VN\Fata\Fata.exe".to_string()];

        assert!(is_vn_in_library("  fata morgana no yakata ", None, None, &titles, &ids, &exes));
        assert!(is_vn_in_library("Unrelated", Some("V12402"), None, &titles, &ids, &exes));
        assert!(is_vn_in_library(
            "Unrelated",
            None,
            Some(r"d:\vn\fata\fata.exe"),
            &titles,
            &ids,
            &exes
        ));
        assert!(!is_vn_in_library("Subahibi", Some("v3144"), None, &titles, &ids, &exes));
    }

    #[test]
    fn test_new_vn_from_vndb_result_copies_metadata_and_notes() {
        let res = VndbSearchResult {
            id: "v17".to_string(),
            title: "Ever17".to_string(),
            titles: Vec::new(),
            aliases: Vec::new(),
            image: None,
            description: Some("  Underwater park mystery.  ".to_string()),
            released: Some("2002-08-29".to_string()),
            rating: Some(85.0),
            votecount: 0,
            length_minutes: Some(2700),
            developers: vec![crate::vndb::VndbDeveloper {
                name: "KID".to_string(),
            }],
            tags: Vec::new(),
        };
        let built = new_vn_from_vndb_result(
            &res,
            Some(NovelStatus::Completed),
            Some(9),
            "True route done".to_string(),
        );
        assert_eq!(built.title, "Ever17");
        assert_eq!(built.vndb_id.as_deref(), Some("v17"));
        assert_eq!(built.developer.as_deref(), Some("KID"));
        assert_eq!(built.vndb_length_minutes, Some(2700));
        assert_eq!(built.status, Some(NovelStatus::Completed));
        assert_eq!(built.rating, Some(9));
        assert_eq!(built.description.as_deref(), Some("Underwater park mystery."));
        assert_eq!(built.notes, "True route done");
    }

    #[test]
    fn test_append_scanned_entries_preserves_existing_and_deduplicates() {
        let mut items = Vec::new();
        let first_added = append_scanned_entries(
            &mut items,
            vec![ScannedGameFolder {
                raw_folder_name: "SubaHibi".to_string(),
                executable_path: r"C:\Games\SubaHibi\BGI.exe".to_string(),
                cover_path: None,
            }],
            &[],
            &[],
        );
        assert_eq!(first_added, 1);
        items[0].title = "Subarashiki Hibi".to_string();

        let second_added = append_scanned_entries(
            &mut items,
            vec![
                ScannedGameFolder {
                    raw_folder_name: "SubaHibi".to_string(),
                    executable_path: "c:/games/subahibi/bgi.exe".to_string(),
                    cover_path: None,
                },
                ScannedGameFolder {
                    raw_folder_name: "Sweetest Monster_v18.10.02".to_string(),
                    executable_path: r"C:\Games\Sweetest Monster_v18.10.02\Sweetest Monster.exe"
                        .to_string(),
                    cover_path: None,
                },
                ScannedGameFolder {
                    raw_folder_name: "Sweetest Monster".to_string(),
                    executable_path: r"E:\Games\Sweetest Monster\Sweetest Monster.exe".to_string(),
                    cover_path: None,
                },
                ScannedGameFolder {
                    raw_folder_name: "Umineko".to_string(),
                    executable_path: r"D:\Games\Umineko\onscripter-ru.exe".to_string(),
                    cover_path: None,
                },
            ],
            &[],
            &[],
        );
        assert_eq!(second_added, 2);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].title, "Subarashiki Hibi");
        assert_eq!(items[0].key, 0);
        assert_eq!(items[1].key, 1);
        assert_eq!(items[1].title, "Sweetest Monster");
        assert_eq!(items[2].key, 2);
        assert_eq!(items[2].title, "Umineko");
    }
}
