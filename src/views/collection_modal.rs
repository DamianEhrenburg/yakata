use super::icons::{CloseIcon, PlusIcon};
use crate::covers::local_path_to_asset_url;
use crate::models::Collection;
use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;
use rfd::AsyncFileDialog;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionSavePayload {
    pub id: Option<u64>,
    pub name: String,
    pub collapse_in_all: bool,
    pub cover_path: Option<String>,
    pub vn_ids: Vec<u64>,
}

#[component]
pub fn CollectionModal(
    editing: Option<Collection>,
    initial_vn_ids: Vec<u64>,
    all_novels: Vec<(u64, String)>,
    on_save: EventHandler<CollectionSavePayload>,
    on_delete: EventHandler<u64>,
    on_close: EventHandler<()>,
) -> Element {
    let edit_id = editing.as_ref().map(|c| c.id);
    let init_name = editing.as_ref().map(|c| c.name.clone()).unwrap_or_default();
    let init_collapse = editing.as_ref().is_none_or(|c| c.collapse_in_all);
    let init_cover = editing.as_ref().and_then(|c| c.cover_path.clone());
    let init_selected: HashSet<u64> = match &editing {
        Some(col) => col.vn_ids.iter().copied().collect(),
        None => initial_vn_ids.into_iter().collect(),
    };

    let mut name = use_signal(move || init_name);
    let mut name_error = use_signal(|| false);
    let mut collapse_in_all = use_signal(move || init_collapse);
    let mut cover_path = use_signal(move || init_cover);
    let mut selected_ids = use_signal(move || init_selected);
    let mut novel_filter = use_signal(String::new);
    let mut confirm_delete = use_signal(|| false);

    let filter_lower = novel_filter.read().trim().to_lowercase();
    let filtered_novels: Vec<(u64, String)> = all_novels
        .iter()
        .filter(|(_, title)| {
            filter_lower.is_empty() || title.to_lowercase().contains(&filter_lower)
        })
        .cloned()
        .collect();
    let selected_count = selected_ids.read().len();
    let cover_preview = cover_path
        .read()
        .as_deref()
        .and_then(local_path_to_asset_url);

    let all_novels_for_order = all_novels.clone();
    let submit = move || {
        let trimmed = name.read().trim().to_string();
        if trimmed.is_empty() {
            name_error.set(true);
            return;
        }
        let chosen = selected_ids.read();
        let ordered_ids: Vec<u64> = all_novels_for_order
            .iter()
            .filter_map(|(id, _)| chosen.contains(id).then_some(*id))
            .collect();
        on_save.call(CollectionSavePayload {
            id: edit_id,
            name: trimmed,
            collapse_in_all: *collapse_in_all.read(),
            cover_path: cover_path.read().clone(),
            vn_ids: ordered_ids,
        });
    };
    let mut submit_on_form = submit.clone();

    rsx! {
        div {
            class: "add-vn-overlay",
            onmousedown: move |_| on_close.call(()),
            div {
                class: "collection-modal",
                role: "dialog",
                aria_modal: "true",
                aria_labelledby: "collection-modal-title",
                tabindex: "-1",
                onmousedown: move |e| e.stop_propagation(),
                onkeydown: move |evt| {
                    if evt.key() == Key::Escape {
                        evt.stop_propagation();
                        on_close.call(());
                    }
                },
                div { class: "collection-modal-header",
                    h1 { id: "collection-modal-title",
                        if edit_id.is_some() { "Edit collection" } else { "New collection" }
                    }
                    button {
                        class: "add-vn-close",
                        r#type: "button",
                        aria_label: "Close dialog",
                        onclick: move |_| on_close.call(()),
                        CloseIcon { size: 15 }
                    }
                }

                form {
                    class: "collection-modal-form",
                    onsubmit: move |evt| {
                        evt.prevent_default();
                        submit_on_form();
                    },

                    div { class: "collection-top-row",
                        button {
                            class: "collection-cover-picker",
                            r#type: "button",
                            "data-tooltip": "Choose cover",
                            "data-tooltip-align": "left",
                            aria_label: "Choose custom cover for collection",
                            onclick: move |_| {
                                crate::views::spawn_file_dialog(
                                    || {
                                        AsyncFileDialog::new()
                                            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                                            .pick_file()
                                    },
                                    move |path| {
                                        cover_path.set(Some(path.to_string_lossy().to_string()));
                                    },
                                );
                            },
                            if let Some(ref src) = cover_preview {
                                img {
                                    class: "collection-cover-thumb",
                                    src: "{src}",
                                    alt: "Collection cover preview",
                                    draggable: false,
                                }
                            } else {
                                span { class: "add-vn-thumb-empty",
                                    PlusIcon { size: 16 }
                                    span { "Cover" }
                                }
                            }
                        }

                        div { class: "collection-fields-col",
                            input {
                                id: "collection-name-input",
                                class: if *name_error.read() { "field-invalid" } else { "" },
                                value: "{name}",
                                placeholder: "Collection name (e.g. Higurashi)",
                                aria_label: "Collection name",
                                aria_invalid: if *name_error.read() { "true" } else { "false" },
                                maxlength: "60",
                                onmounted: move |evt| {
                                    let node = evt.data();
                                    spawn(async move {
                                        let _ = node.set_focus(true).await;
                                    });
                                },
                                oninput: move |e| {
                                    let val = e.value();
                                    if !val.trim().is_empty() {
                                        name_error.set(false);
                                    }
                                    name.set(val);
                                },
                            }
                            if *name_error.read() {
                                p { class: "field-error", role: "alert", "A collection name is required" }
                            }
                            label { class: "collection-toggle-row",
                                input {
                                    class: "setting-checkbox",
                                    r#type: "checkbox",
                                    checked: *collapse_in_all.read(),
                                    onchange: move |e| collapse_in_all.set(e.checked()),
                                }
                                span { "Group as one card in All novels" }
                            }
                            if cover_path.read().is_some() {
                                button {
                                    class: "collection-clear-cover-btn",
                                    r#type: "button",
                                    onclick: move |_| cover_path.set(None),
                                    "Reset cover"
                                }
                            }
                        }
                    }

                    div { class: "collection-novels-section",
                        div { class: "collection-novels-header",
                            span { class: "collection-novels-title", "Novels" }
                            span { class: "collection-novels-count", "{selected_count} selected" }
                        }
                        if all_novels.len() > 8 {
                            input {
                                class: "collection-novel-filter",
                                r#type: "search",
                                value: "{novel_filter}",
                                placeholder: "Filter novels...",
                                aria_label: "Filter novels",
                                onkeydown: move |evt| {
                                    if evt.key() == Key::Enter {
                                        evt.prevent_default();
                                    }
                                },
                                oninput: move |e| novel_filter.set(e.value()),
                            }
                        }
                        div { class: "collection-novel-list", role: "group", aria_label: "Select novels for collection",
                            if filtered_novels.is_empty() {
                                p {
                                    class: "collection-novel-empty",
                                    if all_novels.is_empty() {
                                        "No visual novels in library yet."
                                    } else {
                                        "No matching novels."
                                    }
                                }
                            } else {
                                for (vn_id, vn_title) in filtered_novels {
                                    {
                                        let is_checked = selected_ids.read().contains(&vn_id);
                                        rsx! {
                                            label {
                                                key: "{vn_id}",
                                                class: if is_checked { "collection-novel-item checked" } else { "collection-novel-item" },
                                                input {
                                                    class: "setting-checkbox",
                                                    r#type: "checkbox",
                                                    checked: is_checked,
                                                    onchange: move |e| {
                                                        if e.checked() {
                                                            selected_ids.write().insert(vn_id);
                                                        } else {
                                                            selected_ids.write().remove(&vn_id);
                                                        }
                                                    },
                                                }
                                                span { class: "collection-novel-name", "{vn_title}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div { class: "collection-modal-footer",
                        div { class: "collection-footer-left",
                            if let Some(col_id) = edit_id {
                                if *confirm_delete.read() {
                                    button {
                                        class: "collection-delete-btn confirm",
                                        r#type: "button",
                                        onclick: move |_| on_delete.call(col_id),
                                        "Confirm delete"
                                    }
                                    span { class: "collection-delete-note", "Novels stay in library" }
                                } else {
                                    button {
                                        class: "collection-delete-btn",
                                        r#type: "button",
                                        onclick: move |_| confirm_delete.set(true),
                                        "Delete collection"
                                    }
                                }
                            }
                        }
                        div { class: "collection-footer-right",
                            button {
                                class: "collection-cancel-btn",
                                r#type: "button",
                                onclick: move |_| on_close.call(()),
                                "Cancel"
                            }
                            button {
                                class: "collection-save-btn",
                                r#type: "submit",
                                if edit_id.is_some() { "Save" } else { "Create" }
                            }
                        }
                    }
                }
            }
        }
    }
}
