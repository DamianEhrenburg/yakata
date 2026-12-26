use dioxus::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrystalFill {
    Empty,
    Half,
    Full,
}

pub fn crystal_fill_for_slot(slot_index: u8, rating: Option<u8>) -> CrystalFill {
    let score = rating.unwrap_or(0);
    let full_threshold = slot_index.saturating_mul(2);
    if score >= full_threshold {
        CrystalFill::Full
    } else if score + 1 == full_threshold {
        CrystalFill::Half
    } else {
        CrystalFill::Empty
    }
}

pub fn next_rating_on_click(current: Option<u8>, clicked: u8) -> Option<u8> {
    if !(1..=10).contains(&clicked) {
        return current;
    }
    if current == Some(clicked) {
        None
    } else {
        Some(clicked)
    }
}

pub fn rating_label(rating: u8) -> &'static str {
    match rating {
        10 => "Masterpiece",
        9 => "Great",
        8 => "Very Good",
        7 => "Good",
        6 => "Fine",
        5 => "Average",
        4 => "Bad",
        3 => "Very Bad",
        2 => "Horrible",
        1 => "Appalling",
        _ => "",
    }
}

#[component]
pub fn YakataCrystalIcon(
    fill_state: CrystalFill,
    clip_id: String,
    #[props(default = 26)] size: u32,
) -> Element {
    let width = ((size as f32) * 0.72).round().max(1.0) as u32;
    rsx! {
        svg {
            class: "yakata-crystal-svg",
            "aria-hidden": "true",
            width: "{width}",
            height: "{size}",
            view_box: "4 0 16 24",
            fill: "none",
            defs {
                // Split along the pre-rotation axis so half-fills follow the crystal tilt.
                clipPath { id: "{clip_id}",
                    rect { x: "0", y: "0", width: "12", height: "24" }
                }
            }
            g { transform: "rotate(14 12 12)",
                polygon {
                    points: "12,1.5 17.6,10.8 12,22.5 6.4,10.8",
                    fill: "var(--bg-panel-strong)",
                    stroke: "rgba(168, 172, 186, 0.36)",
                    stroke_width: "1.1",
                    stroke_linejoin: "miter",
                }
                line {
                    x1: "12",
                    y1: "2",
                    x2: "12",
                    y2: "22",
                    stroke: "rgba(168, 172, 186, 0.14)",
                    stroke_width: "0.8",
                }
                line {
                    x1: "6.8",
                    y1: "10.8",
                    x2: "17.2",
                    y2: "10.8",
                    stroke: "rgba(168, 172, 186, 0.14)",
                    stroke_width: "0.8",
                }
                if fill_state != CrystalFill::Empty {
                    g {
                        clip_path: if fill_state == CrystalFill::Half {
                            format!("url(#{clip_id})")
                        } else {
                            String::new()
                        },
                        polygon {
                            points: "12,10.8 6.4,10.8 12,22.5",
                            fill: "color-mix(in oklab, var(--accent) 68%, black)",
                        }
                        polygon {
                            points: "12,1.5 6.4,10.8 12,10.8",
                            fill: "var(--accent)",
                        }
                        polygon {
                            points: "12,10.8 17.6,10.8 12,22.5",
                            fill: "var(--accent-strong)",
                        }
                        polygon {
                            points: "12,1.5 17.6,10.8 12,10.8",
                            fill: "var(--link-text)",
                        }
                        polygon {
                            points: "12,5.2 14.7,10.8 12,17.2 9.3,10.8",
                            fill: "rgba(255, 255, 255, 0.16)",
                        }
                        polygon {
                            points: "12,1.5 17.6,10.8 12,22.5 6.4,10.8",
                            fill: "none",
                            stroke: "rgba(255, 255, 255, 0.52)",
                            stroke_width: "0.95",
                            stroke_linejoin: "miter",
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn CrystalRatingPicker(
    scope_id: String,
    rating: Option<u8>,
    #[props(default = false)] compact: bool,
    on_change: EventHandler<Option<u8>>,
) -> Element {
    let mut hovered = use_signal(|| None::<u8>);
    let display_rating = (*hovered.read()).or(rating);
    let crystal_size = if compact { 24 } else { 26 };

    rsx! {
        div {
            class: if compact {
                "crystal-rating-picker compact"
            } else {
                "crystal-rating-picker"
            },
            role: "group",
            aria_label: "Rating from 1 to 10",
            onmouseleave: move |_| hovered.set(None),
            div { class: "crystal-rating-track",
                for slot in 1..=5u8 {
                    {
                        let left_val = slot * 2 - 1;
                        let right_val = slot * 2;
                        let fill_state = crystal_fill_for_slot(slot, display_rating);
                        let clip_id = format!("crystal-half-{scope_id}-{slot}");
                        let left_label = format!("Rate {left_val} out of 10 ({})", rating_label(left_val));
                        let right_label = format!("Rate {right_val} out of 10 ({})", rating_label(right_val));
                        rsx! {
                            div {
                                key: "{slot}",
                                class: if fill_state != CrystalFill::Empty {
                                    "crystal-slot active"
                                } else {
                                    "crystal-slot"
                                },
                                YakataCrystalIcon { fill_state, clip_id, size: crystal_size }
                                button {
                                    class: "crystal-hit-btn left",
                                    r#type: "button",
                                    aria_label: "{left_label}",
                                    onmouseenter: move |_| hovered.set(Some(left_val)),
                                    onclick: move |_| {
                                        let next = next_rating_on_click(rating, left_val);
                                        if next.is_none() {
                                            hovered.set(None);
                                        }
                                        on_change.call(next);
                                    },
                                }
                                button {
                                    class: "crystal-hit-btn right",
                                    r#type: "button",
                                    aria_label: "{right_label}",
                                    onmouseenter: move |_| hovered.set(Some(right_val)),
                                    onclick: move |_| {
                                        let next = next_rating_on_click(rating, right_val);
                                        if next.is_none() {
                                            hovered.set(None);
                                        }
                                        on_change.call(next);
                                    },
                                }
                            }
                        }
                    }
                }
            }
            div { class: "crystal-rating-readout",
                if let Some(score) = display_rating {
                    span { class: "crystal-score-num", "{score}" }
                    if !compact {
                        span { class: "crystal-score-word", "{rating_label(score)}" }
                    }
                } else {
                    span {
                        class: "crystal-score-empty",
                        if compact { "None" } else { "Unrated" }
                    }
                }
            }
        }
    }
}

#[component]
pub fn ScoreCrystalBadgeIcon(#[props(default = 16)] size: u32) -> Element {
    let width = ((size as f32) * 0.65).round().max(1.0) as u32;
    rsx! {
        svg {
            class: "score-crystal-badge-icon",
            "aria-hidden": "true",
            width: "{width}",
            height: "{size}",
            view_box: "4.5 0.5 15 23",
            fill: "none",
            g { transform: "rotate(14 12 12)",
                polygon {
                    points: "12,1.5 17.6,10.8 12,22.5 6.4,10.8",
                    fill: "var(--accent-strong)",
                    stroke: "rgba(255, 255, 255, 0.84)",
                    stroke_width: "1.25",
                }
                polygon {
                    points: "12,1.5 17.6,10.8 12,10.8",
                    fill: "var(--link-text)",
                }
                polygon {
                    points: "12,10.8 6.4,10.8 12,22.5",
                    fill: "color-mix(in oklab, var(--accent) 76%, black)",
                }
            }
        }
    }
}

#[component]
pub fn BookmarkRibbonIcon(
    filled: bool,
    #[props(default = 18)] width: u32,
    #[props(default = 24)] height: u32,
) -> Element {
    rsx! {
        svg {
            class: if filled { "bookmark-ribbon-svg active" } else { "bookmark-ribbon-svg" },
            "aria-hidden": "true",
            width: "{width}",
            height: "{height}",
            view_box: "0 0 20 26",
            fill: "none",
            path {
                d: "M2.5 1H17.5V24L10 18.2L2.5 24V1Z",
                fill: if filled { "var(--accent)" } else { "color-mix(in oklab, var(--bg-panel-solid) 76%, transparent)" },
                stroke: if filled { "var(--link-text)" } else { "currentColor" },
                stroke_width: "1.5",
                stroke_linejoin: "miter",
            }
        }
    }
}

#[component]
pub fn BookmarkActionIcon(filled: bool, #[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: if filled { "currentColor" } else { "none" },
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z" }
        }
    }
}

#[component]
pub fn EditIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" }
            path { d: "m15 5 4 4" }
        }
    }
}

#[component]
pub fn CloseIcon(#[props(default = 13)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M18 6 6 18" }
            path { d: "m6 6 12 12" }
        }
    }
}

#[component]
pub fn ArrowUpRightIcon(#[props(default = 12)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M7 17 17 7" }
            path { d: "M7 7h10v10" }
        }
    }
}

#[component]
pub fn ArrowLeftIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "m12 19-7-7 7-7" }
            path { d: "M19 12H5" }
        }
    }
}

#[component]
pub fn GridViewIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            rect { x: "3", y: "3", width: "7", height: "7", rx: "1" }
            rect { x: "14", y: "3", width: "7", height: "7", rx: "1" }
            rect { x: "3", y: "14", width: "7", height: "7", rx: "1" }
            rect { x: "14", y: "14", width: "7", height: "7", rx: "1" }
        }
    }
}

#[component]
pub fn ListViewIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M8 6h13" }
            path { d: "M8 12h13" }
            path { d: "M8 18h13" }
            path { d: "M3 6h.01" }
            path { d: "M3 12h.01" }
            path { d: "M3 18h.01" }
        }
    }
}

#[component]
pub fn StackIcon(#[props(default = 13)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z" }
            path { d: "m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65" }
            path { d: "m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65" }
        }
    }
}

#[component]
pub fn CheckIcon(#[props(default = 12)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2.2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M20 6 9 17l-5-5" }
        }
    }
}

#[component]
pub fn PlusIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M5 12h14" }
            path { d: "M12 5v14" }
        }
    }
}

#[component]
pub fn MinusIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M5 12h14" }
        }
    }
}

#[component]
pub fn SortArrowIcon(descending: bool, #[props(default = 15)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            if descending {
                path { d: "M12 5v14" }
                path { d: "m19 12-7 7-7-7" }
            } else {
                path { d: "m5 12 7-7 7 7" }
                path { d: "M12 19V5" }
            }
        }
    }
}

#[component]
pub fn ChevronDownIcon(
    open: bool,
    #[props(default = 14)] size: u32,
    #[props(default = false)] collapsed_right: bool,
) -> Element {
    let class_name = match (collapsed_right, open) {
        (true, true) => "disclosure-chevron open",
        (true, false) => "disclosure-chevron",
        (false, true) => "dropdown-chevron open",
        (false, false) => "dropdown-chevron",
    };
    rsx! {
        svg {
            class: "{class_name}",
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "m6 9 6 6 6-6" }
        }
    }
}

#[component]
pub fn MoreDotsIcon(#[props(default = 18)] size: u32) -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "currentColor",
            circle { cx: "5", cy: "12", r: "1.8" }
            circle { cx: "12", cy: "12", r: "1.8" }
            circle { cx: "19", cy: "12", r: "1.8" }
        }
    }
}

#[component]
pub fn WindowMinIcon() -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "11",
            height: "11",
            view_box: "0 0 12 12",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.25",
            stroke_linecap: "round",
            line { x1: "2", y1: "6", x2: "10", y2: "6" }
        }
    }
}

#[component]
pub fn WindowMaxIcon() -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "11",
            height: "11",
            view_box: "0 0 12 12",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.25",
            stroke_linecap: "round",
            rect { x: "2.2", y: "2.2", width: "7.6", height: "7.6" }
        }
    }
}

#[component]
pub fn WindowCloseIcon() -> Element {
    rsx! {
        svg {
            "aria-hidden": "true",
            width: "11",
            height: "11",
            view_box: "0 0 12 12",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.25",
            stroke_linecap: "round",
            line { x1: "2.5", y1: "2.5", x2: "9.5", y2: "9.5" }
            line { x1: "9.5", y1: "2.5", x2: "2.5", y2: "9.5" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crystal_fill_for_slot_half_steps() {
        assert_eq!(crystal_fill_for_slot(1, None), CrystalFill::Empty);
        assert_eq!(crystal_fill_for_slot(1, Some(1)), CrystalFill::Half);
        assert_eq!(crystal_fill_for_slot(1, Some(2)), CrystalFill::Full);
        assert_eq!(crystal_fill_for_slot(4, Some(7)), CrystalFill::Half);
        assert_eq!(crystal_fill_for_slot(5, Some(7)), CrystalFill::Empty);
        assert_eq!(crystal_fill_for_slot(5, Some(10)), CrystalFill::Full);
    }

    #[test]
    fn test_next_rating_on_click_toggles_active_value() {
        assert_eq!(next_rating_on_click(None, 7), Some(7));
        assert_eq!(next_rating_on_click(Some(7), 7), None);
        assert_eq!(next_rating_on_click(Some(7), 8), Some(8));
        assert_eq!(next_rating_on_click(Some(7), 0), Some(7));
        assert_eq!(next_rating_on_click(Some(7), 11), Some(7));
    }
}
