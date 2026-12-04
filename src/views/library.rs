use super::icons::{BookmarkRibbonIcon, PlusIcon, ScoreCrystalBadgeIcon};
use crate::game_process::resolve_vn_folder;
use crate::models::{NovelStatus, VisualNovel};
use base64::Engine;
use dioxus::html::input_data::keyboard_types::{Code, Key, Modifiers};
use dioxus::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Mutex, OnceLock};

const CONTEXT_MENU_EST_WIDTH: f64 = 196.0;
const CONTEXT_MENU_EST_HEIGHT: f64 = 172.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct CardContextMenuState {
    vn_id: u64,
    left: f64,
    top: f64,
}

pub(crate) fn format_library_count(displayed: usize, total: usize) -> String {
    if displayed != total {
        format!("{displayed} / {total}")
    } else {
        total.to_string()
    }
}

fn clamp_context_menu_position(
    click_x: f64,
    click_y: f64,
    viewport_w: f64,
    viewport_h: f64,
    menu_w: f64,
    menu_h: f64,
) -> (f64, f64) {
    const EDGE_MARGIN: f64 = 8.0;
    let max_left = (viewport_w - menu_w - EDGE_MARGIN).max(EDGE_MARGIN);
    let max_top = (viewport_h - menu_h - EDGE_MARGIN).max(EDGE_MARGIN);
    let raw_left = if click_x + menu_w > viewport_w - EDGE_MARGIN {
        click_x - menu_w
    } else {
        click_x
    };
    let raw_top = if click_y + menu_h > viewport_h - EDGE_MARGIN {
        click_y - menu_h
    } else {
        click_y
    };
    (
        raw_left.clamp(EDGE_MARGIN, max_left),
        raw_top.clamp(EDGE_MARGIN, max_top),
    )
}

#[component]
pub fn LibraryView(
    vns: Vec<VisualNovel>,
    total_vns_count: usize,
    selected_vn_id: Option<u64>,
    running_vn_ids: HashSet<u64>,
    blur_nsfw: bool,
    on_select: EventHandler<u64>,
    on_launch: EventHandler<u64>,
    on_toggle_favourite: EventHandler<u64>,
    on_mark_completed: EventHandler<u64>,
    on_open_folder: EventHandler<u64>,
    on_open_add_form: EventHandler<()>,
    on_reset_filters: EventHandler<()>,
    on_reorder: EventHandler<(u64, Option<u64>)>,
) -> Element {
    let mut context_menu = use_signal(|| None::<CardContextMenuState>);
    let mut reorder_announcement = use_signal(String::new);
    let active_menu = *context_menu.read();
    let vns_for_keys = vns.clone();

    let _dnd_eval = use_future(move || {
        let on_reorder = on_reorder;
        async move {
            let mut eval = document::eval(
                r#"
                window.__yakataOnReorder = (draggedId, beforeId) => {
                    dioxus.send([draggedId, beforeId]);
                };
                if (!window.__yakataGridDndBound) {
                    window.__yakataGridDndBound = true;
                    let state = null;
                    let suppressClickUntil = 0;

                    function resolveHoverIndex(items, scrollDelta, clientX, clientY) {
                        // Direct hit test against grid slot rects first
                        for (let i = 0; i < items.length; i++) {
                            const s = items[i];
                            const top = s.top - scrollDelta;
                            const bottom = s.bottom - scrollDelta;
                            if (clientX >= s.left && clientX <= s.right && clientY >= top && clientY <= bottom) {
                                return i;
                            }
                        }
                        // Fallback when pointer is in grid gap or outside grid edge: nearest slot center
                        let bestIdx = 0;
                        let bestDist = Infinity;
                        for (let i = 0; i < items.length; i++) {
                            const s = items[i];
                            const cx = (s.left + s.right) / 2;
                            const cy = (s.top + s.bottom) / 2 - scrollDelta;
                            const dx = clientX - cx;
                            const dy = clientY - cy;
                            const d = dx * dx + dy * dy;
                            if (d < bestDist) {
                                bestDist = d;
                                bestIdx = i;
                            }
                        }
                        return bestIdx;
                    }

                    function applyLiveSlotTransforms(hoverIdx) {
                        const { items, dragIdx } = state;
                        state.hoverIdx = hoverIdx;
                        for (let i = 0; i < items.length; i++) {
                            let targetSlot = i;
                            if (i === dragIdx) {
                                targetSlot = hoverIdx;
                            } else if (dragIdx < hoverIdx && i > dragIdx && i <= hoverIdx) {
                                targetSlot = i - 1;
                            } else if (dragIdx > hoverIdx && i >= hoverIdx && i < dragIdx) {
                                targetSlot = i + 1;
                            }
                            const dx = Math.round(items[targetSlot].left - items[i].left);
                            const dy = Math.round(items[targetSlot].top - items[i].top);
                            items[i].el.style.transform = (dx === 0 && dy === 0) ? '' : `translate3d(${dx}px, ${dy}px, 0)`;
                        }
                    }

                    function updateDragPosition(clientX, clientY) {
                        if (!state || !state.active) return;
                        const dx = Math.round(clientX - state.startX);
                        const dy = Math.round(clientY - state.startY);
                        state.clone.style.transform = `translate3d(${dx}px, ${dy}px, 0) scale(1.03)`;
                        const scrollDelta = state.scroller ? state.scroller.scrollTop - state.startScrollTop : 0;
                        const nextIdx = resolveHoverIndex(state.items, scrollDelta, clientX, clientY);
                        if (nextIdx !== state.hoverIdx) {
                            applyLiveSlotTransforms(nextIdx);
                        }
                    }

                    function clearLiveStyles(cur, immediate) {
                        if (immediate) {
                            cur.grid.classList.add('no-reorder-transition');
                        }
                        for (const item of cur.items) {
                            item.el.style.transform = '';
                        }
                        cur.card.classList.remove('is-drag-source');
                        cur.grid.classList.remove('is-reordering');
                        if (immediate) {
                            void cur.grid.offsetHeight;
                            cur.grid.classList.remove('no-reorder-transition');
                        }
                    }

                    function cleanupDrag(commit) {
                        if (!state) return;
                        const cur = state;
                        state = null;
                        if (cur.rafId) cancelAnimationFrame(cur.rafId);
                        if (cur.clone) cur.clone.remove();
                        document.body.classList.remove('grid-dragging');
                        if (cur.active) {
                            suppressClickUntil = performance.now() + 200;
                        }
                        const moved = cur.active && cur.hoverIdx !== cur.dragIdx;
                        if (commit && moved) {
                            const targetIdx = cur.hoverIdx;
                            const beforeId = targetIdx < cur.dragIdx
                                ? cur.items[targetIdx].id
                                : (targetIdx + 1 < cur.items.length ? cur.items[targetIdx + 1].id : null);
                            let finished = false;
                            const finishStyles = () => {
                                if (finished) return;
                                finished = true;
                                observer.disconnect();
                                clearLiveStyles(cur, true);
                            };
                            const observer = new MutationObserver(() => finishStyles());
                            observer.observe(cur.grid, { childList: true });
                            setTimeout(finishStyles, 120);
                            try {
                                if (window.__yakataOnReorder) {
                                    window.__yakataOnReorder(cur.draggedId, beforeId);
                                    return;
                                }
                            } catch (_) {}
                            finishStyles();
                            return;
                        }
                        if (cur.active) {
                            clearLiveStyles(cur, false);
                        }
                    }

                    function autoScrollLoop() {
                        if (!state || !state.active) return;
                        const scroller = state.scroller;
                        if (scroller) {
                            const rect = scroller.getBoundingClientRect();
                            const edge = 64;
                            let delta = 0;
                            if (state.clientY < rect.top + edge) {
                                const factor = Math.min(1.8, (rect.top + edge - state.clientY) / edge);
                                delta = -Math.ceil(12 * factor);
                            } else if (state.clientY > rect.bottom - edge) {
                                const factor = Math.min(1.8, (state.clientY - (rect.bottom - edge)) / edge);
                                delta = Math.ceil(12 * factor);
                            }
                            if (delta !== 0) {
                                scroller.scrollTop += delta;
                                updateDragPosition(state.clientX, state.clientY);
                            }
                        }
                        state.rafId = requestAnimationFrame(autoScrollLoop);
                    }

                    document.addEventListener('dragstart', (e) => {
                        if (e.target && e.target.closest && e.target.closest('.vn-grid')) {
                            e.preventDefault();
                        }
                    });

                    document.addEventListener('pointerdown', (e) => {
                        if (e.button !== 0 || e.isPrimary === false) return;
                        if (e.target.closest('button, input, select, textarea, a')) return;
                        const card = e.target.closest('.vn-card[data-vn-id]');
                        const grid = card ? card.closest('.vn-grid') : null;
                        if (!card || !grid || grid.querySelectorAll('.vn-card[data-vn-id]').length < 2) return;
                        const scroller = grid.closest('.library-section');
                        state = {
                            pointerId: e.pointerId,
                            card,
                            grid,
                            scroller,
                            draggedId: Number(card.dataset.vnId),
                            startX: e.clientX,
                            startY: e.clientY,
                            clientX: e.clientX,
                            clientY: e.clientY,
                            startScrollTop: scroller ? scroller.scrollTop : 0,
                            items: [],
                            dragIdx: 0,
                            hoverIdx: 0,
                            clone: null,
                            active: false,
                            rafId: 0,
                        };
                    });

                    document.addEventListener('pointermove', (e) => {
                        if (!state || e.pointerId !== state.pointerId) return;
                        state.clientX = e.clientX;
                        state.clientY = e.clientY;
                        if (!state.active) {
                            if (Math.hypot(e.clientX - state.startX, e.clientY - state.startY) < 6) return;
                            const cards = Array.from(state.grid.querySelectorAll('.vn-card[data-vn-id]'));
                            state.items = cards.map((el) => {
                                const r = el.getBoundingClientRect();
                                return {
                                    el,
                                    id: Number(el.dataset.vnId),
                                    left: r.left,
                                    right: r.right,
                                    top: r.top,
                                    bottom: r.bottom,
                                    width: r.width,
                                    height: r.height,
                                };
                            });
                            state.dragIdx = state.items.findIndex((it) => it.el === state.card);
                            if (state.dragIdx < 0) {
                                state = null;
                                return;
                            }
                            state.hoverIdx = state.dragIdx;
                            state.startScrollTop = state.scroller ? state.scroller.scrollTop : 0;

                            const slot = state.items[state.dragIdx];
                            const clone = state.card.cloneNode(true);
                            clone.removeAttribute('data-vn-id');
                            clone.removeAttribute('tabindex');
                            clone.setAttribute('aria-hidden', 'true');
                            clone.classList.remove('is-drag-source');
                            clone.classList.add('vn-card-drag-clone');
                            clone.style.left = `${slot.left}px`;
                            clone.style.top = `${slot.top}px`;
                            clone.style.width = `${slot.width}px`;
                            clone.style.height = `${slot.height}px`;
                            document.body.appendChild(clone);
                            state.clone = clone;

                            state.active = true;
                            state.grid.classList.add('is-reordering');
                            state.card.classList.add('is-drag-source');
                            document.body.classList.add('grid-dragging');
                            state.rafId = requestAnimationFrame(autoScrollLoop);
                        }
                        updateDragPosition(e.clientX, e.clientY);
                    });

                    document.addEventListener('pointerup', (e) => {
                        if (!state || e.pointerId !== state.pointerId) return;
                        cleanupDrag(true);
                    });

                    document.addEventListener('pointercancel', (e) => {
                        if (!state || e.pointerId !== state.pointerId) return;
                        cleanupDrag(false);
                    });

                    document.addEventListener('keydown', (e) => {
                        if (state && state.active && e.key === 'Escape') {
                            e.preventDefault();
                            e.stopPropagation();
                            cleanupDrag(false);
                        }
                    }, true);

                    document.addEventListener('click', (e) => {
                        if (performance.now() < suppressClickUntil && e.target.closest('.vn-grid')) {
                            e.preventDefault();
                            e.stopPropagation();
                        }
                    }, true);
                }
                "#,
            );
            while let Ok((dragged_id, before_id)) = eval.recv::<(u64, Option<u64>)>().await {
                on_reorder.call((dragged_id, before_id));
            }
        }
    });

    let context_target = active_menu
        .and_then(|menu| vns.iter().find(|vn| vn.id == menu.vn_id).cloned())
        .zip(active_menu);

    rsx! {
        section { class: "library-section",
            if total_vns_count == 0 {
                div { class: "library-empty-state",
                    h3 { "No visual novels yet" }
                    p { "Add a novel from VNDB or point to a local executable." }
                    button {
                        class: "library-empty-button",
                        r#type: "button",
                        onclick: move |_| on_open_add_form.call(()),
                        PlusIcon { size: 15 }
                        span { "Add visual novel" }
                    }
                }
            } else if vns.is_empty() {
                div { class: "library-empty-state",
                    h3 { "No matching novels" }
                    p { "Adjust the search query, shelf, or tag filter." }
                    button {
                        class: "library-empty-button",
                        r#type: "button",
                        onclick: move |_| on_reset_filters.call(()),
                        "Reset filters"
                    }
                }
            } else {
                p { class: "visually-hidden", role: "status", "{reorder_announcement}" }
                div { class: "vn-grid",
                    for (idx, vn) in vns.into_iter().enumerate() {
                        {
                            let vn_id = vn.id;
                            let vn_title_for_key = vn.title.clone();
                            let prev_id = idx.checked_sub(1).and_then(|i| vns_for_keys.get(i)).map(|v| v.id);
                            let after_next_id = vns_for_keys.get(idx + 2).map(|v| v.id);
                            let can_move_right = idx + 1 < vns_for_keys.len();
                            let card_class = if selected_vn_id == Some(vn_id) {
                                "vn-card selected"
                            } else {
                                "vn-card"
                            };
                            let favourite_button_class = if vn.is_favourite {
                                "favourite-button active"
                            } else {
                                "favourite-button"
                            };
                            let favourite_label = if vn.is_favourite {
                                "Remove from favourites"
                            } else {
                                "Add to favourites"
                            };
                            rsx! {
                                article {
                                    key: "{vn_id}",
                                    class: "{card_class}",
                                    "data-vn-id": "{vn_id}",
                                    tabindex: "0",
                                    onclick: move |_| {
                                        on_select.call(vn_id);
                                    },
                                    onkeydown: move |evt| {
                                        if evt.modifiers().contains(Modifiers::ALT) {
                                            if evt.key() == Key::ArrowLeft {
                                                if let Some(target_before) = prev_id {
                                                    evt.prevent_default();
                                                    on_reorder.call((vn_id, Some(target_before)));
                                                    reorder_announcement.set(format!("Moved {} earlier", vn_title_for_key));
                                                }
                                                return;
                                            }
                                            if evt.key() == Key::ArrowRight && can_move_right {
                                                evt.prevent_default();
                                                on_reorder.call((vn_id, after_next_id));
                                                reorder_announcement.set(format!("Moved {} later", vn_title_for_key));
                                                return;
                                            }
                                        }
                                        if evt.key() == Key::Enter || evt.key() == Key::Character(" ".to_string()) {
                                            evt.prevent_default();
                                            on_select.call(vn_id);
                                        }
                                    },
                                    oncontextmenu: move |event| {
                                        event.prevent_default();
                                        event.stop_propagation();
                                        let coords = event.data().client_coordinates();
                                        let mut context_menu_signal = context_menu;
                                        spawn(async move {
                                            let dims = document::eval("return [window.innerWidth, window.innerHeight];")
                                                .join::<(f64, f64)>()
                                                .await
                                                .unwrap_or((1280.0, 840.0));
                                            let (left, top) = clamp_context_menu_position(
                                                coords.x,
                                                coords.y,
                                                dims.0,
                                                dims.1,
                                                CONTEXT_MENU_EST_WIDTH,
                                                CONTEXT_MENU_EST_HEIGHT,
                                            );
                                            context_menu_signal.set(Some(CardContextMenuState {
                                                vn_id,
                                                left,
                                                top,
                                            }));
                                        });
                                    },
                                    button {
                                        class: "{favourite_button_class}",
                                        r#type: "button",
                                        title: "{favourite_label}",
                                        aria_label: "{favourite_label}",
                                        onclick: move |event| {
                                            event.stop_propagation();
                                            on_toggle_favourite.call(vn_id);
                                        },
                                        BookmarkRibbonIcon {
                                            filled: vn.is_favourite,
                                            width: 18,
                                            height: 24,
                                        }
                                    }
                                    div { class: "vn-cover-frame",
                                        VnCover { vn: vn.clone(), blur: blur_nsfw && vn.effective_nsfw() }
                                    }
                                    div { class: "vn-card-info",
                                        h3 { title: "{vn.title}", "{vn.title}" }
                                        if let Some(rating) = vn.rating {
                                            span { class: "vn-card-score", title: "Rated {rating}/10",
                                                ScoreCrystalBadgeIcon { size: 13 }
                                                span { "{rating}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if let Some((target_vn, menu)) = context_target {
                {
                    let target_id = target_vn.id;
                    let target_running = running_vn_ids.contains(&target_id);
                    let target_completed = target_vn.status == Some(NovelStatus::Completed);
                    let has_folder = resolve_vn_folder(&target_vn).is_some();
                    let fav_action_label = if target_vn.is_favourite {
                        "Remove from favourites"
                    } else {
                        "Add to favourites"
                    };
                    rsx! {
                        div {
                            class: "dropdown-backdrop context-menu-backdrop",
                            onclick: move |e| {
                                e.stop_propagation();
                                context_menu.set(None);
                            },
                            oncontextmenu: move |e| {
                                e.prevent_default();
                                e.stop_propagation();
                                context_menu.set(None);
                            },
                            onwheel: move |_| {
                                context_menu.set(None);
                            },
                        }
                        div {
                            class: "card-context-menu",
                            role: "menu",
                            tabindex: "-1",
                            style: "left: {menu.left}px; top: {menu.top}px;",
                            onmounted: move |evt| {
                                let node = evt.data();
                                spawn(async move {
                                    let _ = node.set_focus(true).await;
                                });
                            },
                            onkeydown: move |evt| {
                                if evt.key() == Key::Escape {
                                    evt.stop_propagation();
                                    context_menu.set(None);
                                } else if evt.code() == Code::KeyF
                                    && (evt.modifiers().contains(Modifiers::CONTROL)
                                        || evt.modifiers().contains(Modifiers::META))
                                {
                                    context_menu.set(None);
                                }
                            },
                            button {
                                class: "card-context-item primary",
                                role: "menuitem",
                                r#type: "button",
                                disabled: target_running,
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    on_launch.call(target_id);
                                },
                                if target_running { "Running..." } else { "Launch now" }
                            }
                            button {
                                class: "card-context-item",
                                role: "menuitem",
                                r#type: "button",
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    on_toggle_favourite.call(target_id);
                                },
                                "{fav_action_label}"
                            }
                            button {
                                class: "card-context-item",
                                role: "menuitem",
                                r#type: "button",
                                disabled: target_completed,
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    on_mark_completed.call(target_id);
                                },
                                "Mark Completed"
                            }
                            hr { class: "menu-separator" }
                            button {
                                class: "card-context-item",
                                role: "menuitem",
                                r#type: "button",
                                disabled: !has_folder,
                                title: if has_folder { "" } else { "No game folder configured" },
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    on_open_folder.call(target_id);
                                },
                                "Open folder"
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn render_cover(
    src: Option<String>,
    mut failed_src: Signal<Option<String>>,
    img_class: &'static str,
    placeholder_class: &'static str,
    alt: String,
) -> Element {
    let has_failed = src
        .as_ref()
        .is_some_and(|current| failed_src.read().as_ref() == Some(current));

    rsx! {
        if has_failed {
            div { class: "{placeholder_class}", "No cover" }
        } else if let Some(img_src) = src {
            {
                let src_for_error = img_src.clone();
                rsx! {
                    img {
                        class: "{img_class}",
                        src: "{img_src}",
                        alt: "{alt}",
                        draggable: false,
                        onerror: move |_| {
                            failed_src.set(Some(src_for_error.clone()));
                        },
                    }
                }
            }
        } else {
            div { class: "{placeholder_class}", "No cover" }
        }
    }
}

#[component]
fn VnCover(vn: VisualNovel, blur: bool) -> Element {
    let failed_src = use_signal(|| None::<String>);
    let title = vn.title.clone();
    let cover_src = cover_source(vn);
    let cover_class = if blur { "vn-cover nsfw-blur" } else { "vn-cover" };

    render_cover(
        cover_src,
        failed_src,
        cover_class,
        "vn-cover-placeholder",
        format!("Cover art for {title}"),
    )
}

pub fn cover_source(vn: VisualNovel) -> Option<String> {
    if let Some(path) = vn.cover_path
        && let Some(data_url) = local_cover_source(path)
    {
        return Some(data_url);
    }
    vn.cover_url
}

fn local_cover_source(path: String) -> Option<String> {
    local_path_to_data_url(&path)
}

fn data_url_cache() -> &'static Mutex<HashMap<String, String>> {
    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn invalidate_cover_cache(path: &str) {
    if let Ok(mut cache) = data_url_cache().lock() {
        cache.remove(path);
    }
}

pub fn local_path_to_data_url(path: &str) -> Option<String> {
    if let Ok(cache) = data_url_cache().lock()
        && let Some(cached) = cache.get(path)
    {
        return Some(cached.clone());
    }
    let image_bytes = fs::read(path).ok()?;
    let mime_type = image_mime_type(path);
    let encoded_image = base64::engine::general_purpose::STANDARD.encode(image_bytes);
    let data_url = format!("data:{mime_type};base64,{encoded_image}");
    if let Ok(mut cache) = data_url_cache().lock() {
        if cache.len() >= 256 {
            cache.clear();
        }
        cache.insert(path.to_string(), data_url.clone());
    }
    Some(data_url)
}

fn image_mime_type(path: &str) -> &'static str {
    let lower_path = path.to_lowercase();
    if lower_path.ends_with(".png") {
        "image/png"
    } else if lower_path.ends_with(".webp") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_context_menu_position, format_library_count};

    #[test]
    fn test_format_library_count_filtered_and_unfiltered() {
        assert_eq!(format_library_count(12, 12), "12");
        assert_eq!(format_library_count(0, 12), "0 / 12");
        assert_eq!(format_library_count(4, 12), "4 / 12");
    }

    #[test]
    fn test_clamp_context_menu_position_flips_near_edges() {
        assert_eq!(
            clamp_context_menu_position(120.0, 160.0, 1280.0, 840.0, 196.0, 172.0),
            (120.0, 160.0)
        );
        // Near bottom-right corner: flips left and up inside viewport bounds.
        assert_eq!(
            clamp_context_menu_position(1250.0, 820.0, 1280.0, 840.0, 196.0, 172.0),
            (1054.0, 648.0)
        );
        // Tiny viewport still clamps to safe margin >= 8px.
        assert_eq!(
            clamp_context_menu_position(50.0, 40.0, 180.0, 150.0, 196.0, 172.0),
            (8.0, 8.0)
        );
    }
}
