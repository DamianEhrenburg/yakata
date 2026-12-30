use crate::models::{LaunchMode, NovelStatus, StoryRoute, VisualNovel};
use crate::views::dropdown::{Dropdown, DropdownOption};
use crate::views::library::{cover_sources, render_cover};
use crate::vn_markup::{DescriptionPart, parse_description};
use crate::wine::{ProtonRunner, SteamPrefix, WineRunner};
use super::icons::{
    ArrowUpRightIcon, BookmarkActionIcon, CheckIcon, ChevronDownIcon, CloseIcon,
    CrystalRatingPicker, EditIcon, MinusIcon, MoreDotsIcon, PlusIcon,
};
use dioxus::prelude::*;
use rfd::AsyncFileDialog;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Info,
    Launch,
    Routes,
    History,
}

impl DetailTab {
    fn next(self) -> Self {
        match self {
            Self::Info => Self::Launch,
            Self::Launch => Self::Routes,
            Self::Routes => Self::History,
            Self::History => Self::Info,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Info => Self::History,
            Self::Launch => Self::Info,
            Self::Routes => Self::Launch,
            Self::History => Self::Routes,
        }
    }

    fn element_id(self) -> &'static str {
        match self {
            Self::Info => "detail-tab-info",
            Self::Launch => "detail-tab-launch",
            Self::Routes => "detail-tab-routes",
            Self::History => "detail-tab-history",
        }
    }
}

#[component]
pub fn DetailView(
    vn: VisualNovel,
    is_running: bool,
    active_tag_filter: Option<String>,
    vn_collections: Vec<(u64, String)>,
    all_collections: Vec<(u64, String, bool)>,
    blur_nsfw: bool,
    can_sync_vndb: bool,
    wine_runners: Vec<WineRunner>,
    proton_runners: Vec<ProtonRunner>,
    steam_prefixes: Vec<SteamPrefix>,
    steam_launch_option: String,
    on_open_collection: EventHandler<u64>,
    on_toggle_collection: EventHandler<(u64, u64)>,
    on_create_collection_for_vn: EventHandler<u64>,
    on_toggle_favourite: EventHandler<u64>,
    on_tag_click: EventHandler<String>,
    on_open_folder: EventHandler<u64>,
    on_notes_change: EventHandler<(u64, String)>,
    on_route_add: EventHandler<(u64, String)>,
    on_route_toggle: EventHandler<(u64, String)>,
    on_executable_path_change: EventHandler<(u64, String)>,
    on_launch: EventHandler<u64>,
    on_run_tool: EventHandler<(u64, String)>,
    on_launch_mode_change: EventHandler<(u64, LaunchMode)>,
    on_steam_app_id_change: EventHandler<(u64, String)>,
    on_wine_binary_change: EventHandler<(u64, String)>,
    on_proton_path_change: EventHandler<(u64, String)>,
    on_umu_game_id_change: EventHandler<(u64, String)>,
    on_delete: EventHandler<u64>,
    on_wine_prefix_change: EventHandler<(u64, String)>,
    on_wine_locale_change: EventHandler<(u64, String)>,
    on_launch_arguments_change: EventHandler<(u64, String)>,
    on_launch_environment_change: EventHandler<(u64, String)>,
    on_description_change: EventHandler<(u64, String)>,
    on_tags_change: EventHandler<(u64, Vec<String>)>,
    on_cover_path_change: EventHandler<(u64, String)>,
    on_cover_refresh: EventHandler<u64>,
    on_sync_vndb: EventHandler<u64>,
    on_active_route_change: EventHandler<(u64, Option<String>)>,
    on_route_delete: EventHandler<(u64, String)>,
    on_status_change: EventHandler<(u64, Option<NovelStatus>)>,
    on_rating_change: EventHandler<(u64, Option<u8>)>,
    on_run_with_locale_emulator_change: EventHandler<(u64, bool)>,
    on_add_play_session: EventHandler<(u64, u64, Option<String>)>,
    on_delete_play_session: EventHandler<(u64, usize)>,
) -> Element {
    let mut new_route_name = use_signal(String::new);
    let typed_route_name = new_route_name.read().clone();
    let mut route_error_message = use_signal(|| None::<String>);
    let route_error_text = route_error_message.read().clone();
    let executable_path_text = vn.executable_path.clone().unwrap_or_default();
    let mut executable_path_draft = use_signal(|| executable_path_text.clone());
    let wine_prefix_text = vn.wine_prefix.clone().unwrap_or_default();
    let wine_locale_text = vn.wine_locale.clone().unwrap_or_default();
    let show_compatibility_settings = cfg!(target_os = "linux")
        && (vn.launch_mode == LaunchMode::Wine
            || vn.launch_mode == LaunchMode::Proton
            || vn.launch_mode == LaunchMode::Steam);

    let mut wine_prefix_draft = use_signal(|| wine_prefix_text.clone());
    let mut wine_locale_draft = use_signal(|| wine_locale_text.clone());
    let mut launch_arguments_draft = use_signal(|| vn.launch_arguments.clone());
    let mut launch_environment_draft = use_signal(|| vn.launch_environment.clone());
    let wine_binary_text = vn.wine_binary.clone().unwrap_or_default();
    let mut wine_binary_draft = use_signal(|| wine_binary_text.clone());
    let wine_binary_value = wine_binary_draft.read().clone();
    let proton_path_text = vn.proton_path.clone().unwrap_or_default();
    let mut proton_path_draft = use_signal(|| proton_path_text.clone());
    let proton_path_value = proton_path_draft.read().clone();
    let mut umu_game_id_draft = use_signal(|| vn.umu_game_id.clone());
    let umu_game_id_value = umu_game_id_draft.read().clone();
    let steam_app_id_text = vn
        .steam_app_id
        .map(|app_id| app_id.to_string())
        .unwrap_or_default();

    let mut steam_app_id_draft = use_signal(|| steam_app_id_text);
    let steam_app_id_value = steam_app_id_draft.read().clone();

    let executable_path_value = executable_path_draft.read().clone();
    let wine_prefix_value = wine_prefix_draft.read().clone();
    let wine_locale_value = wine_locale_draft.read().clone();
    let launch_arguments_value = launch_arguments_draft.read().clone();
    let launch_environment_value = launch_environment_draft.read().clone();
    let mut notes_draft = use_signal(|| vn.notes.clone());
    let notes_value = notes_draft.read().clone();
    let saved_notes = vn.notes.clone();
    let mut notes_is_editing = use_signal(|| false);
    let mut notes_cancelled = use_signal(|| false);
    let mut description_draft = use_signal(|| vn.description.clone().unwrap_or_default());
    let mut description_is_editing = use_signal(|| false);
    let mut description_cancelled = use_signal(|| false);
    let saved_description = vn.description.clone().unwrap_or_default();
    let description_value = description_draft.read().clone();
    let description_parts = parse_description(saved_description.clone());
    let mut new_tag_text = use_signal(String::new);
    let new_tag_value = new_tag_text.read().clone();
    let mut delete_is_confirming = use_signal(|| false);
    let mut tags_editing = use_signal(|| false);
    let mut tag_editor_is_open = use_signal(|| false);
    let tag_editor_open = *tag_editor_is_open.read();
    let mut more_menu_open = use_signal(|| false);
    let mut more_collections_open = use_signal(|| false);
    let mut active_tab = use_signal(|| DetailTab::Info);
    let selected_tab = *active_tab.read();
    let mut launch_settings_are_open = use_signal(|| false);
    let launch_settings_open = *launch_settings_are_open.read();
    let mut add_session_open = use_signal(|| false);
    let mut add_session_hours = use_signal(|| "0".to_string());
    let mut add_session_minutes = use_signal(|| "30".to_string());
    let mut add_session_note = use_signal(String::new);
    let cover_failed_srcs = use_signal(Vec::<String>::new);
    let total_playtime_seconds: u64 = vn
        .play_sessions
        .iter()
        .map(|session| session.duration_seconds)
        .sum();
    let total_playtime_text = format_playtime(total_playtime_seconds);
    let release_year = extract_release_year(vn.released.as_deref()).map(str::to_string);
    let developer_label = vn
        .developer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let avg_playtime_label = vn
        .vndb_length_minutes
        .filter(|&mins| mins > 0)
        .map(format_approx_length);
    let (cover_primary, cover_fallback) =
        cover_sources(vn.cover_path.as_deref(), vn.cover_url.as_deref());
    let mut drag_depth = use_signal(|| 0i32);
    let has_game_folder = vn.executable_path.as_deref().is_some_and(|p| !p.trim().is_empty())
        || vn.game_folder.as_deref().is_some_and(|p| !p.trim().is_empty())
        || (vn.launch_mode == LaunchMode::Steam && vn.steam_app_id.is_some());
    let vndb_url = if let Some(ref vid) = vn.vndb_id {
        format!("https://vndb.org/{vid}")
    } else {
        let clean_title = crate::system::percent_encode(&vn.title);
        format!("https://vndb.org/v/all?sq={clean_title}")
    };
    let saved_desc_for_mouse = saved_description.clone();
    let saved_desc_for_click = saved_description.clone();
    let saved_desc_for_key = saved_description.clone();
    let saved_notes_for_mouse = saved_notes.clone();
    let saved_notes_for_click = saved_notes.clone();
    let saved_notes_for_key = saved_notes.clone();
    let existing_routes_for_key = vn.routes.clone();
    let existing_routes_for_click = vn.routes.clone();
    rsx! {
        section {
            class: if *drag_depth.read() > 0 { "detail-panel drop-active" } else { "detail-panel" },
            onkeydown: move |evt| {
                if evt.key() == Key::Escape && *delete_is_confirming.read() {
                    evt.stop_propagation();
                    delete_is_confirming.set(false);
                }
            },
            ondragenter: move |evt| {
                evt.prevent_default();
                let next = *drag_depth.read() + 1;
                drag_depth.set(next);
            },
            ondragover: move |evt| {
                evt.prevent_default();
            },
            ondragleave: move |_| {
                let next = (*drag_depth.read() - 1).max(0);
                drag_depth.set(next);
            },
            ondrop: move |evt| {
                evt.prevent_default();
                evt.stop_propagation();
                drag_depth.set(0);
                let paths = crate::views::extract_dropped_paths(&evt);
                match crate::views::classify_dropped_paths(&paths) {
                    Some(crate::views::DroppedFileKind::Image(path_str)) => {
                        on_cover_path_change.call((vn.id, path_str));
                    }
                    Some(crate::views::DroppedFileKind::Executable(path_str)) => {
                        executable_path_draft.set(path_str.clone());
                        on_executable_path_change.call((vn.id, path_str));
                    }
                    Some(crate::views::DroppedFileKind::Folder(folder_str)) => {
                        if let Some(exe) = crate::views::find_primary_executable_in_folder(
                            std::path::Path::new(&folder_str),
                        ) {
                            let path_str = exe.to_string_lossy().to_string();
                            executable_path_draft.set(path_str.clone());
                            on_executable_path_change.call((vn.id, path_str));
                        }
                    }
                    None => {}
                }
            },
            div { class: "detail-scroll",
                div { class: "detail-cover-stage",
                    div { class: "detail-cover-frame",
                        {
                            let cover_class = if blur_nsfw && vn.effective_nsfw() {
                                "detail-cover nsfw-blur"
                            } else {
                                "detail-cover"
                            };
                            render_cover(
                                cover_primary,
                                cover_fallback,
                                cover_failed_srcs,
                                cover_class,
                                "detail-cover-placeholder",
                                format!("Cover art for {}", vn.title),
                            )
                        }
                    }
                    div { class: "detail-cover-actions",
                        button {
                            class: if vn.is_favourite {
                                "cover-action-button cover-fav-button active"
                            } else {
                                "cover-action-button cover-fav-button"
                            },
                            r#type: "button",
                            "data-tooltip": if vn.is_favourite { "Remove from favourites" } else { "Add to favourites" },
                            "data-tooltip-align": "right",
                            aria_label: if vn.is_favourite { "Remove from favourites" } else { "Add to favourites" },
                            onclick: move |_| {
                                on_toggle_favourite.call(vn.id);
                            },
                            BookmarkActionIcon { filled: vn.is_favourite, size: 14 }
                        }
                        button {
                            class: "cover-action-button cover-edit-button",
                            r#type: "button",
                            "data-tooltip": "Change cover",
                            "data-tooltip-align": "right",
                            aria_label: "Change cover image",
                            onclick: move |_| {
                                crate::views::spawn_file_dialog(
                                    || {
                                        AsyncFileDialog::new()
                                            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                            .pick_file()
                                    },
                                    move |path| {
                                        on_cover_path_change
                                            .call((vn.id, path.to_string_lossy().to_string()));
                                    },
                                );
                            },
                            EditIcon { size: 13 }
                        }
                    }
                }

                div { class: "detail-sheet",
                    div { class: "detail-title-bar",
                        div { class: "detail-title-main",
                            h2 { "{vn.title}" }
                        }
                    }

                    div { class: "detail-tabs-wrap",
                        div {
                            class: "detail-tabs",
                            role: "tablist",
                            aria_label: "Novel details",
                            onkeydown: move |evt| {
                                if evt.key() == Key::ArrowRight {
                                    evt.prevent_default();
                                    let next = selected_tab.next();
                                    active_tab.set(next);
                                    let _ = document::eval(&format!(
                                        "document.getElementById('{}')?.focus();",
                                        next.element_id()
                                    ));
                                } else if evt.key() == Key::ArrowLeft {
                                    evt.prevent_default();
                                    let prev = selected_tab.prev();
                                    active_tab.set(prev);
                                    let _ = document::eval(&format!(
                                        "document.getElementById('{}')?.focus();",
                                        prev.element_id()
                                    ));
                                }
                            },
                            button {
                                id: "detail-tab-info",
                                class: if selected_tab == DetailTab::Info { "detail-tab active" } else { "detail-tab" },
                                r#type: "button",
                                role: "tab",
                                tabindex: if selected_tab == DetailTab::Info { "0" } else { "-1" },
                                aria_selected: if selected_tab == DetailTab::Info { "true" } else { "false" },
                                onclick: move |_| {
                                    active_tab.set(DetailTab::Info);
                                },
                                "Info"
                            }
                            button {
                                id: "detail-tab-launch",
                                class: if selected_tab == DetailTab::Launch { "detail-tab active" } else { "detail-tab" },
                                r#type: "button",
                                role: "tab",
                                tabindex: if selected_tab == DetailTab::Launch { "0" } else { "-1" },
                                aria_selected: if selected_tab == DetailTab::Launch { "true" } else { "false" },
                                onclick: move |_| {
                                    active_tab.set(DetailTab::Launch);
                                },
                                "Launch"
                            }
                            button {
                                id: "detail-tab-routes",
                                class: if selected_tab == DetailTab::Routes { "detail-tab active" } else { "detail-tab" },
                                r#type: "button",
                                role: "tab",
                                tabindex: if selected_tab == DetailTab::Routes { "0" } else { "-1" },
                                aria_selected: if selected_tab == DetailTab::Routes { "true" } else { "false" },
                                onclick: move |_| {
                                    active_tab.set(DetailTab::Routes);
                                },
                                "Routes"
                            }
                            button {
                                id: "detail-tab-history",
                                class: if selected_tab == DetailTab::History { "detail-tab active" } else { "detail-tab" },
                                r#type: "button",
                                role: "tab",
                                tabindex: if selected_tab == DetailTab::History { "0" } else { "-1" },
                                aria_selected: if selected_tab == DetailTab::History { "true" } else { "false" },
                                onclick: move |_| {
                                    active_tab.set(DetailTab::History);
                                },
                                "History"
                            }
                        }
                    }
                div { class: "detail-tab-content",
                    if selected_tab == DetailTab::Info {
                        div { class: "detail-info-tracker",
                            div { class: "detail-tracker-status",
                                Dropdown {
                                    options: NovelStatus::all()
                                        .iter()
                                        .map(|s| DropdownOption::new(s.key(), s.as_str()))
                                        .collect(),
                                    selected_value: vn
                                        .status
                                        .map(|s| s.key())
                                        .unwrap_or("Set status")
                                        .to_string(),
                                    on_select: move |val: String| {
                                        on_status_change.call((vn.id, NovelStatus::from_key(&val)));
                                    },
                                }
                            }
                            CrystalRatingPicker {
                                scope_id: format!("detail-{}", vn.id),
                                rating: vn.rating,
                                compact: true,
                                on_change: move |next_rating| {
                                    on_rating_change.call((vn.id, next_rating));
                                },
                            }
                        }
                        div { class: "detail-section-header tags-header",
                            h3 { "Tags" }
                            button {
                                class: "section-text-btn",
                                r#type: "button",
                                onclick: move |_| {
                                    let next = !*tags_editing.read();
                                    tags_editing.set(next);
                                    if !next {
                                        tag_editor_is_open.set(false);
                                        new_tag_text.set(String::new());
                                    }
                                },
                                if *tags_editing.read() { "Done" } else { "Edit" }
                            }
                        }
                        div { class: "tag-editor",
                            div { class: "tag-chip-list",
                                if vn.tags.is_empty() && !*tags_editing.read() {
                                    span { class: "tag-editor-empty", "No tags yet." }
                                }
                                for tag in vn.tags.iter() {
                                    if *tags_editing.read() {
                                        {
                                            let tag_to_remove = tag.clone();
                                            let vn_id = vn.id;
                                            let current_tags = vn.tags.clone();
                                            let on_tags_change_for_remove = on_tags_change;
                                            rsx! {
                                                button {
                                                    class: "tag-chip editable",
                                                    r#type: "button",
                                                    aria_label: "Remove tag {tag}",
                                                    onclick: move |_| {
                                                        let mut next_tags = current_tags.clone();
                                                        next_tags.retain(|t| t != &tag_to_remove);
                                                        on_tags_change_for_remove.call((vn_id, next_tags));
                                                    },
                                                    span { class: "tag-chip-label", "{tag}" }
                                                    span { class: "tag-chip-remove", CloseIcon { size: 10 } }
                                                }
                                            }
                                        }
                                    } else {
                                        {
                                            let tag_to_filter = tag.clone();
                                            let is_active_filter = active_tag_filter
                                                .as_deref()
                                                .is_some_and(|active| active.eq_ignore_ascii_case(tag));
                                            rsx! {
                                                button {
                                                    class: if is_active_filter { "tag-chip filter-active" } else { "tag-chip" },
                                                    r#type: "button",
                                                    aria_label: if is_active_filter {
                                                        format!("Clear tag filter {tag}")
                                                    } else {
                                                        format!("Filter library by tag {tag}")
                                                    },
                                                    onclick: move |_| {
                                                        on_tag_click.call(tag_to_filter.clone());
                                                    },
                                                    span { class: "tag-chip-label", "{tag}" }
                                                }
                                            }
                                        }
                                    }
                                }
                                if *tags_editing.read() {
                                    if tag_editor_open {
                                        {
                                            let tags_for_keydown = vn.tags.clone();
                                            let vn_id = vn.id;
                                            rsx! {
                                                input {
                                                    class: "tag-editor-input inline",
                                                    value: "{new_tag_value}",
                                                    placeholder: "Tag name",
                                                    aria_label: "New tag name",
                                                    maxlength: "30",
                                                    onmounted: move |evt| {
                                                        let node = evt.data();
                                                        spawn(async move {
                                                            let _ = node.set_focus(true).await;
                                                        });
                                                    },

                                                    oninput: move |event| {
                                                        let val = event.value();
                                                        if val.chars().count() <= 30 {
                                                            new_tag_text.set(val);
                                                        }
                                                    },

                                                    onkeydown: move |event| {
                                                        if event.key() == Key::Enter {
                                                            let typed_tag = new_tag_text.read().trim().to_string();

                                                            if typed_tag.is_empty() || typed_tag.chars().count() > 30 {
                                                                return;
                                                            }

                                                            let mut next_tags = tags_for_keydown.clone();
                                                            let already_exists = next_tags
                                                                .iter()
                                                                .any(|tag| tag.eq_ignore_ascii_case(&typed_tag));

                                                            if !already_exists {
                                                                next_tags.push(typed_tag);
                                                                on_tags_change.call((vn_id, next_tags));
                                                            }

                                                            new_tag_text.set(String::new());
                                                            tag_editor_is_open.set(false);
                                                        } else if event.key() == Key::Escape {
                                                            event.stop_propagation();
                                                            new_tag_text.set(String::new());
                                                            tag_editor_is_open.set(false);
                                                        }
                                                    },

                                                    onblur: move |_| {
                                                        new_tag_text.set(String::new());
                                                        tag_editor_is_open.set(false);
                                                    },
                                                }
                                            }
                                        }
                                    } else {
                                        button {
                                            class: "tag-add-button",
                                            r#type: "button",
                                            "data-tooltip": "Add tag",
                                            aria_label: "Add tag",
                                            onclick: move |_| {
                                                tag_editor_is_open.set(true);
                                            },
                                            PlusIcon { size: 13 }
                                        }
                                    }
                                }
                            }
                        }
                    div { class: "detail-facts",
                        if let Some(ref year) = release_year {
                            div { class: "detail-fact-item",
                                span { class: "detail-fact-label", "Released" }
                                span { class: "detail-fact-value", "{year}" }
                            }
                        }
                        if let Some(ref dev) = developer_label {
                            div { class: "detail-fact-item",
                                span { class: "detail-fact-label", "Developer" }
                                span { class: "detail-fact-value", "{dev}" }
                            }
                        }
                        if let Some(ref avg) = avg_playtime_label {
                            div { class: "detail-fact-item",
                                span { class: "detail-fact-label", "Avg. length" }
                                span { class: "detail-fact-value", "{avg}" }
                            }
                        }
                        if !vn_collections.is_empty() {
                            div { class: "detail-fact-item",
                                span { class: "detail-fact-label",
                                    if vn_collections.len() == 1 { "Collection" } else { "Collections" }
                                }
                                div { class: "detail-fact-collections",
                                    for (col_id, col_name) in vn_collections {
                                        button {
                                            key: "{col_id}",
                                            class: "detail-fact-link",
                                            r#type: "button",
                                            aria_label: "Open collection {col_name}",
                                            onclick: move |_| on_open_collection.call(col_id),
                                            "{col_name}"
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "detail-fact-item",
                            span { class: "detail-fact-label", "VNDB" }
                            button {
                                class: "detail-fact-link",
                                r#type: "button",
                                aria_label: "Open on VNDB",
                                onclick: {
                                    let url = vndb_url.clone();
                                    move |_| {
                                        let _ = crate::system::open_url(&url);
                                    }
                                },
                                span {
                                    if let Some(ref vid) = vn.vndb_id {
                                        "{vid}"
                                    } else {
                                        "Search"
                                    }
                                }
                                ArrowUpRightIcon { size: 12 }
                            }
                        }
                    }
                    div { class: "detail-section-header",
                        h3 { "Description" }
                        button {
                            class: "section-action-btn",
                            r#type: "button",
                            "data-tooltip": if *description_is_editing.read() { "Close editor" } else { "Edit description" },
                            "data-tooltip-align": "left",
                            aria_label: if *description_is_editing.read() { "Close description editor" } else { "Edit description" },
                            onmousedown: move |event: MouseEvent| {
                                if *description_is_editing.read() {
                                    event.prevent_default();
                                    description_cancelled.set(true);
                                    description_draft.set(saved_desc_for_mouse.clone());
                                    description_is_editing.set(false);
                                }
                            },
                            onclick: move |_| {
                                if *description_cancelled.read() {
                                    description_cancelled.set(false);
                                    return;
                                }
                                let next_value = !*description_is_editing.read();
                                if next_value {
                                    description_cancelled.set(false);
                                    description_draft.set(saved_desc_for_click.clone());
                                }
                                description_is_editing.set(next_value);
                            },
                            if *description_is_editing.read() {
                                CloseIcon { size: 12 }
                            } else {
                                EditIcon { size: 12 }
                            }
                        }
                    }
                    div { class: if *description_is_editing.read() { "desc-box editing" } else { "desc-box" },
                        if *description_is_editing.read() {
                            textarea {
                                class: "detail-desc-input",
                                aria_label: "Novel description",
                                value: "{description_value}",
                                onmounted: move |evt| {
                                    let node = evt.data();
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                },
                                onkeydown: move |event| {
                                    if event.key() == Key::Escape {
                                        event.stop_propagation();
                                        description_draft.set(saved_desc_for_key.clone());
                                        description_is_editing.set(false);
                                    }
                                },
                                oninput: move |event| {
                                    description_draft.set(event.value());
                                },
                                onblur: move |_| {
                                    if *description_is_editing.read() && !*description_cancelled.read() {
                                        on_description_change.call((vn.id, description_draft.read().clone()));
                                        description_is_editing.set(false);
                                    }
                                },
                            }
                        } else if saved_description.is_empty() {
                            div { class: "detail-desc empty", "No description yet." }
                        } else {
                            div { class: "detail-desc",
                                for part in description_parts {
                                    DescriptionPartView { part }
                                }
                            }
                        }
                    }

                    div { class: "detail-section-header",
                        h3 { "Notes" }
                        button {
                            class: "section-action-btn",
                            r#type: "button",
                            "data-tooltip": if *notes_is_editing.read() { "Close editor" } else { "Edit notes" },
                            "data-tooltip-align": "left",
                            aria_label: if *notes_is_editing.read() { "Close notes editor" } else { "Edit notes" },
                            onmousedown: move |event: MouseEvent| {
                                if *notes_is_editing.read() {
                                    event.prevent_default();
                                    notes_cancelled.set(true);
                                    notes_draft.set(saved_notes_for_mouse.clone());
                                    notes_is_editing.set(false);
                                }
                            },
                            onclick: move |_| {
                                if *notes_cancelled.read() {
                                    notes_cancelled.set(false);
                                    return;
                                }
                                let next_value = !*notes_is_editing.read();
                                if next_value {
                                    notes_cancelled.set(false);
                                    notes_draft.set(saved_notes_for_click.clone());
                                }
                                notes_is_editing.set(next_value);
                            },
                            if *notes_is_editing.read() {
                                CloseIcon { size: 12 }
                            } else {
                                EditIcon { size: 12 }
                            }
                        }
                    }

                    div { class: if *notes_is_editing.read() { "notes-box editing" } else { "notes-box" },
                        if *notes_is_editing.read() {
                            textarea {
                                class: "notes-input",
                                aria_label: "Personal notes",
                                value: "{notes_value}",
                                onmounted: move |evt| {
                                    let node = evt.data();
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                },
                                onkeydown: move |event| {
                                    if event.key() == Key::Escape {
                                        event.stop_propagation();
                                        notes_draft.set(saved_notes_for_key.clone());
                                        notes_is_editing.set(false);
                                    }
                                },
                                oninput: move |event| {
                                    notes_draft.set(event.value());
                                },
                                onblur: move |_| {
                                    if *notes_is_editing.read() && !*notes_cancelled.read() {
                                        on_notes_change.call((vn.id, notes_draft.read().clone()));
                                        notes_is_editing.set(false);
                                    }
                                },
                            }
                        } else if saved_notes.is_empty() {
                            p { class: "notes-text empty", "No notes yet." }
                        } else {
                            p { class: "notes-text", "{saved_notes}" }
                        }
                    }
                }
                if selected_tab == DetailTab::Launch {
                    h3 { "Launch" }
                    div { class: "detail-field-group",
                        label { class: "detail-field-label", r#for: "detail-executable-path", "Executable path" }
                        div { class: "add-vn-input-browse-row",
                            input {
                                id: "detail-executable-path",
                                value: "{executable_path_value}",
                                placeholder: "Path to game .exe",
                                oninput: move |event| {
                                    executable_path_draft.set(event.value());
                                },
                                onkeydown: move |evt| {
                                    if evt.key() == Key::Enter {
                                        on_executable_path_change.call((vn.id, executable_path_draft.read().clone()));
                                    }
                                },
                                onblur: move |_| {
                                    on_executable_path_change.call((vn.id, executable_path_draft.read().clone()));
                                },
                            }
                            button {
                                class: "add-vn-browse-btn",
                                r#type: "button",
                                onclick: move |_| {
                                    crate::views::spawn_file_dialog(
                                        || {
                                            AsyncFileDialog::new()
                                                .add_filter("Executables", &["exe", "bat", "cmd", "bin", "sh", "AppImage"])
                                                .add_filter("All files", &["*"])
                                                .pick_file()
                                        },
                                        move |path| {
                                            let path_text = path.to_string_lossy().to_string();
                                            executable_path_draft.set(path_text.clone());
                                            on_executable_path_change.call((vn.id, path_text));
                                        },
                                    );
                                },
                                "Browse"
                            }
                        }
                    }
                    if cfg!(target_os = "windows") && vn.launch_mode != LaunchMode::Steam {
                        label { class: "checkbox-row",
                            input {
                                class: "setting-checkbox",
                                r#type: "checkbox",
                                checked: vn.run_with_locale_emulator,
                                onchange: move |event| {
                                    on_run_with_locale_emulator_change.call((vn.id, event.checked()));
                                },
                            }
                            span { "Run with Locale Emulator" }
                        }
                    }
                    div { class: "launch-selector",
                        span { class: "detail-field-label", "Launch mode" }
                        {
                            let launch_opts = crate::views::launch_mode_options();
                            let cur_val = vn.launch_mode.key().to_string();
                            rsx! {
                                Dropdown {
                                    class: "drop-up".to_string(),
                                    options: launch_opts,
                                    selected_value: cur_val,
                                    on_select: move |val: String| {
                                        on_launch_mode_change.call((vn.id, LaunchMode::from_key(&val)));
                                    },
                                }
                            }
                        }
                    }
                    if vn.launch_mode == LaunchMode::Steam {
                        label {
                            "Steam App ID"
                            input {
                                r#type: "text",
                                placeholder: "e.g. 1989270 or Steam URL",
                                value: "{steam_app_id_value}",
                                oninput: move |event| {
                                    steam_app_id_draft.set(event.value());
                                },
                                onkeydown: move |evt| {
                                    if evt.key() == Key::Enter {
                                        let parsed = crate::launcher::parse_steam_app_id(&steam_app_id_draft.read());
                                        let normalized = parsed.map(|id| id.to_string()).unwrap_or_default();
                                        steam_app_id_draft.set(normalized.clone());
                                        on_steam_app_id_change.call((vn.id, normalized));
                                    }
                                },
                                onblur: move |_| {
                                    let parsed = crate::launcher::parse_steam_app_id(&steam_app_id_draft.read());
                                    let normalized = parsed.map(|id| id.to_string()).unwrap_or_default();
                                    steam_app_id_draft.set(normalized.clone());
                                    on_steam_app_id_change.call((
                                        vn.id,
                                        normalized,
                                    ));
                                },
                            }
                        }
                    }
                    if show_compatibility_settings {
                        button {
                            class: "launch-settings-toggle",
                            r#type: "button",
                            onclick: move |_| {
                                launch_settings_are_open.set(!launch_settings_open);
                            },
                            if launch_settings_open {
                                "Hide settings"
                            } else {
                                "Show settings"
                            }
                        }
                        if launch_settings_open {
                            div { class: "wine-settings",
                                h3 { "Wine settings" }
                                if vn.launch_mode == LaunchMode::Wine {
                                    div { class: "detail-field-group",
                                        label { class: "detail-field-label", r#for: "detail-wine-binary", "Wine binary / runner" }
                                        select {
                                            id: "detail-wine-binary",
                                            onchange: move |event| {
                                                let binary_path = event.value();
                                                wine_binary_draft.set(binary_path.clone());
                                                on_wine_binary_change.call((vn.id, binary_path));
                                            },
                                            option {
                                                value: "",
                                                selected: wine_binary_value.is_empty(),
                                                "Default Wine from PATH"
                                            }
                                            for runner in wine_runners.clone() {
                                                option {
                                                    value: "{runner.binary_path}",
                                                    selected: runner.binary_path == wine_binary_value,
                                                    "{runner.name}"
                                                }
                                            }
                                            if !wine_binary_value.is_empty()
                                                && !wine_runners.iter().any(|runner| runner.binary_path == wine_binary_value)
                                            {
                                                option {
                                                    value: "{wine_binary_value}",
                                                    selected: true,
                                                    "Custom runner"
                                                }
                                            }
                                        }
                                        button {
                                            class: "fp-button",
                                            r#type: "button",
                                            onclick: move |_| {
                                                crate::views::spawn_file_dialog(
                                                    || AsyncFileDialog::new().pick_file(),
                                                    move |path| {
                                                        let path_text = path.to_string_lossy().to_string();
                                                        wine_binary_draft.set(path_text.clone());
                                                        on_wine_binary_change.call((vn.id, path_text));
                                                    },
                                                );
                                            },
                                            "Choose Wine binary"
                                        }
                                    }
                                }
                                if vn.launch_mode == LaunchMode::Proton {
                                    label {
                                        "Proton version"
                                        select {
                                            value: "{proton_path_value}",
                                            onchange: move |event| {
                                                let proton_path = event.value();
                                                proton_path_draft.set(proton_path.clone());
                                                on_proton_path_change.call((vn.id, proton_path));
                                            },
                                            option {
                                                value: "",
                                                selected: proton_path_value.is_empty(),
                                                "UMU managed default"
                                            }
                                            for runner in proton_runners.clone() {
                                                option {
                                                    value: "{runner.path}",
                                                    selected: runner.path == proton_path_value,
                                                    "{runner.name}"
                                                }
                                            }
                                            if !proton_path_value.is_empty()
                                                && !proton_runners.iter().any(|runner| runner.path == proton_path_value)
                                            {
                                                option {
                                                    value: "{proton_path_value}",
                                                    selected: true,
                                                    "Custom Proton install"
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "fp-button",
                                        onclick: move |_| {
                                            crate::views::spawn_file_dialog(
                                                || AsyncFileDialog::new().pick_folder(),
                                                move |path| {
                                                    let path_text = path.to_string_lossy().to_string();
                                                    proton_path_draft.set(path_text.clone());
                                                    on_proton_path_change.call((vn.id, path_text));
                                                },
                                            );
                                        },
                                        "Choose Proton folder"
                                    }
                                    label {
                                        "UMU game ID"
                                        input {
                                            placeholder: "umu-default",
                                            value: "{umu_game_id_value}",
                                            oninput: move |event| {
                                                umu_game_id_draft.set(event.value());
                                            },
                                            onblur: move |_| {
                                                on_umu_game_id_change.call((vn.id, umu_game_id_draft.read().clone()));
                                            },
                                        }
                                    }
                                }
                                if vn.launch_mode == LaunchMode::Steam {
                                    label {
                                        "Steam launch option"

                                        input {
                                            r#type: "text",
                                            readonly: true,
                                            value: "{steam_launch_option}",
                                            onclick: move |event| {
                                                event.stop_propagation();
                                            },
                                        }
                                    }
                                }
                                label {
                                    "Detected Steam prefix"
                                    select {
                                        value: "{wine_prefix_value}",
                                        onchange: move |event| {
                                            let prefix_path = event.value();
                                            wine_prefix_draft.set(prefix_path.clone());
                                            on_wine_prefix_change.call((vn.id, prefix_path));
                                        },
                                        option { value: "", selected: wine_prefix_value.is_empty(), "No Steam prefix selected" }
                                        for prefix in steam_prefixes.clone() {
                                            option {
                                                value: "{prefix.path}",
                                                selected: prefix.path == wine_prefix_value,
                                                match prefix.game_name {
                                                    Some(name) => format!("{name} - Steam {}", prefix.app_id),
                                                    None => format!("Steam {}", prefix.app_id),
                                                }
                                            }
                                        }
                                        if !wine_prefix_value.is_empty()
                                            && !steam_prefixes.iter().any(|prefix| prefix.path == wine_prefix_value)
                                        {
                                            option { value: "{wine_prefix_value}", selected: true, "Custom prefix" }
                                        }
                                    }
                                }
                                label {
                                    "Wine prefix"
                                    input {
                                        value: "{wine_prefix_value}",
                                        oninput: move |event| {
                                            wine_prefix_draft.set(event.value());
                                        },
                                        onblur: move |_| {
                                            on_wine_prefix_change.call((vn.id, wine_prefix_draft.read().clone()));
                                        },
                                    }
                                }
                                button {
                                    class: "fp-button",
                                    r#type: "button",
                                    onclick: move |_| {
                                        crate::views::spawn_file_dialog(
                                            || AsyncFileDialog::new().pick_folder(),
                                            move |path| {
                                                let path_text = path.to_string_lossy().to_string();
                                                wine_prefix_draft.set(path_text.clone());
                                                on_wine_prefix_change.call((vn.id, path_text));
                                            },
                                        );
                                    },
                                    "Choose prefix folder"
                                }
                                div { class: "locale-field",
                                    label {
                                        "Wine locale preset"
                                        select {
                                            value: "{wine_locale_value}",
                                            onchange: move |event| {
                                                let locale = event.value();
                                                wine_locale_draft.set(locale.clone());
                                                on_wine_locale_change.call((vn.id, locale));
                                            },
                                            option { value: "", selected: wine_locale_value.is_empty(), "System locale" }
                                            option { value: "ja_JP.UTF-8", selected: wine_locale_value == "ja_JP.UTF-8", "Japanese" }
                                            option { value: "zh_CN.UTF-8", selected: wine_locale_value == "zh_CN.UTF-8", "Chinese Simplified" }
                                            option { value: "ko_KR.UTF-8", selected: wine_locale_value == "ko_KR.UTF-8", "Korean" }
                                            option { value: "en_US.UTF-8", selected: wine_locale_value == "en_US.UTF-8", "English US" }
                                            if !wine_locale_value.is_empty() && wine_locale_value != "ja_JP.UTF-8"
                                                && wine_locale_value != "zh_CN.UTF-8" && wine_locale_value != "ko_KR.UTF-8"
                                                && wine_locale_value != "en_US.UTF-8"
                                            {
                                                option {
                                                    value: "{wine_locale_value}",
                                                    selected: true,
                                                    "Custom - {wine_locale_value}"
                                                }
                                            }
                                        }
                                    }
                                }
                                label {
                                    "Custom Wine locale"
                                    input {
                                        placeholder: "Leave blank for system locale",
                                        value: "{wine_locale_value}",
                                        oninput: move |event| {
                                            wine_locale_draft.set(event.value());
                                        },
                                        onblur: move |_| {
                                            on_wine_locale_change.call((vn.id, wine_locale_draft.read().clone()));
                                        },
                                    }
                                }
                                label {
                                    "Launch arguments"
                                    input {
                                        placeholder: "--some-flag",
                                        value: "{launch_arguments_value}",
                                        oninput: move |event| {
                                            launch_arguments_draft.set(event.value());
                                        },
                                        onblur: move |_| {
                                            on_launch_arguments_change.call((vn.id, launch_arguments_draft.read().clone()));
                                        },
                                    }
                                }
                                label {
                                    "Environment variables"
                                    textarea {
                                        class: "launch-env-input",
                                        placeholder: "KEY=VALUE, one per line",
                                        value: "{launch_environment_value}",
                                        oninput: move |event| {
                                            launch_environment_draft.set(event.value());
                                        },
                                        onblur: move |_| {
                                            on_launch_environment_change
                                                .call((vn.id, launch_environment_draft.read().clone()));
                                        },
                                    }
                                }
                            }
                        }
                    }
                }
                if selected_tab == DetailTab::History {
                    h3 { "Playtime" }
                    div { class: "playtime-summary",
                        div {
                            span { class: "stat-label", "Total playtime" }
                            strong { "{total_playtime_text}" }
                        }
                        div {
                            span { class: "stat-label", "Sessions recorded" }
                            strong { "{vn.play_sessions.len()}" }
                        }
                    }
                    div { class: "detail-section-header",
                        h3 { "Play sessions" }
                        button {
                            class: "section-action-btn",
                            r#type: "button",
                            "data-tooltip": if *add_session_open.read() { "Cancel adding session" } else { "Add play session" },
                            "data-tooltip-align": "left",
                            aria_label: if *add_session_open.read() { "Cancel adding session" } else { "Add play session" },
                            onclick: move |_| {
                                let next = !*add_session_open.read();
                                add_session_open.set(next);
                            },
                            if *add_session_open.read() {
                                MinusIcon { size: 12 }
                            } else {
                                PlusIcon { size: 12 }
                            }
                        }
                    }
                    if *add_session_open.read() {
                        div { class: "add-session-form",
                            div { class: "add-session-inputs",
                                label {
                                    "Hours"
                                    input {
                                        r#type: "number",
                                        min: "0",
                                        max: "9999",
                                        value: "{add_session_hours}",
                                        oninput: move |e| add_session_hours.set(e.value()),
                                    }
                                }
                                label {
                                    "Minutes"
                                    input {
                                        r#type: "number",
                                        min: "0",
                                        max: "99999",
                                        value: "{add_session_minutes}",
                                        oninput: move |e| add_session_minutes.set(e.value()),
                                    }
                                }
                                label {
                                    "Note"
                                    input {
                                        r#type: "text",
                                        placeholder: "e.g. Steam, Offline",
                                        value: "{add_session_note}",
                                        oninput: move |e| add_session_note.set(e.value()),
                                    }
                                }
                            }
                            div { class: "add-session-actions",
                                {
                                    let session_h: u64 = add_session_hours.read().trim().parse().unwrap_or(0).min(9999);
                                    let session_m: u64 = add_session_minutes.read().trim().parse().unwrap_or(0).min(99_999);
                                    let session_total_sec = session_h.saturating_mul(3600).saturating_add(session_m.saturating_mul(60));
                                    rsx! {
                                        button {
                                            class: "add-session-save-btn",
                                            r#type: "button",
                                            disabled: session_total_sec == 0,
                                            onclick: move |_| {
                                                if session_total_sec > 0 {
                                                    let note = add_session_note.read().trim().to_string();
                                                    let note_opt = if note.is_empty() { None } else { Some(note) };
                                                    on_add_play_session.call((vn.id, session_total_sec, note_opt));
                                                    add_session_open.set(false);
                                                    add_session_hours.set("0".to_string());
                                                    add_session_minutes.set("30".to_string());
                                                    add_session_note.set(String::new());
                                                }
                                            },
                                            "Save"
                                        }
                                    }
                                }
                                button {
                                    class: "add-session-cancel-btn",
                                    r#type: "button",
                                    onclick: move |_| {
                                        add_session_open.set(false);
                                    },
                                    "Cancel"
                                }
                            }
                        }
                    }
                    if vn.play_sessions.is_empty() {
                        p { class: "stat-label", "No play sessions yet." }
                    } else {
                        div { class: "history-session-list",
                            for (idx, session) in vn.play_sessions.iter().enumerate().rev() {
                                div { class: "history-session-item",
                                    div { class: "history-session-info",
                                        span { class: "session-date", "{format_started_at(session.started_at.clone())}" }
                                        if let Some(ref note) = session.notes {
                                            span { class: "session-note", "{note}" }
                                        }
                                    }
                                    span { class: "session-duration", "{format_session_duration(session.duration_seconds)}" }
                                    button {
                                        class: "session-delete-button",
                                        r#type: "button",
                                        "data-tooltip": "Delete session",
                                        "data-tooltip-align": "right",
                                        aria_label: "Delete session",
                                        onclick: move |_| {
                                            on_delete_play_session.call((vn.id, idx));
                                        },
                                        CloseIcon { size: 11 }
                                    }
                                }
                            }
                        }
                    }
                }
                if selected_tab == DetailTab::Routes {
                    {
                        let completed_count = vn.routes.iter().filter(|r| r.completed).count();
                        let total_count = vn.routes.len();
                        let is_all_completed = completed_count == total_count && total_count > 0;
                        let progress_badge_class = if is_all_completed {
                            "route-progress-badge all-completed"
                        } else {
                            "route-progress-badge"
                        };
                        rsx! {
                            div { class: "detail-section-header routes-header",
                                h3 { "Routes" }
                                if total_count > 0 {
                                    span { class: "{progress_badge_class}", "{completed_count} / {total_count} completed" }
                                }
                            }
                            div { class: "route-add-row",
                                input {
                                    class: if route_error_text.is_some() { "route-add-input field-invalid" } else { "route-add-input" },
                                    placeholder: "New route name...",
                                    value: "{typed_route_name}",
                                    oninput: move |event| {
                                        if route_error_message.read().is_some() {
                                            route_error_message.set(None);
                                        }
                                        new_route_name.set(event.value());
                                    },
                                    onkeydown: move |event: KeyboardEvent| {
                                        if event.key() == Key::Enter {
                                            try_submit_route(
                                                vn.id,
                                                &existing_routes_for_key,
                                                new_route_name,
                                                route_error_message,
                                                on_route_add,
                                            );
                                        }
                                    },
                                }
                                button {
                                    class: "route-add-btn",
                                    r#type: "button",
                                    "data-tooltip": "Add route",
                                    "data-tooltip-align": "right",
                                    aria_label: "Add route",
                                    onclick: move |_| {
                                        try_submit_route(
                                            vn.id,
                                            &existing_routes_for_click,
                                            new_route_name,
                                            route_error_message,
                                            on_route_add,
                                        );
                                    },
                                    PlusIcon { size: 12 }
                                }
                            }
                            if let Some(ref err_msg) = route_error_text {
                                p { class: "field-error", "{err_msg}" }
                            }
                            if vn.routes.is_empty() {
                                p { class: "stat-label", "No routes yet." }
                            } else {
                                div { class: "route-list",
                                    for route in vn.routes.clone() {
                                        {
                                            let is_active = vn.active_route.as_deref() == Some(route.name.as_str());
                                            rsx! {
                                                RouteItem {
                                                    key: "{route.name}",
                                                    vn_id: vn.id,
                                                    route,
                                                    is_active,
                                                    on_route_toggle,
                                                    on_route_set_active: on_active_route_change,
                                                    on_route_delete,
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
            div { class: "detail-launch-footer",
                if *delete_is_confirming.read() {
                    div { class: "delete-confirm-row",
                        button {
                            class: "delete-button confirming",
                            r#type: "button",
                            onclick: move |_| {
                                delete_is_confirming.set(false);
                                on_delete.call(vn.id);
                            },
                            "Confirm delete"
                        }
                        button {
                            class: "delete-cancel-button",
                            r#type: "button",
                            onclick: move |_| {
                                delete_is_confirming.set(false);
                            },
                            "Cancel"
                        }
                    }
                } else {
                    div { class: "detail-footer-actions",
                        button {
                            class: if is_running { "launch-button running" } else { "launch-button" },
                            r#type: "button",
                            disabled: is_running || if vn.launch_mode == LaunchMode::Steam {
                                vn.steam_app_id.is_none()
                            } else {
                                vn.executable_path.is_none()
                            },
                            onclick: move |_| {
                                on_launch.call(vn.id);
                            },
                            if is_running {
                                "Running"
                            } else {
                                "Launch"
                            }
                        }
                        div {
                            class: if *more_menu_open.read() {
                                "custom-dropdown drop-up detail-more-wrap open"
                            } else {
                                "custom-dropdown drop-up detail-more-wrap"
                            },
                            tabindex: "-1",
                            onkeydown: move |evt| {
                                if evt.key() == Key::Escape && *more_menu_open.read() {
                                    evt.stop_propagation();
                                    more_menu_open.set(false);
                                    more_collections_open.set(false);
                                }
                            },
                            button {
                                class: if *more_menu_open.read() { "detail-more-button open" } else { "detail-more-button" },
                                r#type: "button",
                                aria_haspopup: "menu",
                                aria_expanded: if *more_menu_open.read() { "true" } else { "false" },
                                "data-tooltip": "More actions",
                                "data-tooltip-align": "right",
                                "data-tooltip-pos": "top",
                                aria_label: "More actions",
                                onclick: move |e| {
                                    e.stop_propagation();
                                    more_menu_open.toggle();
                                    more_collections_open.set(false);
                                },
                                MoreDotsIcon { size: 18 }
                            }
                            if *more_menu_open.read() {
                                div {
                                    class: "dropdown-backdrop",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        more_menu_open.set(false);
                                        more_collections_open.set(false);
                                    },
                                    onwheel: move |_| {
                                        more_menu_open.set(false);
                                        more_collections_open.set(false);
                                    },
                                }
                                div {
                                    class: "dropdown-menu detail-more-menu",
                                    role: "menu",
                                    if vn.cover_url.is_some() {
                                        button {
                                            class: "dropdown-item detail-menu-btn",
                                            role: "menuitem",
                                            r#type: "button",
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                more_menu_open.set(false);
                                                on_cover_refresh.call(vn.id);
                                            },
                                            "Refresh cover from VNDB"
                                        }
                                    }
                                    if cfg!(target_os = "windows") || vn.launch_mode != LaunchMode::Native {
                                        button {
                                            class: "dropdown-item detail-menu-btn",
                                            role: "menuitem",
                                            r#type: "button",
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                more_menu_open.set(false);
                                                crate::views::spawn_file_dialog(
                                                    || {
                                                        AsyncFileDialog::new()
                                                            .add_filter("Executables", &["exe", "bat", "cmd", "bin", "sh", "AppImage"])
                                                            .add_filter("All files", &["*"])
                                                            .pick_file()
                                                    },
                                                    move |path| {
                                                        on_run_tool.call((
                                                            vn.id,
                                                            path.to_string_lossy().to_string(),
                                                        ));
                                                    },
                                                );
                                            },
                                            if cfg!(target_os = "windows") {
                                                "Run another .exe"
                                            } else {
                                                "Run .exe in prefix"
                                            }
                                        }
                                    }
                                    button {
                                        class: "dropdown-item detail-menu-btn",
                                        role: "menuitem",
                                        r#type: "button",
                                        onclick: {
                                            let url = vndb_url.clone();
                                            move |e| {
                                                e.stop_propagation();
                                                more_menu_open.set(false);
                                                let _ = crate::system::open_url(&url);
                                            }
                                        },
                                        "Open on VNDB"
                                    }
                                    if can_sync_vndb {
                                        button {
                                            class: "dropdown-item detail-menu-btn",
                                            role: "menuitem",
                                            r#type: "button",
                                            onclick: move |e| {
                                                e.stop_propagation();
                                                more_menu_open.set(false);
                                                more_collections_open.set(false);
                                                on_sync_vndb.call(vn.id);
                                            },
                                            "Sync to VNDB"
                                        }
                                    }
                                    button {
                                        class: "dropdown-item detail-menu-btn with-indicator",
                                        role: "menuitem",
                                        r#type: "button",
                                        aria_expanded: if *more_collections_open.read() { "true" } else { "false" },
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            more_collections_open.toggle();
                                        },
                                        span { "Collections" }
                                        span { class: "card-context-chevron",
                                            ChevronDownIcon {
                                                open: *more_collections_open.read(),
                                                size: 13,
                                                collapsed_right: true,
                                            }
                                        }
                                    }
                                    if *more_collections_open.read() {
                                        div { class: "card-context-sublist",
                                            for (col_id, col_name, is_member) in all_collections.iter().cloned() {
                                                button {
                                                    key: "detail-col-{col_id}",
                                                    class: if is_member { "card-context-subitem active" } else { "card-context-subitem" },
                                                    role: "menuitemcheckbox",
                                                    aria_checked: if is_member { "true" } else { "false" },
                                                    r#type: "button",
                                                    onclick: move |e| {
                                                        e.stop_propagation();
                                                        on_toggle_collection.call((col_id, vn.id));
                                                    },
                                                    span { class: "card-context-sublabel", "{col_name}" }
                                                    if is_member {
                                                        span { class: "card-context-check",
                                                            CheckIcon { size: 12 }
                                                        }
                                                    }
                                                }
                                            }
                                            button {
                                                class: "card-context-subitem new-action",
                                                role: "menuitem",
                                                r#type: "button",
                                                onclick: move |e| {
                                                    e.stop_propagation();
                                                    more_menu_open.set(false);
                                                    more_collections_open.set(false);
                                                    on_create_collection_for_vn.call(vn.id);
                                                },
                                                "+ New collection..."
                                            }
                                        }
                                    }
                                    button {
                                        class: "dropdown-item detail-menu-btn",
                                        role: "menuitem",
                                        r#type: "button",
                                        disabled: !has_game_folder,
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            more_menu_open.set(false);
                                            on_open_folder.call(vn.id);
                                        },
                                        "Open folder"
                                    }
                                    hr { class: "menu-separator" }
                                    button {
                                        class: "dropdown-item detail-menu-btn danger",
                                        role: "menuitem",
                                        r#type: "button",
                                        onclick: move |e| {
                                            e.stop_propagation();
                                            more_menu_open.set(false);
                                            delete_is_confirming.set(true);
                                        },
                                        "Delete visual novel"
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

pub(crate) fn extract_release_year(released: Option<&str>) -> Option<&str> {
    let text = released?.trim();
    if text.len() >= 4 && text.as_bytes()[..4].iter().all(u8::is_ascii_digit) {
        Some(&text[..4])
    } else {
        None
    }
}

fn format_started_at(started_at: String) -> String {
    let parsed_time = match chrono::DateTime::parse_from_rfc3339(&started_at) {
        Ok(time) => time,
        Err(_error) => return started_at,
    };
    parsed_time.format("%Y-%m-%d %H:%M").to_string()
}

pub(crate) fn format_approx_length(minutes: u32) -> String {
    if minutes < 60 {
        format!("~{minutes}m")
    } else {
        let hours = (u64::from(minutes) + 30) / 60;
        format!("~{hours}h")
    }
}

pub(crate) fn format_playtime(total_seconds: u64) -> String {
    if total_seconds == 0 {
        return "0m".to_string();
    }
    if total_seconds < 60 {
        return format!("{total_seconds}s");
    }
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    match (hours, minutes) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

fn format_session_duration(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        let minutes = seconds / 60;
        let rem_seconds = seconds % 60;
        if rem_seconds > 0 {
            format!("{minutes}m {rem_seconds}s")
        } else {
            format!("{minutes}m")
        }
    } else {
        let hours = seconds / 3600;
        let minutes = (seconds % 3600) / 60;
        if minutes > 0 {
            format!("{hours}h {minutes}m")
        } else {
            format!("{hours}h")
        }
    }
}

#[component]
fn DescriptionPartView(part: DescriptionPart) -> Element {
    match part {
        DescriptionPart::Text(text) => {
            rsx! {
                span { "{text}" }
            }
        }
        DescriptionPart::Bold(text) => {
            rsx! {
                strong { "{text}" }
            }
        }
        DescriptionPart::Italic(text) => {
            rsx! {
                em { "{text}" }
            }
        }
        DescriptionPart::Link { label, url } => {
            if crate::system::is_safe_url(&url) {
                let target_url = url.clone();
                rsx! {
                    a {
                        href: "{url}",
                        target: "_blank",
                        onclick: move |e| {
                            e.prevent_default();
                            let _ = crate::system::open_url(&target_url);
                        },
                        "{label}"
                    }
                }
            } else {
                rsx! {
                    span { "{label}" }
                }
            }
        }
        DescriptionPart::Spoiler(parts) => {
            rsx! {
                SpoilerText { parts }
            }
        }
    }
}

#[component]
fn SpoilerText(parts: Vec<DescriptionPart>) -> Element {
    let mut is_revealed = use_signal(|| false);
    if *is_revealed.read() {
        rsx! {
            span { class: "spoiler-text revealed",
                for part in parts {
                    DescriptionPartView { part }
                }
            }
        }
    } else {
        rsx! {
            button {
                class: "spoiler-text hidden",
                r#type: "button",
                onclick: move |_| {
                    is_revealed.set(true);
                },
                "Spoiler"
            }
        }
    }
}

fn try_submit_route(
    vn_id: u64,
    existing_routes: &[StoryRoute],
    mut new_route_name: Signal<String>,
    mut route_error_message: Signal<Option<String>>,
    on_route_add: EventHandler<(u64, String)>,
) {
    let route_name = new_route_name.read().trim().to_string();
    if route_name.is_empty() {
        route_error_message.set(Some("Route name is required".to_string()));
        return;
    }
    if existing_routes
        .iter()
        .any(|r| r.name.trim().eq_ignore_ascii_case(&route_name))
    {
        route_error_message.set(Some("Route already exists".to_string()));
        return;
    }
    route_error_message.set(None);
    on_route_add.call((vn_id, route_name));
    new_route_name.set(String::new());
}

#[component]
fn RouteItem(
    vn_id: u64,
    route: StoryRoute,
    is_active: bool,
    on_route_toggle: EventHandler<(u64, String)>,
    on_route_set_active: EventHandler<(u64, Option<String>)>,
    on_route_delete: EventHandler<(u64, String)>,
) -> Element {
    let route_name = route.name.clone();
    let route_name_for_toggle = route.name.clone();
    let route_name_for_active = route.name.clone();
    let route_name_for_delete = route.name.clone();
    let item_class = if is_active {
        "route-item active"
    } else {
        "route-item"
    };
    let name_class = if route.completed {
        "route-name completed"
    } else {
        "route-name"
    };

    rsx! {
        div { class: "{item_class}",
            input {
                class: "route-checkbox",
                r#type: "checkbox",
                checked: route.completed,
                aria_label: if route.completed {
                    format!("Mark {route_name} as incomplete")
                } else {
                    format!("Mark {route_name} as completed")
                },
                onchange: move |_| {
                    on_route_toggle.call((vn_id, route_name_for_toggle.clone()));
                },
            }
            button {
                class: "route-name-btn",
                r#type: "button",
                "data-tooltip": if is_active { "Clear active route" } else { "Set as active route" },
                "data-tooltip-align": "left",
                onclick: move |_| {
                    if is_active {
                        on_route_set_active.call((vn_id, None));
                    } else {
                        on_route_set_active.call((vn_id, Some(route_name_for_active.clone())));
                    }
                },
                span { class: "{name_class}", "{route_name}" }
                if is_active {
                    span { class: "route-active-badge", "Playing" }
                }
            }
            button {
                class: "route-delete-button",
                r#type: "button",
                "data-tooltip": "Delete route",
                "data-tooltip-align": "right",
                aria_label: "Delete route {route_name}",
                onclick: move |_| {
                    on_route_delete.call((vn_id, route_name_for_delete.clone()));
                },
                CloseIcon { size: 11 }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_release_year, format_approx_length, format_playtime};

    #[test]
    fn test_format_approx_length_rounds_hours_and_keeps_short_minutes() {
        assert_eq!(format_approx_length(45), "~45m");
        assert_eq!(format_approx_length(60), "~1h");
        assert_eq!(format_approx_length(1215), "~20h");
        assert_eq!(format_approx_length(1245), "~21h");
    }

    #[test]
    fn test_format_playtime_matches_session_units() {
        assert_eq!(format_playtime(0), "0m");
        assert_eq!(format_playtime(45), "45s");
        assert_eq!(format_playtime(60), "1m");
        assert_eq!(format_playtime(150), "2m");
        assert_eq!(format_playtime(3600), "1h");
        assert_eq!(format_playtime(3 * 3600 + 21 * 60), "3h 21m");
    }

    #[test]
    fn test_extract_release_year() {
        assert_eq!(extract_release_year(Some("2002-11-29")), Some("2002"));
        assert_eq!(extract_release_year(Some("2024")), Some("2024"));
        assert_eq!(extract_release_year(Some("TBA")), None);
        assert_eq!(extract_release_year(Some("99")), None);
        assert_eq!(extract_release_year(None), None);
    }
}
