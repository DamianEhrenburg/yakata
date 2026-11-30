use dioxus::prelude::*;

#[component]
pub fn ScoreCrystalBadgeIcon(#[props(default = 16)] size: u32) -> Element {
    let width = ((size as f32) * 0.65).round().max(1.0) as u32;
    rsx! {
        svg {
            class: "score-crystal-badge-icon",
            width: "{width}",
            height: "{size}",
            view_box: "4.5 0.5 15 23",
            fill: "none",
            g { transform: "rotate(14 12 12)",
                polygon {
                    points: "12,1.5 17.6,10.8 12,22.5 6.4,10.8",
                    fill: "#b8243c",
                    stroke: "rgba(248, 224, 230, 0.92)",
                    stroke_width: "1.25",
                }
                polygon {
                    points: "12,1.5 17.6,10.8 12,10.8",
                    fill: "#e5566e",
                }
                polygon {
                    points: "12,10.8 6.4,10.8 12,22.5",
                    fill: "#781224",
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
            width: "{width}",
            height: "{height}",
            view_box: "0 0 20 26",
            fill: "none",
            path {
                d: "M2.5 1H17.5V24L10 18.2L2.5 24V1Z",
                fill: if filled { "#9b1b30" } else { "rgba(14, 15, 22, 0.72)" },
                stroke: if filled { "#e2687c" } else { "currentColor" },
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
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: if filled { "currentColor" } else { "none" },
            stroke: "currentColor",
            stroke_width: "1.9",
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
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.9",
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
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2.1",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "M18 6 6 18" }
            path { d: "m6 6 12 12" }
        }
    }
}

#[component]
pub fn PlusIcon(#[props(default = 14)] size: u32) -> Element {
    rsx! {
        svg {
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2.1",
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
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2.1",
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
            width: "{size}",
            height: "{size}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2.1",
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
pub fn WindowMinIcon() -> Element {
    rsx! {
        svg {
            width: "11",
            height: "11",
            view_box: "0 0 12 12",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.2",
            line { x1: "2", y1: "6", x2: "10", y2: "6" }
        }
    }
}

#[component]
pub fn WindowMaxIcon() -> Element {
    rsx! {
        svg {
            width: "11",
            height: "11",
            view_box: "0 0 12 12",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.2",
            rect { x: "2.2", y: "2.2", width: "7.6", height: "7.6" }
        }
    }
}

#[component]
pub fn WindowCloseIcon() -> Element {
    rsx! {
        svg {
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
