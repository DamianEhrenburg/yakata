use super::icons::ChevronDownIcon;
use dioxus::html::input_data::keyboard_types::Key;
use dioxus::prelude::*;
use std::rc::Rc;

const DROPDOWN_FLIP_THRESHOLD: f64 = 290.0;

fn should_flip_up(trigger_top: f64, trigger_bottom: f64, viewport_height: f64) -> bool {
    let space_below = viewport_height - trigger_bottom;
    space_below < DROPDOWN_FLIP_THRESHOLD && trigger_top > space_below
}

#[derive(Clone, PartialEq, Debug)]
pub struct DropdownOption {
    pub value: String,
    pub label: String,
}

impl DropdownOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[component]
pub fn Dropdown(
    #[props(default)] class: String,
    options: Vec<DropdownOption>,
    selected_value: String,
    on_select: EventHandler<String>,
) -> Element {
    let mut is_open = use_signal(|| false);
    let mut open_upward = use_signal(|| false);
    let mut open_token = use_signal(|| 0u64);
    let mut trigger_node = use_signal(|| None::<Rc<MountedData>>);
    let force_up = class.split_whitespace().any(|token| token == "drop-up");

    let current_label = options
        .iter()
        .find(|opt| opt.value == selected_value)
        .map(|opt| opt.label.clone())
        .unwrap_or_else(|| selected_value.clone());
    let drop_up_active = force_up || *open_upward.read();

    rsx! {
        div {
            class: match (*is_open.read(), drop_up_active && !force_up) {
                (true, true) => format!("custom-dropdown open drop-up {class}"),
                (true, false) => format!("custom-dropdown open {class}"),
                (false, _) => format!("custom-dropdown {class}"),
            },
            tabindex: "-1",
            onkeydown: move |evt| {
                if !*is_open.read() {
                    return;
                }
                match evt.key() {
                    Key::Escape => {
                        evt.stop_propagation();
                        let next_token = *open_token.read() + 1;
                        open_token.set(next_token);
                        is_open.set(false);
                        if let Some(node) = trigger_node.read().clone() {
                            spawn(async move {
                                let _ = node.set_focus(true).await;
                            });
                        }
                    }
                    Key::ArrowDown | Key::ArrowUp => {
                        evt.prevent_default();
                        evt.stop_propagation();
                        let forward = evt.key() == Key::ArrowDown;
                        let js = format!(
                            r#"(function(forward) {{
                                const dd = document.querySelector('.custom-dropdown.open');
                                if (!dd) return;
                                const items = Array.from(dd.querySelectorAll('.dropdown-item'));
                                if (!items.length) return;
                                const idx = items.indexOf(document.activeElement);
                                const next = idx < 0
                                    ? (forward ? 0 : items.length - 1)
                                    : (idx + (forward ? 1 : -1) + items.length) % items.length;
                                items[next].focus();
                            }})({forward});"#
                        );
                        document::eval(&js);
                    }
                    Key::Tab => {
                        let next_token = *open_token.read() + 1;
                        open_token.set(next_token);
                        is_open.set(false);
                    }
                    _ => {}
                }
            },
            button {
                r#type: "button",
                aria_haspopup: "listbox",
                aria_expanded: if *is_open.read() { "true" } else { "false" },
                class: if *is_open.read() {
                    "dropdown-trigger open"
                } else {
                    "dropdown-trigger"
                },
                onmounted: move |evt| {
                    trigger_node.set(Some(evt.data()));
                },
                onclick: move |e| {
                    e.stop_propagation();
                    let next_token = *open_token.read() + 1;
                    open_token.set(next_token);
                    if *is_open.read() {
                        is_open.set(false);
                        return;
                    }
                    if force_up {
                        open_upward.set(true);
                        is_open.set(true);
                        return;
                    }
                    let node_opt = trigger_node.read().clone();
                    spawn(async move {
                        let flip_up = if let Some(node) = node_opt {
                            let rect = node.get_client_rect().await.ok();
                            let bounds = document::eval(
                                r#"
                                const el = document.activeElement?.closest('.custom-dropdown') || null;
                                const scroller = el ? el.closest('.detail-scroll, .add-vn-panel, .add-vn-form-col') : null;
                                if (scroller) {
                                    const sr = scroller.getBoundingClientRect();
                                    return [Math.max(0, sr.top), Math.min(window.innerHeight, sr.bottom)];
                                }
                                return [0, window.innerHeight];
                                "#,
                            )
                            .join::<(f64, f64)>()
                            .await
                            .ok();
                            match (rect, bounds) {
                                (Some(r), Some((bound_top, bound_bottom))) => {
                                    should_flip_up(
                                        r.origin.y - bound_top,
                                        r.origin.y + r.size.height - bound_top,
                                        bound_bottom - bound_top,
                                    )
                                }
                                _ => false,
                            }
                        } else {
                            false
                        };
                        if *open_token.read() != next_token {
                            return;
                        }
                        open_upward.set(flip_up);
                        is_open.set(true);
                    });
                },
                span { class: "dropdown-label",
                    span { class: "dropdown-label-main", "{current_label}" }
                }
                ChevronDownIcon { open: *is_open.read() }
            }
            if *is_open.read() {
                div {
                    class: "dropdown-backdrop",
                    onclick: move |e| {
                        e.stop_propagation();
                        let next_token = *open_token.read() + 1;
                        open_token.set(next_token);
                        is_open.set(false);
                    },
                    onwheel: move |_| {
                        let next_token = *open_token.read() + 1;
                        open_token.set(next_token);
                        is_open.set(false);
                    },
                }
                div {
                    class: "dropdown-menu",
                    role: "listbox",
                    for opt in options {
                        {
                            let val = opt.value.clone();
                            let is_selected = val == selected_value;
                            let item_class = if is_selected {
                                "dropdown-item selected"
                            } else {
                                "dropdown-item"
                            };
                            rsx! {
                                button {
                                    r#type: "button",
                                    role: "option",
                                    aria_selected: if is_selected { "true" } else { "false" },
                                    class: "{item_class}",
                                    onclick: {
                                        let val = val.clone();
                                        move |e| {
                                            e.stop_propagation();
                                            let next_token = *open_token.read() + 1;
                                            open_token.set(next_token);
                                            on_select.call(val.clone());
                                            is_open.set(false);
                                            if let Some(node) = trigger_node.read().clone() {
                                                spawn(async move {
                                                    let _ = node.set_focus(true).await;
                                                });
                                            }
                                        }
                                    },
                                    span { class: "dropdown-item-main", "{opt.label}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::should_flip_up;

    #[test]
    fn test_should_flip_up_near_bottom_edge() {
        assert!(should_flip_up(915.0, 955.0, 1040.0));
        assert!(!should_flip_up(80.0, 128.0, 1040.0));
        assert!(!should_flip_up(40.0, 80.0, 200.0));
    }
}
