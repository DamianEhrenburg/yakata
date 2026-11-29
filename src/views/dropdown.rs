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
    pub sublabel: Option<String>,
}

impl DropdownOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            sublabel: None,
        }
    }

    pub fn with_sublabel(
        value: impl Into<String>,
        label: impl Into<String>,
        sublabel: impl Into<String>,
    ) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            sublabel: Some(sublabel.into()),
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
    let mut trigger_node = use_signal(|| None::<Rc<MountedData>>);
    let force_up = class.split_whitespace().any(|token| token == "drop-up");

    let selected_opt = options.iter().find(|opt| opt.value == selected_value);
    let current_label = selected_opt
        .map(|opt| opt.label.clone())
        .unwrap_or_else(|| selected_value.clone());
    let current_sublabel = selected_opt.and_then(|opt| opt.sublabel.clone());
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
                if evt.key().to_string() == "Escape" && *is_open.read() {
                    is_open.set(false);
                }
            },
            button {
                r#type: "button",
                class: if *is_open.read() {
                    format!("dropdown-trigger open val-{selected_value}")
                } else {
                    format!("dropdown-trigger val-{selected_value}")
                },
                onmounted: move |evt| {
                    trigger_node.set(Some(evt.data()));
                },
                onclick: move |e| {
                    e.stop_propagation();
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
                            let viewport_h = document::eval("return window.innerHeight;")
                                .join::<f64>()
                                .await
                                .ok();
                            match (rect, viewport_h) {
                                (Some(r), Some(vh)) => {
                                    should_flip_up(r.origin.y, r.origin.y + r.size.height, vh)
                                }
                                _ => false,
                            }
                        } else {
                            false
                        };
                        open_upward.set(flip_up);
                        is_open.set(true);
                    });
                },
                span { class: "dropdown-label",
                    span { class: "dropdown-label-main", "{current_label}" }
                    if let Some(sub) = current_sublabel {
                        span { class: "dropdown-label-sub", "{sub}" }
                    }
                }
                svg {
                    class: if *is_open.read() { "dropdown-chevron open" } else { "dropdown-chevron" },
                    view_box: "0 0 24 24",
                    fill: "none",
                    stroke: "currentColor",
                    stroke_width: "2.2",
                    stroke_linecap: "round",
                    stroke_linejoin: "round",
                    path { d: "m6 9 6 6 6-6" }
                }
            }
            if *is_open.read() {
                div {
                    class: "dropdown-backdrop",
                    onclick: move |e| {
                        e.stop_propagation();
                        is_open.set(false);
                    },
                    onwheel: move |_| {
                        is_open.set(false);
                    },
                }
                div { class: "dropdown-menu",
                    for opt in options {
                        {
                            let val = opt.value.clone();
                            let is_selected = val == selected_value;
                            let item_class = if is_selected {
                                format!("dropdown-item selected val-{val}")
                            } else {
                                format!("dropdown-item val-{val}")
                            };
                            rsx! {
                                div {
                                    class: "{item_class}",
                                    onclick: {
                                        let val = val.clone();
                                        move |e| {
                                            e.stop_propagation();
                                            on_select.call(val.clone());
                                            is_open.set(false);
                                        }
                                    },
                                    span { class: "dropdown-item-main", "{opt.label}" }
                                    if let Some(sub) = opt.sublabel.as_ref() {
                                        span { class: "dropdown-item-sub", "{sub}" }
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
