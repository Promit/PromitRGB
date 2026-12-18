//! The Settings page's Drivers section: OpenRGB's detectors with on/off switches.
//!
//! OpenRGB has about two thousand, grouped by brand in a box of their own that scrolls
//! (only the rows in view are drawn). It shows the ones that are on unless asked for
//! all, with brands closed in that view; a search matches driver and brand names and
//! opens the brands it finds. Switches only change the list here; "Apply and rescan"
//! sends them all at once, so OpenRGB rescans once however many were changed.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::backend::{ConnectionStatus, Driver};

use super::style::size;
use super::widgets::heading;
use crate::app::PromitApp;

/// Height of a brand or driver row (the list needs one height for all).
const ROW_HEIGHT: Pixels = px(28.);
/// The box grows with its rows up to this, then scrolls.
const LIST_MAX_HEIGHT: Pixels = px(380.);

/// One row of the list.
enum Row {
    Brand {
        name: String,
        open: bool,
        on: usize,
        total: usize,
        /// The brand's drivers in the current view and search: what its switch changes.
        shown: Vec<String>,
        /// Whether all of `shown` are on.
        all_on: bool,
    },
    Driver {
        name: String,
        on: bool,
        changed: bool,
    },
}

pub fn section(app: &PromitApp, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let muted = |text: String| {
        div()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let body: AnyElement = match (&app.store.status, &app.drivers.list) {
        (ConnectionStatus::Connected { .. }, None) => {
            muted("Reading drivers…".into()).into_any_element()
        }
        (ConnectionStatus::Connected { .. }, Some(Err(reason))) => {
            muted(reason.clone()).into_any_element()
        }
        (ConnectionStatus::Connected { .. }, Some(Ok(list))) => {
            driver_list(app, list, cx).into_any_element()
        }
        _ => muted("Connect to OpenRGB to see its drivers.".into()).into_any_element(),
    };
    v_flex()
        .gap(size::SMALL_GAP)
        .child(heading("Drivers", cx))
        .child(muted(
            "OpenRGB looks for devices with the drivers that are on. A driver that's on takes over the devices it finds, even ones other software is controlling."
                .into(),
        ))
        .child(body)
}

fn driver_list(app: &PromitApp, list: &[Driver], cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let state = &app.drivers;
    let on_count = list.iter().filter(|d| state.is_on(d)).count();
    let query = app.driver_search.read(cx).value().trim().to_lowercase();
    let searching = !query.is_empty();

    let mut rows: Vec<Row> = Vec::new();
    for brand in &state.brands {
        let brand_matches = searching && brand.name.to_lowercase().contains(&query);
        let shown: Vec<&Driver> = brand
            .drivers
            .iter()
            .map(|&i| &list[i])
            .filter(|d| {
                // A changed switch stays in view until applied, even in the "on" list.
                let in_view = state.show_all
                    || searching
                    || state.is_on(d)
                    || state.edits.contains_key(&d.name);
                in_view && (!searching || brand_matches || d.name.to_lowercase().contains(&query))
            })
            .collect();
        if shown.is_empty() {
            continue;
        }
        let open = state.is_open(&brand.name, searching);
        let all_on = shown.iter().all(|d| state.is_on(d));
        rows.push(Row::Brand {
            shown: shown.iter().map(|d| d.name.clone()).collect(),
            all_on,
            name: brand.name.clone(),
            open,
            on: brand
                .drivers
                .iter()
                .filter(|&&i| state.is_on(&list[i]))
                .count(),
            total: brand.drivers.len(),
        });
        if open {
            rows.extend(shown.into_iter().map(|d| Row::Driver {
                name: d.name.clone(),
                on: state.is_on(d),
                changed: state.edits.contains_key(&d.name),
            }));
        }
    }

    // Every driver in the view and search, closed brands included: what the "All"
    // switch changes. On only when all of them are; switching it when some are off
    // turns them all on.
    let mut all: Vec<String> = Vec::new();
    let mut all_on = true;
    let mut brand_names: Vec<String> = Vec::new();
    let mut any_open = false;
    for r in &rows {
        if let Row::Brand {
            name,
            shown,
            all_on: brand_on,
            open,
            ..
        } = r
        {
            all.extend(shown.iter().cloned());
            all_on &= *brand_on;
            brand_names.push(name.clone());
            any_open |= *open;
        }
    }
    let all_on = all_on && !all.is_empty();
    let this = cx.entity().downgrade();
    let label = if searching || !state.show_all {
        format!("All matching ({})", all.len())
    } else {
        format!("All ({})", all.len())
    };
    let bulk = Switch::new("drivers-all-shown")
        .small()
        .label(label)
        .checked(all_on)
        .disabled(state.busy || all.is_empty())
        .on_click(move |on: &bool, _, cx| {
            let on = *on;
            this.update(cx, |app, cx| app.set_drivers(&all, on, cx))
                .ok();
        });
    let expand = Button::new("drivers-expand")
        .small()
        .ghost()
        .icon(IconName::ChevronsUpDown)
        .label(if any_open {
            "Collapse all"
        } else {
            "Expand all"
        })
        .disabled(brand_names.is_empty())
        .on_click(cx.listener(move |app, _, _, cx| {
            app.open_brands(&brand_names, !any_open, searching, cx)
        }));

    let filter = ButtonGroup::new("driver-filter")
        .outline()
        .small()
        .child(
            Button::new("drivers-on")
                .label(format!("On ({on_count})"))
                .selected(!state.show_all)
                .on_click(cx.listener(|app, _, _, cx| app.show_all_drivers(false, cx))),
        )
        .child(
            Button::new("drivers-all")
                .label(format!("All ({})", list.len()))
                .selected(state.show_all)
                .on_click(cx.listener(|app, _, _, cx| app.show_all_drivers(true, cx))),
        );

    let pending = state.edits.len();
    let actions = (pending > 0 || state.busy).then(|| {
        h_flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("drivers-apply")
                    .label("Apply and rescan")
                    .small()
                    .primary()
                    .loading(state.busy)
                    .disabled(state.busy)
                    .on_click(cx.listener(|app, _, _, cx| app.apply_drivers(cx))),
            )
            .child(
                Button::new("drivers-discard")
                    .label("Discard")
                    .small()
                    .ghost()
                    .disabled(state.busy)
                    .on_click(cx.listener(|app, _, _, cx| app.discard_driver_edits(cx))),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(if state.busy {
                        "Saving and looking for devices…".to_string()
                    } else if pending == 1 {
                        "1 driver changed".to_string()
                    } else {
                        format!("{pending} drivers changed")
                    }),
            )
    });

    let content: AnyElement = if rows.is_empty() {
        div()
            .p_2()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(if searching {
                "No driver matches."
            } else {
                "No drivers are on."
            })
            .into_any_element()
    } else {
        let height = (ROW_HEIGHT * rows.len() as f32 + px(8.)).min(LIST_MAX_HEIGHT);
        let rows = Rc::new(rows);
        let busy = state.busy;
        let this = cx.entity().downgrade();
        div()
            .relative()
            .h(height)
            .child(
                uniform_list("drivers", rows.len(), move |range, _, cx| {
                    range
                        .map(|ix| row(ix, &rows[ix], busy, this.clone(), cx))
                        .collect::<Vec<_>>()
                })
                .track_scroll(&state.scroll)
                .size_full()
                .py_1(),
            )
            .vertical_scrollbar(&state.scroll)
            .into_any_element()
    };

    v_flex()
        .gap(size::SMALL_GAP)
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(size::SETTINGS_LABEL * 2.)
                        .child(Input::new(&app.driver_search).small().cleanable(true)),
                )
                .child(filter)
                .child(div().flex_1())
                .child(expand),
        )
        .children(actions)
        .child(
            div()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius)
                .bg(theme.background)
                .child(
                    h_flex()
                        .h(ROW_HEIGHT + px(4.))
                        .px_2()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(bulk),
                )
                .child(content),
        )
}

fn row(ix: usize, row: &Row, busy: bool, this: WeakEntity<PromitApp>, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let base = h_flex()
        .w_full()
        .h(ROW_HEIGHT)
        .px_2()
        .gap_2()
        .items_center();
    match row {
        Row::Brand {
            name,
            open,
            on,
            total,
            shown,
            all_on,
        } => {
            let brand = name.clone();
            let drivers = shown.clone();
            let set = this.clone();
            let count = if *on > 0 {
                format!("{on} of {total} on")
            } else {
                total.to_string()
            };
            // The switch sits outside the part that opens and closes the brand.
            let header = h_flex()
                .id(("driver-brand", ix))
                .flex_1()
                .h_full()
                .px_1()
                .gap_2()
                .items_center()
                .cursor_pointer()
                .rounded(theme.radius)
                .hover(|s| s.bg(theme.secondary))
                .child(
                    Icon::new(if *open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .small()
                    .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(count),
                )
                .on_click(move |_, _, cx| {
                    this.update(cx, |app, cx| app.toggle_brand(&brand, cx)).ok();
                });
            base.child(
                Switch::new(("driver-brand-switch", ix))
                    .small()
                    .checked(*all_on)
                    .disabled(busy)
                    .on_click(move |on: &bool, _, cx| {
                        let on = *on;
                        set.update(cx, |app, cx| app.set_drivers(&drivers, on, cx))
                            .ok();
                    }),
            )
            .child(header)
            .into_any_element()
        }
        Row::Driver { name, on, changed } => {
            let driver = name.clone();
            base.pl(px(56.))
                .child(
                    Switch::new(("driver", ix))
                        .small()
                        .checked(*on)
                        .disabled(busy)
                        .on_click(move |on: &bool, _, cx| {
                            let on = *on;
                            this.update(cx, |app, cx| app.toggle_driver(&driver, on, cx))
                                .ok();
                        }),
                )
                .child(div().text_sm().truncate().child(name.clone()))
                .when(*changed, |r| {
                    r.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("changed"),
                    )
                })
                .into_any_element()
        }
    }
}
