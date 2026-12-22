//! The Games page: the games that switch to a profile while they run, each with its
//! profile, and adding one from the programs open now or from its file.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use promitrgb_core::games::{Game, GameMatch};
use promitrgb_sys::ProgramWatch;

use super::page::page;
use super::style::size;
use crate::app::PromitApp;
use crate::presets::Renaming;

pub fn render(app: &PromitApp, cx: &mut Context<PromitApp>) -> AnyElement {
    let theme = cx.theme().clone();
    let muted = |text: &'static str| {
        div()
            .max_w(px(560.))
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let mut rows = v_flex().gap_2();
    for g in &app.games.list.games {
        rows = rows.child(game_row(app, g, cx));
    }
    page()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Games"),
        )
        .child(muted(
            "While a game runs, its profile is on. When the game closes, your lighting goes \
             back to how it was, except on devices you changed in the meantime.",
        ))
        .when(!ProgramWatch::SUPPORTED, |p| {
            p.child(muted("Noticing games only works on Windows so far."))
        })
        .child(h_flex().child(add_button(cx)))
        .children(
            app.games
                .error
                .as_ref()
                .map(|e| div().text_sm().text_color(theme.danger).child(e.clone())),
        )
        .when(app.games.list.games.is_empty(), |p| {
            p.child(muted("No games yet."))
        })
        .child(rows)
        .into_any_element()
}

/// Add game: a menu of the programs with a window open, and Browse.
fn add_button(cx: &mut Context<PromitApp>) -> impl IntoElement {
    let this = cx.entity().downgrade();
    Button::new("add-game")
        .icon(IconName::Plus)
        .label("Add game")
        .primary()
        .small()
        .disabled(!ProgramWatch::SUPPORTED)
        .dropdown_menu(move |mut menu, _, _| {
            // Read once, as the menu opens.
            let open = promitrgb_sys::open_programs();
            menu = menu.label("Open now");
            for p in open {
                let file = p.path.file_name().unwrap_or_default().to_string_lossy();
                let label = format!("{} ({file})", shortened(&p.title));
                let this = this.clone();
                menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    this.update(cx, |app, cx| app.add_game(&p.title, &p.path, cx))
                        .ok();
                }));
            }
            let this = this.clone();
            menu.separator()
                .item(
                    PopupMenuItem::new("Browse for its .exe…").on_click(move |_, _, cx| {
                        this.update(cx, |app, cx| app.browse_for_game(cx)).ok();
                    }),
                )
        })
}

/// A window title short enough for a menu.
fn shortened(title: &str) -> String {
    const MAX: usize = 40;
    if title.chars().count() <= MAX {
        return title.to_string();
    }
    title.chars().take(MAX - 1).chain(['…']).collect()
}

/// A game: on or off, its name and program, how it stands, its profile, and a menu.
fn game_row(app: &PromitApp, game: &Game, cx: &mut Context<PromitApp>) -> impl IntoElement {
    let theme = cx.theme().clone();
    let this = cx.entity().downgrade();
    let id = game.id.clone();
    let element_id = |what: &str| SharedString::from(format!("{what}-{id}"));
    let GameMatch::Exe {
        name: file,
        folder,
        only_folder,
    } = &game.found_by;
    let program = if *only_folder {
        folder.join(file).display().to_string()
    } else {
        file.clone()
    };

    let profile = game.profile_id.as_deref().map(|p| app.profiles.get(p));
    let running = game.enabled && app.games.running.is_running(game);
    let in_use = app
        .games
        .session
        .on
        .as_ref()
        .is_some_and(|o| o.game_id == game.id);
    let status = match (&profile, running) {
        (Some(None), _) => Some("Its profile was deleted"),
        (_, true) if in_use => Some("Running: profile on"),
        (Some(_), true) => Some("Running: another game's profile is on"),
        (None, true) => Some("Running"),
        _ => None,
    };

    let name = if app.renaming == Some(Renaming::Game(game.id.clone())) {
        div()
            .w(size::GAME_RENAME)
            .on_key_down(cx.listener(|app, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    app.on_escape(window, cx);
                }
            }))
            .child(Input::new(&app.rename_input).small())
            .into_any_element()
    } else {
        div()
            .text_sm()
            .truncate()
            .when(!game.enabled, |d| d.text_color(theme.muted_foreground))
            .child(game.name.clone())
            .into_any_element()
    };

    let toggle = Checkbox::new(element_id("game-on"))
        .checked(game.enabled)
        .on_click({
            let (id, this) = (id.clone(), this.clone());
            move |on, _, cx| {
                let on = *on;
                this.update(cx, |app, cx| app.edit_game(&id, |g| g.enabled = on, cx))
                    .ok();
            }
        });

    let profiles = app.profiles.list();
    let label = match &profile {
        Some(Some(p)) => p.name.clone(),
        _ => "Choose a profile".to_string(),
    };
    let picker = Button::new(element_id("game-profile"))
        .label(label)
        .dropdown_caret(true)
        .small()
        .outline()
        .dropdown_menu({
            let (id, this, current) = (id.clone(), this.clone(), game.profile_id.clone());
            move |mut menu, _, _| {
                if profiles.is_empty() {
                    menu = menu.label("Make a profile on the Profiles page first");
                }
                for (profile, name) in &profiles {
                    let (id, this, profile) = (id.clone(), this.clone(), profile.clone());
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(current.as_ref() == Some(&profile))
                            .on_click(move |_, _, cx| {
                                let p = Some(profile.clone());
                                this.update(cx, |app, cx| {
                                    app.edit_game(&id, |g| g.profile_id = p, cx)
                                })
                                .ok();
                            }),
                    );
                }
                menu
            }
        });

    let only_folder = *only_folder;
    let more = Button::new(element_id("game-more"))
        .icon(IconName::Ellipsis)
        .ghost()
        .small()
        .dropdown_menu(move |menu, _, _| {
            let act = |f: fn(&mut PromitApp, &str, &mut Window, &mut Context<PromitApp>)| {
                let (id, this) = (id.clone(), this.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    this.update(cx, |app, cx| f(app, &id, window, cx)).ok();
                }
            };
            menu.item(
                PopupMenuItem::new("Rename").on_click(act(|app, id, window, cx| {
                    app.start_game_rename(id, window, cx)
                })),
            )
            .item(
                PopupMenuItem::new("Only in this folder")
                    .checked(only_folder)
                    .on_click(act(|app, id, _, cx| app.toggle_game_folder(id, cx))),
            )
            .separator()
            .item(
                PopupMenuItem::new("Remove")
                    .on_click(act(|app, id, _, cx| app.remove_game(id, cx))),
            )
        });

    h_flex()
        .gap_3()
        .items_center()
        .min_h(size::ROW_HEIGHT)
        .child(toggle)
        .child(
            v_flex().flex_1().min_w_0().child(name).child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(div().truncate().child(program))
                    .children(status.map(|s| div().flex_none().child(format!("· {s}")))),
            ),
        )
        .child(picker)
        .child(more)
}
