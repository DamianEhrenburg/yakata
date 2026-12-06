use super::AddTab;
use super::icons::{BookmarkRibbonIcon, PlusIcon, ScoreCrystalBadgeIcon};
use crate::covers::local_path_to_asset_url;
use dioxus::html::input_data::keyboard_types::{Code, Key, Modifiers};
use dioxus::prelude::*;
use std::collections::HashSet;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryCardItem {
    pub id: u64,
    pub title: String,
    pub cover_url: Option<String>,
    pub cover_path: Option<String>,
    pub is_favourite: bool,
    pub rating: Option<u8>,
    pub effective_nsfw: bool,
    pub is_completed: bool,
    pub has_folder: bool,
}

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
    cards: Vec<LibraryCardItem>,
    total_vns_count: usize,
    has_active_filter: bool,
    selected_vn_id: Option<u64>,
    running_vn_ids: HashSet<u64>,
    blur_nsfw: bool,
    on_select: EventHandler<u64>,
    on_launch: EventHandler<u64>,
    on_toggle_favourite: EventHandler<u64>,
    on_mark_completed: EventHandler<u64>,
    on_open_folder: EventHandler<u64>,
    on_open_add_tab: EventHandler<AddTab>,
    on_empty_button_mounted: EventHandler<Rc<MountedData>>,
    on_reset_filters: EventHandler<()>,
    on_reorder: EventHandler<(u64, Option<u64>)>,
) -> Element {
    let mut context_menu = use_signal(|| None::<CardContextMenuState>);
    let mut reorder_announcement = use_signal(String::new);
    let mut grid_window = use_signal(|| (0usize, 80usize, 0usize, 0usize));
    let active_menu = *context_menu.read();
    let total_cards = cards.len();
    let is_virtual_grid = total_cards > 160;
    let (win_start, win_end, top_spacer_px, bottom_spacer_px) = *grid_window.read();
    let render_start = if is_virtual_grid { win_start.min(total_cards) } else { 0 };
    let render_end = if is_virtual_grid {
        win_end.clamp(render_start, total_cards)
    } else {
        total_cards
    };
    let cards_for_keys = cards.clone();

    let _virt_eval = use_future(move || async move {
        let mut eval = document::eval(
            r#"
            window.__yakataSendGridWindow = (start, end, topPx, bottomPx) => {
                dioxus.send([start, end, topPx, bottomPx]);
            };
            if (!window.__yakataGridVirtBound) {
                window.__yakataGridVirtBound = true;
                let rafPending = false;
                let lastKey = '';
                function measure() {
                    rafPending = false;
                    if (document.body.classList.contains('grid-dragging')) return;
                    const grid = document.querySelector('.vn-grid[data-virtual="1"]');
                    if (!grid) {
                        lastKey = '';
                        return;
                    }
                    const scroller = grid.closest('.library-section');
                    if (!scroller) return;
                    const total = parseInt(grid.dataset.total || '0', 10);
                    if (total <= 0) return;

                    const style = getComputedStyle(grid);
                    const colTracks = style.gridTemplateColumns.split(' ').filter(Boolean);
                    const cols = Math.max(1, colTracks.length);
                    const colW = parseFloat(colTracks[0]) || 164;
                    const rowGap = parseFloat(style.rowGap) || 20;
                    const firstCard = grid.querySelector('.vn-card');
                    const measuredH = firstCard ? firstCard.getBoundingClientRect().height : 0;
                    const cardH = measuredH > 80 ? measuredH : ((colW - 2) * 1.5 + 54);
                    const rowPitch = Math.max(120, cardH + rowGap);
                    const totalRows = Math.ceil(total / cols);
                    const viewH = scroller.clientHeight || 800;
                    const maxScroll = Math.max(0, totalRows * rowPitch - viewH);
                    const effectiveScroll = Math.min(Math.max(0, scroller.scrollTop), maxScroll);

                    const startRow = Math.min(totalRows, Math.max(0, Math.floor(effectiveScroll / rowPitch) - 3));
                    const endRow = Math.min(totalRows, Math.ceil((effectiveScroll + viewH) / rowPitch) + 4);
                    const startCard = Math.min(total, startRow * cols);
                    const endCard = Math.min(total, endRow * cols);
                    const topPx = startRow > 0 ? Math.max(0, Math.round(startRow * rowPitch - rowGap)) : 0;
                    const remRows = Math.max(0, totalRows - endRow);
                    const bottomPx = remRows > 0 ? Math.max(0, Math.round(remRows * rowPitch - rowGap)) : 0;

                    const key = `${startCard}:${endCard}:${topPx}:${bottomPx}`;
                    if (key !== lastKey) {
                        lastKey = key;
                        window.__yakataSendGridWindow?.(startCard, endCard, topPx, bottomPx);
                    }
                }
                function schedule() {
                    if (!rafPending) {
                        rafPending = true;
                        requestAnimationFrame(measure);
                    }
                }
                document.addEventListener('scroll', (e) => {
                    if (e.target && e.target.classList && e.target.classList.contains('library-section')) {
                        schedule();
                    }
                }, true);
                window.__yakataRefreshGridWindow = () => {
                    lastKey = '';
                    schedule();
                };
                new ResizeObserver(() => schedule()).observe(document.body);
                new MutationObserver(() => schedule()).observe(document.body, {
                    attributes: true,
                    subtree: true,
                    attributeFilter: ['data-total', 'data-virtual'],
                });
            }
            window.__yakataRefreshGridWindow?.();
            "#,
        );
        while let Ok(range) = eval.recv::<(usize, usize, usize, usize)>().await {
            if *grid_window.peek() != range {
                grid_window.set(range);
            }
        }
    });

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
                        const prevHover = state.hoverIdx;
                        state.hoverIdx = hoverIdx;
                        const from = Math.min(dragIdx, prevHover, hoverIdx);
                        const to = Math.max(dragIdx, prevHover, hoverIdx);
                        for (let i = from; i <= to; i++) {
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
                            const afterWindow = cur.grid.dataset.afterWindowId ? Number(cur.grid.dataset.afterWindowId) : null;
                            const beforeId = targetIdx < cur.dragIdx
                                ? cur.items[targetIdx].id
                                : (targetIdx + 1 < cur.items.length ? cur.items[targetIdx + 1].id : afterWindow);
                            let finished = false;
                            const finishStyles = () => {
                                if (finished) return;
                                finished = true;
                                observer.disconnect();
                                clearLiveStyles(cur, true);
                                window.__yakataRefreshGridWindow?.();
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
                            window.__yakataRefreshGridWindow?.();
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
                                let nextScroll = scroller.scrollTop + delta;
                                if (state.grid.dataset.virtual === '1' && state.items.length > 0) {
                                    const scrollRect = scroller.getBoundingClientRect();
                                    const firstTop = state.items[0].top - state.startScrollTop;
                                    const lastBottom = state.items[state.items.length - 1].bottom - state.startScrollTop;
                                    const minAllowed = Math.max(0, firstTop - scrollRect.top);
                                    const maxAllowed = Math.max(minAllowed, lastBottom - scrollRect.bottom + 28);
                                    nextScroll = Math.max(minAllowed, Math.min(maxAllowed, nextScroll));
                                }
                                scroller.scrollTop = nextScroll;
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

                    window.addEventListener('blur', () => cleanupDrag(false));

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
        .and_then(|menu| cards.iter().find(|c| c.id == menu.vn_id).cloned())
        .zip(active_menu);

    rsx! {
        section { class: "library-section",
            if total_vns_count == 0 {
                div { class: "library-empty-state",
                    h3 { "No visual novels yet" }
                    p { "Search VNDB, scan a local folder, or import your VNDB list." }
                    button {
                        class: "library-empty-button",
                        r#type: "button",
                        onmounted: move |evt| {
                            on_empty_button_mounted.call(evt.data());
                        },
                        onclick: move |_| on_open_add_tab.call(AddTab::Single),
                        PlusIcon { size: 15 }
                        span { "Add visual novel" }
                    }
                    div { class: "library-empty-links",
                        button {
                            class: "library-empty-link",
                            r#type: "button",
                            onclick: move |_| on_open_add_tab.call(AddTab::Folder),
                            "Scan folder"
                        }
                        button {
                            class: "library-empty-link",
                            r#type: "button",
                            onclick: move |_| on_open_add_tab.call(AddTab::VndbList),
                            "Import VNDB list"
                        }
                    }
                }
            } else if cards.is_empty() {
                div { class: "library-empty-state",
                    h3 {
                        if has_active_filter {
                            "No matching novels"
                        } else {
                            "Nothing on this shelf"
                        }
                    }
                    p {
                        if has_active_filter {
                            "Try a different search or filter."
                        } else {
                            "Change a novel's status or view your full library."
                        }
                    }
                    button {
                        class: "library-empty-button",
                        r#type: "button",
                        onclick: move |_| on_reset_filters.call(()),
                        if has_active_filter {
                            "Reset filters"
                        } else {
                            "Show all novels"
                        }
                    }
                }
            } else {
                p { class: "visually-hidden", role: "status", "{reorder_announcement}" }
                div {
                    class: "vn-grid",
                    "data-virtual": if is_virtual_grid { "1" } else { "0" },
                    "data-total": "{total_cards}",
                    "data-after-window-id": cards.get(render_end).map(|c| c.id.to_string()).unwrap_or_default(),
                    onmounted: move |_| {
                        let _ = document::eval("window.__yakataRefreshGridWindow?.();");
                    },
                    if is_virtual_grid && top_spacer_px > 0 {
                        div {
                            class: "vn-grid-spacer",
                            style: "height: {top_spacer_px}px;",
                            "aria-hidden": "true",
                        }
                    }
                    for (offset, vn) in cards[render_start..render_end].iter().cloned().enumerate() {
                        {
                            let idx = render_start + offset;
                            let vn_id = vn.id;
                            let vn_title_for_key = vn.title.clone();
                            let prev_id = idx.checked_sub(1).and_then(|i| cards_for_keys.get(i)).map(|v| v.id);
                            let after_next_id = cards_for_keys.get(idx + 2).map(|v| v.id);
                            let can_move_right = idx + 1 < cards_for_keys.len();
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
                                        onkeydown: move |evt| {
                                            if evt.key() == Key::Enter || evt.key() == Key::Character(" ".to_string()) {
                                                evt.stop_propagation();
                                            }
                                        },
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
                                        VnCover {
                                            title: vn.title.clone(),
                                            cover_path: vn.cover_path,
                                            cover_url: vn.cover_url,
                                            blur: blur_nsfw && vn.effective_nsfw,
                                        }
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
                    if is_virtual_grid && bottom_spacer_px > 0 {
                        div {
                            class: "vn-grid-spacer",
                            style: "height: {bottom_spacer_px}px;",
                            "aria-hidden": "true",
                        }
                    }
                }
            }

            if let Some((target_vn, menu)) = context_target {
                {
                    let target_id = target_vn.id;
                    let target_running = running_vn_ids.contains(&target_id);
                    let target_completed = target_vn.is_completed;
                    let has_folder = target_vn.has_folder;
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
                                if target_running { "Running" } else { "Launch" }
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
                                "Mark as completed"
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
    fallback_src: Option<String>,
    mut failed_srcs: Signal<Vec<String>>,
    img_class: &'static str,
    placeholder_class: &'static str,
    alt: String,
) -> Element {
    let failed = failed_srcs.read();
    let active_src = [src, fallback_src].into_iter().flatten().find(|candidate| {
        !candidate.is_empty() && !failed.iter().any(|f| f == candidate)
    });
    drop(failed);

    let lazy_loading = if img_class.contains("vn-cover") {
        "lazy"
    } else {
        "eager"
    };

    rsx! {
        if let Some(img_src) = active_src {
            {
                let src_for_error = img_src.clone();
                rsx! {
                    img {
                        class: "{img_class}",
                        src: "{img_src}",
                        alt: "{alt}",
                        loading: "{lazy_loading}",
                        decoding: "async",
                        draggable: false,
                        onerror: move |_| {
                            let mut list = failed_srcs.write();
                            if !list.iter().any(|existing| existing == &src_for_error) {
                                list.push(src_for_error.clone());
                            }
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
fn VnCover(
    title: String,
    cover_path: Option<String>,
    cover_url: Option<String>,
    blur: bool,
) -> Element {
    let failed_srcs = use_signal(Vec::<String>::new);
    let (primary_src, fallback_src) = cover_sources(cover_path.as_deref(), cover_url.as_deref());
    let cover_class = if blur { "vn-cover nsfw-blur" } else { "vn-cover" };

    render_cover(
        primary_src,
        fallback_src,
        failed_srcs,
        cover_class,
        "vn-cover-placeholder",
        format!("Cover art for {title}"),
    )
}

pub fn cover_sources(
    cover_path: Option<&str>,
    cover_url: Option<&str>,
) -> (Option<String>, Option<String>) {
    let remote = cover_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(path) = cover_path
        && let Some(asset_url) = local_path_to_asset_url(path)
    {
        return (Some(asset_url), remote);
    }
    (remote, None)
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
