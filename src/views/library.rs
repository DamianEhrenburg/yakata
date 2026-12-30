use super::AddTab;
use super::icons::{
    BookmarkActionIcon, BookmarkRibbonIcon, CheckIcon, ChevronDownIcon, PlusIcon,
    ScoreCrystalBadgeIcon, StackIcon,
};
use crate::covers::local_path_to_asset_url;
use crate::models::LibraryViewMode;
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
    pub can_launch: bool,
    pub has_folder: bool,
    pub status_label: Option<&'static str>,
    pub released_year: Option<String>,
    pub developer: Option<String>,
    pub avg_length: Option<String>,
    pub playtime_text: String,
    pub collection_ids: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CollectionCardItem {
    pub id: u64,
    pub name: String,
    pub count: usize,
    pub cover_url: Option<String>,
    pub cover_path: Option<String>,
    pub effective_nsfw: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LibraryEntry {
    Novel(LibraryCardItem),
    Collection(CollectionCardItem),
}

const CONTEXT_MENU_EST_WIDTH: f64 = 204.0;
const CONTEXT_MENU_EST_HEIGHT: f64 = 268.0;
const CONTEXT_MENU_COLLECTION_HEIGHT: f64 = 136.0;
const CONTEXT_MENU_EXPANDED_HEIGHT: f64 = 420.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum ContextMenuTarget {
    Novel(u64),
    Collection(u64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CardContextMenuState {
    target: ContextMenuTarget,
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

fn open_context_menu(
    event: MouseEvent,
    target: ContextMenuTarget,
    est_height: f64,
    context_menu: Signal<Option<CardContextMenuState>>,
    mut collections_submenu_open: Signal<bool>,
    mut confirm_delete_col: Signal<bool>,
) {
    event.prevent_default();
    event.stop_propagation();
    let coords = event.data().client_coordinates();
    let mut context_menu_signal = context_menu;
    collections_submenu_open.set(false);
    confirm_delete_col.set(false);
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
            est_height,
        );
        context_menu_signal.set(Some(CardContextMenuState { target, left, top }));
    });
}

#[component]
pub fn LibraryView(
    entries: Vec<LibraryEntry>,
    view_mode: LibraryViewMode,
    collections: Vec<(u64, String)>,
    total_vns_count: usize,
    has_active_filter: bool,
    is_collection_view: bool,
    selected_vn_id: Option<u64>,
    running_vn_ids: HashSet<u64>,
    blur_nsfw: bool,
    on_select: EventHandler<u64>,
    on_open_collection: EventHandler<u64>,
    on_edit_collection: EventHandler<u64>,
    on_delete_collection: EventHandler<u64>,
    on_toggle_vn_collection: EventHandler<(u64, u64)>,
    on_new_collection_with_vn: EventHandler<u64>,
    on_launch: EventHandler<u64>,
    on_toggle_favourite: EventHandler<u64>,
    on_mark_completed: EventHandler<u64>,
    on_open_folder: EventHandler<u64>,
    on_delete: EventHandler<u64>,
    on_open_add_tab: EventHandler<AddTab>,
    on_empty_button_mounted: EventHandler<Rc<MountedData>>,
    on_reset_filters: EventHandler<()>,
    on_reorder: EventHandler<(u64, Option<u64>)>,
) -> Element {
    let mut context_menu = use_signal(|| None::<CardContextMenuState>);
    let mut collections_submenu_open = use_signal(|| false);
    let mut confirm_delete_col = use_signal(|| false);
    let mut reorder_announcement = use_signal(String::new);
    let mut grid_window = use_signal(|| (0usize, 80usize, 0usize, 0usize));
    let active_menu = *context_menu.read();
    let total_entries = entries.len();
    let is_virtual = match view_mode {
        LibraryViewMode::Grid => total_entries > 160,
        LibraryViewMode::List => total_entries > 120,
    };
    let (win_start, win_end, top_spacer_px, bottom_spacer_px) = *grid_window.read();
    let render_start = if is_virtual { win_start.min(total_entries) } else { 0 };
    let render_end = if is_virtual {
        win_end.clamp(render_start, total_entries)
    } else {
        total_entries
    };
    let novel_ids_for_keys: Vec<u64> = entries
        .iter()
        .filter_map(|e| match e {
            LibraryEntry::Novel(vn) => Some(vn.id),
            LibraryEntry::Collection(_) => None,
        })
        .collect();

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
                    const list = !grid ? document.querySelector('.vn-list[data-virtual="1"]') : null;
                    const container = grid || list;
                    if (!container) {
                        lastKey = '';
                        return;
                    }
                    const scroller = container.closest('.library-section');
                    if (!scroller) return;
                    const total = parseInt(container.dataset.total || '0', 10);
                    if (total <= 0) return;
                    const viewH = scroller.clientHeight || 800;

                    if (list) {
                        const rowPitch = 64;
                        const maxScroll = Math.max(0, total * rowPitch - viewH);
                        const effectiveScroll = Math.min(Math.max(0, scroller.scrollTop), maxScroll);
                        const startIdx = Math.min(total, Math.max(0, Math.floor(effectiveScroll / rowPitch) - 8));
                        const endIdx = Math.min(total, Math.ceil((effectiveScroll + viewH) / rowPitch) + 10);
                        const topPx = startIdx > 0 ? Math.max(0, Math.round(startIdx * rowPitch - 6)) : 0;
                        const rem = Math.max(0, total - endIdx);
                        const bottomPx = rem > 0 ? Math.max(0, Math.round(rem * rowPitch - 6)) : 0;
                        const key = `L:${startIdx}:${endIdx}:${topPx}:${bottomPx}`;
                        if (key !== lastKey) {
                            lastKey = key;
                            window.__yakataSendGridWindow?.(startIdx, endIdx, topPx, bottomPx);
                        }
                        return;
                    }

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
                    const maxScroll = Math.max(0, totalRows * rowPitch - viewH);
                    const effectiveScroll = Math.min(Math.max(0, scroller.scrollTop), maxScroll);

                    const startRow = Math.min(totalRows, Math.max(0, Math.floor(effectiveScroll / rowPitch) - 3));
                    const endRow = Math.min(totalRows, Math.ceil((effectiveScroll + viewH) / rowPitch) + 4);
                    const startCard = Math.min(total, startRow * cols);
                    const endCard = Math.min(total, endRow * cols);
                    const topPx = startRow > 0 ? Math.max(0, Math.round(startRow * rowPitch - rowGap)) : 0;
                    const remRows = Math.max(0, totalRows - endRow);
                    const bottomPx = remRows > 0 ? Math.max(0, Math.round(remRows * rowPitch - rowGap)) : 0;

                    const key = `G:${startCard}:${endCard}:${topPx}:${bottomPx}`;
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

    let novel_context_target = active_menu.and_then(|menu| match menu.target {
        ContextMenuTarget::Novel(vn_id) => entries.iter().find_map(|e| match e {
            LibraryEntry::Novel(vn) if vn.id == vn_id => Some((vn.clone(), menu)),
            _ => None,
        }),
        ContextMenuTarget::Collection(_) => None,
    });
    let collection_context_target = active_menu.and_then(|menu| match menu.target {
        ContextMenuTarget::Collection(col_id) => entries.iter().find_map(|e| match e {
            LibraryEntry::Collection(col) if col.id == col_id => Some((col.clone(), menu)),
            _ => None,
        }),
        ContextMenuTarget::Novel(_) => None,
    });
    let context_target_missing =
        active_menu.is_some() && novel_context_target.is_none() && collection_context_target.is_none();
    use_effect(use_reactive!(|(context_target_missing,)| {
        if context_target_missing {
            context_menu.set(None);
            collections_submenu_open.set(false);
            confirm_delete_col.set(false);
        }
    }));

    let after_window_novel_id = entries[render_end..]
        .iter()
        .find_map(|e| match e {
            LibraryEntry::Novel(vn) => Some(vn.id.to_string()),
            LibraryEntry::Collection(_) => None,
        })
        .unwrap_or_default();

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
            } else if entries.is_empty() {
                div { class: "library-empty-state",
                    h3 {
                        if has_active_filter {
                            "No matching novels"
                        } else if is_collection_view {
                            "This collection is empty"
                        } else {
                            "Nothing on this shelf"
                        }
                    }
                    p {
                        if has_active_filter {
                            "Try a different search or filter."
                        } else if is_collection_view {
                            "Click Edit above or right-click any novel to add titles here."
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
            } else if view_mode == LibraryViewMode::List {
                div {
                    class: "vn-list",
                    role: "list",
                    "data-virtual": if is_virtual { "1" } else { "0" },
                    "data-total": "{total_entries}",
                    onmounted: move |_| {
                        let _ = document::eval("window.__yakataRefreshGridWindow?.();");
                    },
                    if is_virtual && top_spacer_px > 0 {
                        div {
                            class: "vn-list-spacer",
                            style: "height: {top_spacer_px}px;",
                            "aria-hidden": "true",
                        }
                    }
                    for entry in entries[render_start..render_end].iter().cloned() {
                        match entry {
                            LibraryEntry::Collection(col) => {
                                let col_id = col.id;
                                let count_label = if col.count == 1 {
                                    "1 novel".to_string()
                                } else {
                                    format!("{} novels", col.count)
                                };
                                rsx! {
                                    article {
                                        key: "col-{col_id}",
                                        class: "vn-list-row collection-row",
                                        role: "listitem",
                                        tabindex: "0",
                                        aria_label: "{col.name} collection, {count_label}",
                                        onclick: move |_| on_open_collection.call(col_id),
                                        onkeydown: move |evt| {
                                            if evt.key() == Key::Enter || evt.key() == Key::Character(" ".to_string()) {
                                                evt.prevent_default();
                                                on_open_collection.call(col_id);
                                            }
                                        },
                                        oncontextmenu: move |event| {
                                            open_context_menu(
                                                event,
                                                ContextMenuTarget::Collection(col_id),
                                                CONTEXT_MENU_COLLECTION_HEIGHT,
                                                context_menu,
                                                collections_submenu_open,
                                                confirm_delete_col,
                                            );
                                        },
                                        div { class: "vn-list-thumb collection-thumb",
                                            VnCover {
                                                title: col.name.clone(),
                                                cover_path: col.cover_path,
                                                cover_url: col.cover_url,
                                                blur: blur_nsfw && col.effective_nsfw,
                                            }
                                        }
                                        div { class: "vn-list-main",
                                            h3 { class: "vn-list-title", title: "{col.name}", "{col.name}" }
                                            div { class: "vn-list-sub",
                                                span { class: "vn-list-collection-tag",
                                                    StackIcon { size: 11 }
                                                    span { "Collection" }
                                                }
                                            }
                                        }
                                        span { class: "vn-list-status", "{count_label}" }
                                        span { class: "vn-list-playtime", "" }
                                        span { class: "vn-list-rating", "" }
                                        span { class: "vn-list-fav-slot", "" }
                                    }
                                }
                            }
                            LibraryEntry::Novel(vn) => {
                                let vn_id = vn.id;
                                let row_class = if selected_vn_id == Some(vn_id) {
                                    "vn-list-row selected"
                                } else {
                                    "vn-list-row"
                                };
                                let fav_label = if vn.is_favourite {
                                    "Remove from favourites"
                                } else {
                                    "Add to favourites"
                                };
                                rsx! {
                                    article {
                                        key: "vn-{vn_id}",
                                        class: "{row_class}",
                                        role: "listitem",
                                        tabindex: "0",
                                        onclick: move |_| on_select.call(vn_id),
                                        onkeydown: move |evt| {
                                            if evt.key() == Key::Enter || evt.key() == Key::Character(" ".to_string()) {
                                                evt.prevent_default();
                                                on_select.call(vn_id);
                                            }
                                        },
                                        oncontextmenu: move |event| {
                                            open_context_menu(
                                                event,
                                                ContextMenuTarget::Novel(vn_id),
                                                CONTEXT_MENU_EST_HEIGHT,
                                                context_menu,
                                                collections_submenu_open,
                                                confirm_delete_col,
                                            );
                                        },
                                        div { class: "vn-list-thumb",
                                            VnCover {
                                                title: vn.title.clone(),
                                                cover_path: vn.cover_path,
                                                cover_url: vn.cover_url,
                                                blur: blur_nsfw && vn.effective_nsfw,
                                            }
                                        }
                                        div { class: "vn-list-main",
                                            h3 { class: "vn-list-title", title: "{vn.title}", "{vn.title}" }
                                            if vn.released_year.is_some()
                                                || vn.developer.is_some()
                                                || vn.avg_length.is_some()
                                            {
                                                div { class: "vn-list-sub",
                                                    if let Some(ref yr) = vn.released_year {
                                                        span { "{yr}" }
                                                    }
                                                    if let Some(ref dev) = vn.developer {
                                                        span { "{dev}" }
                                                    }
                                                    if let Some(ref avg) = vn.avg_length {
                                                        span { "{avg}" }
                                                    }
                                                }
                                            }
                                        }
                                        span { class: "vn-list-status",
                                            {vn.status_label.unwrap_or("")}
                                        }
                                        span { class: "vn-list-playtime",
                                            "{vn.playtime_text}"
                                        }
                                        span { class: "vn-list-rating",
                                            if let Some(rating) = vn.rating {
                                                span { class: "vn-card-score", aria_label: "Rated {rating} out of 10",
                                                    ScoreCrystalBadgeIcon { size: 12 }
                                                    span { "{rating}" }
                                                }
                                            }
                                        }
                                        button {
                                            class: if vn.is_favourite { "vn-list-fav active" } else { "vn-list-fav" },
                                            r#type: "button",
                                            "data-tooltip": "{fav_label}",
                                            "data-tooltip-align": "right",
                                            aria_label: "{fav_label}",
                                            onkeydown: move |evt| {
                                                if matches!(evt.key(), Key::Enter)
                                                    || evt.key() == Key::Character(" ".to_string())
                                                {
                                                    evt.stop_propagation();
                                                }
                                            },
                                            onclick: move |event| {
                                                event.stop_propagation();
                                                on_toggle_favourite.call(vn_id);
                                            },
                                            BookmarkActionIcon { filled: vn.is_favourite, size: 13 }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if is_virtual && bottom_spacer_px > 0 {
                        div {
                            class: "vn-list-spacer",
                            style: "height: {bottom_spacer_px}px;",
                            "aria-hidden": "true",
                        }
                    }
                }
            } else {
                p { class: "visually-hidden", role: "status", "{reorder_announcement}" }
                div {
                    class: "vn-grid",
                    "data-virtual": if is_virtual { "1" } else { "0" },
                    "data-total": "{total_entries}",
                    "data-after-window-id": "{after_window_novel_id}",
                    onmounted: move |_| {
                        let _ = document::eval("window.__yakataRefreshGridWindow?.();");
                    },
                    if is_virtual && top_spacer_px > 0 {
                        div {
                            class: "vn-grid-spacer",
                            style: "height: {top_spacer_px}px;",
                            "aria-hidden": "true",
                        }
                    }
                    for entry in entries[render_start..render_end].iter().cloned() {
                        match entry {
                            LibraryEntry::Collection(col) => {
                                let col_id = col.id;
                                let col_count = col.count;
                                let count_noun = if col_count == 1 { "novel" } else { "novels" };
                                rsx! {
                                    article {
                                        key: "col-{col_id}",
                                        class: "vn-card collection-card",
                                        tabindex: "0",
                                        aria_label: "{col.name} collection, {col_count} {count_noun}",
                                        onclick: move |_| on_open_collection.call(col_id),
                                        onkeydown: move |evt| {
                                            if evt.key() == Key::Enter || evt.key() == Key::Character(" ".to_string()) {
                                                evt.prevent_default();
                                                on_open_collection.call(col_id);
                                            }
                                        },
                                        oncontextmenu: move |event| {
                                            open_context_menu(
                                                event,
                                                ContextMenuTarget::Collection(col_id),
                                                CONTEXT_MENU_COLLECTION_HEIGHT,
                                                context_menu,
                                                collections_submenu_open,
                                                confirm_delete_col,
                                            );
                                        },
                                        div { class: "vn-cover-frame",
                                            VnCover {
                                                title: col.name.clone(),
                                                cover_path: col.cover_path,
                                                cover_url: col.cover_url,
                                                blur: blur_nsfw && col.effective_nsfw,
                                            }
                                        }
                                        div { class: "vn-card-info",
                                            h3 { title: "{col.name}", "{col.name}" }
                                            span {
                                                class: "vn-collection-count",
                                                aria_label: "{col_count} {count_noun} in collection",
                                                StackIcon { size: 12 }
                                                span { "{col_count}" }
                                            }
                                        }
                                    }
                                }
                            }
                            LibraryEntry::Novel(vn) => {
                                let vn_id = vn.id;
                                let vn_title_for_key = vn.title.clone();
                                let novel_pos = novel_ids_for_keys.iter().position(|&id| id == vn_id);
                                let prev_id = novel_pos
                                    .and_then(|p| p.checked_sub(1))
                                    .and_then(|i| novel_ids_for_keys.get(i).copied());
                                let after_next_id = novel_pos
                                    .and_then(|p| novel_ids_for_keys.get(p + 2).copied());
                                let can_move_right =
                                    novel_pos.is_some_and(|p| p + 1 < novel_ids_for_keys.len());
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
                                        key: "vn-{vn_id}",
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
                                            open_context_menu(
                                                event,
                                                ContextMenuTarget::Novel(vn_id),
                                                CONTEXT_MENU_EST_HEIGHT,
                                                context_menu,
                                                collections_submenu_open,
                                                confirm_delete_col,
                                            );
                                        },
                                        button {
                                            class: "{favourite_button_class}",
                                            r#type: "button",
                                            "data-tooltip": "{favourite_label}",
                                            "data-tooltip-align": "right",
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
                                                span { class: "vn-card-score", aria_label: "Rated {rating} out of 10",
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
                    if is_virtual && bottom_spacer_px > 0 {
                        div {
                            class: "vn-grid-spacer",
                            style: "height: {bottom_spacer_px}px;",
                            "aria-hidden": "true",
                        }
                    }
                }
            }

            if let Some((target_vn, menu)) = novel_context_target {
                {
                    let target_id = target_vn.id;
                    let target_running = running_vn_ids.contains(&target_id);
                    let can_launch = target_vn.can_launch;
                    let target_completed = target_vn.is_completed;
                    let has_folder = target_vn.has_folder;
                    let member_cols = target_vn.collection_ids.clone();
                    let fav_action_label = if target_vn.is_favourite {
                        "Remove from favourites"
                    } else {
                        "Add to favourites"
                    };
                    let submenu_open = *collections_submenu_open.read();
                    let is_confirming_del = *confirm_delete_col.read();
                    rsx! {
                        div {
                            class: "dropdown-backdrop context-menu-backdrop",
                            onclick: move |e| {
                                e.stop_propagation();
                                context_menu.set(None);
                                collections_submenu_open.set(false);
                                confirm_delete_col.set(false);
                            },
                            oncontextmenu: move |e| {
                                e.prevent_default();
                                e.stop_propagation();
                                context_menu.set(None);
                                collections_submenu_open.set(false);
                                confirm_delete_col.set(false);
                            },
                            onwheel: move |_| {
                                context_menu.set(None);
                                collections_submenu_open.set(false);
                                confirm_delete_col.set(false);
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
                                    collections_submenu_open.set(false);
                                    confirm_delete_col.set(false);
                                } else if evt.code() == Code::KeyF
                                    && (evt.modifiers().contains(Modifiers::CONTROL)
                                        || evt.modifiers().contains(Modifiers::META))
                                {
                                    context_menu.set(None);
                                    collections_submenu_open.set(false);
                                    confirm_delete_col.set(false);
                                }
                            },
                            button {
                                class: if can_launch && !target_running {
                                    "card-context-item primary"
                                } else {
                                    "card-context-item"
                                },
                                role: "menuitem",
                                r#type: "button",
                                disabled: target_running || !can_launch,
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
                            button {
                                class: "card-context-item with-indicator",
                                role: "menuitem",
                                r#type: "button",
                                aria_expanded: if submenu_open { "true" } else { "false" },
                                onclick: move |e| {
                                    e.stop_propagation();
                                    let next_open = !submenu_open;
                                    collections_submenu_open.set(next_open);
                                    if next_open {
                                        let mut cm = context_menu;
                                        let cur = menu;
                                        spawn(async move {
                                            let dims = document::eval("return [window.innerWidth, window.innerHeight];")
                                                .join::<(f64, f64)>()
                                                .await
                                                .unwrap_or((1280.0, 840.0));
                                            let max_top = (dims.1 - CONTEXT_MENU_EXPANDED_HEIGHT - 8.0).max(8.0);
                                            if cur.top > max_top {
                                                cm.set(Some(CardContextMenuState {
                                                    top: max_top,
                                                    ..cur
                                                }));
                                            }
                                        });
                                    }
                                },
                                span { "Collections" }
                                span { class: "card-context-chevron",
                                    ChevronDownIcon {
                                        open: submenu_open,
                                        size: 13,
                                        collapsed_right: true,
                                    }
                                }
                            }
                            if submenu_open {
                                div { class: "card-context-sublist",
                                    for (col_id, col_name) in collections.iter().cloned() {
                                        {
                                            let in_col = member_cols.contains(&col_id);
                                            rsx! {
                                                button {
                                                    key: "{col_id}",
                                                    class: if in_col { "card-context-subitem active" } else { "card-context-subitem" },
                                                    role: "menuitemcheckbox",
                                                    aria_checked: if in_col { "true" } else { "false" },
                                                    r#type: "button",
                                                    onclick: move |e| {
                                                        e.stop_propagation();
                                                        on_toggle_vn_collection.call((col_id, target_id));
                                                    },
                                                    span { class: "card-context-sublabel", "{col_name}" }
                                                    if in_col {
                                                        span { class: "card-context-check",
                                                            CheckIcon { size: 12 }
                                                        }
                                                    }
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
                                            context_menu.set(None);
                                            collections_submenu_open.set(false);
                                            on_new_collection_with_vn.call(target_id);
                                        },
                                        "+ New collection..."
                                    }
                                }
                            }
                            hr { class: "menu-separator" }
                            button {
                                class: "card-context-item",
                                role: "menuitem",
                                r#type: "button",
                                disabled: !has_folder,
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    confirm_delete_col.set(false);
                                    on_open_folder.call(target_id);
                                },
                                "Open folder"
                            }
                            hr { class: "menu-separator" }
                            button {
                                class: "card-context-item danger",
                                role: "menuitem",
                                r#type: "button",
                                onclick: move |e| {
                                    e.stop_propagation();
                                    if is_confirming_del {
                                        context_menu.set(None);
                                        collections_submenu_open.set(false);
                                        confirm_delete_col.set(false);
                                        on_delete.call(target_id);
                                    } else {
                                        confirm_delete_col.set(true);
                                    }
                                },
                                if is_confirming_del {
                                    "Confirm delete"
                                } else {
                                    "Delete visual novel"
                                }
                            }
                        }
                    }
                }
            }

            if let Some((target_col, menu)) = collection_context_target {
                {
                    let col_id = target_col.id;
                    let is_confirming_del = *confirm_delete_col.read();
                    rsx! {
                        div {
                            class: "dropdown-backdrop context-menu-backdrop",
                            onclick: move |e| {
                                e.stop_propagation();
                                context_menu.set(None);
                                confirm_delete_col.set(false);
                            },
                            oncontextmenu: move |e| {
                                e.prevent_default();
                                e.stop_propagation();
                                context_menu.set(None);
                                confirm_delete_col.set(false);
                            },
                            onwheel: move |_| {
                                context_menu.set(None);
                                confirm_delete_col.set(false);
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
                                    confirm_delete_col.set(false);
                                } else if evt.code() == Code::KeyF
                                    && (evt.modifiers().contains(Modifiers::CONTROL)
                                        || evt.modifiers().contains(Modifiers::META))
                                {
                                    context_menu.set(None);
                                    confirm_delete_col.set(false);
                                }
                            },
                            button {
                                class: "card-context-item primary",
                                role: "menuitem",
                                r#type: "button",
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    confirm_delete_col.set(false);
                                    on_open_collection.call(col_id);
                                },
                                "Open collection"
                            }
                            button {
                                class: "card-context-item",
                                role: "menuitem",
                                r#type: "button",
                                onclick: move |e| {
                                    e.stop_propagation();
                                    context_menu.set(None);
                                    confirm_delete_col.set(false);
                                    on_edit_collection.call(col_id);
                                },
                                "Edit collection"
                            }
                            hr { class: "menu-separator" }
                            button {
                                class: "card-context-item danger",
                                role: "menuitem",
                                r#type: "button",
                                onclick: move |e| {
                                    e.stop_propagation();
                                    if is_confirming_del {
                                        context_menu.set(None);
                                        confirm_delete_col.set(false);
                                        on_delete_collection.call(col_id);
                                    } else {
                                        confirm_delete_col.set(true);
                                    }
                                },
                                if is_confirming_del {
                                    "Confirm delete (keeps novels)"
                                } else {
                                    "Delete collection"
                                }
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
