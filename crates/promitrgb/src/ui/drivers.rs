//! The Settings page's Drivers section: OpenRGB's detectors with on/off switches.
//!
//! OpenRGB has about two thousand, so the list shows the ones that are on unless asked
//! for all, narrows by a search, and draws at most [`MAX_ROWS`] at once. Switches only
//! change the list here; "Apply and rescan" sends them all at once, so OpenRGB rescans
//! once however many were changed.

use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::backend::{ConnectionStatus, Driver};

use super::style::size;
use super::widgets::heading;
use crate::app::PromitApp;

/// Most rows drawn at once; the search narrows the rest down.
const MAX_ROWS: usize = 100;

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
    let query = app.driver_search.read(cx).value().to_lowercase();
    let searching = !query.trim().is_empty();
    let shown: Vec<&Driver> = list
        .iter()
        .filter(|d| {
            // A changed switch stays in view until applied, even in the "on" list.
            (state.show_all || searching || state.is_on(d) || state.edits.contains_key(&d.name))
                && (!searching || d.name.to_lowercase().contains(query.trim()))
        })
        .collect();
    let more = shown.len().saturating_sub(MAX_ROWS);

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

    let mut rows = v_flex().gap_1();
    for (i, d) in shown.iter().take(MAX_ROWS).enumerate() {
        let name = d.name.clone();
        let this = cx.entity().downgrade();
        let changed = state.edits.contains_key(&d.name);
        rows = rows.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    Switch::new(("driver", i))
                        .small()
                        .checked(state.is_on(d))
                        .disabled(state.busy)
                        .on_click(move |on: &bool, _, cx| {
                            let on = *on;
                            this.update(cx, |app, cx| app.toggle_driver(&name, on, cx))
                                .ok();
                        }),
                )
                .child(div().text_sm().child(d.name.clone()))
                .when(changed, |r| {
                    r.child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child("changed"),
                    )
                }),
        );
    }
    if shown.is_empty() {
        rows = rows.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(if searching {
                    "No driver matches."
                } else {
                    "No drivers are on."
                }),
        );
    }
    if more > 0 {
        rows = rows.child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(format!("{more} more. Search to narrow the list down.")),
        );
    }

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
                .child(filter),
        )
        .children(actions)
        .child(rows)
}
