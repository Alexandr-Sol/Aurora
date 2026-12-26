//! Main window chrome: top navigation, friends drawer, status bar, toasts.

use crate::app::SteamApp;
use client::Command;
use egui::{Align, Align2, Layout, Margin, Rect, Sense, Stroke, Ui, vec2};
use extensions::{Action, Env, Placement};
use i18n::t;
use model::{Persona, PersonaState, art};
use ui::widgets::EditMenu;
use ui::{Theme, icons, widgets as w};

/// Header height: a 56 px bar holding 36 px controls.
const TOP_BAR: f32 = 56.0;
const CTRL: f32 = w::CONTROL_LG;

#[allow(dead_code)]
pub fn show(app: &mut SteamApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    show_with_theme(app, ui, actions, None, None, None, None, None);
}

#[allow(clippy::too_many_arguments)]
pub fn show_with_theme(
    app: &mut SteamApp,
    ui: &mut Ui,
    actions: &mut Vec<Action>,
    resolved: Option<&themes::ResolvedTheme>,
    bg_tex: Option<&egui::TextureHandle>,
    logo_tex: Option<&egui::TextureHandle>,
    mut paint_bg: Option<&mut dyn FnMut(&egui::Painter, Rect)>,
    mut paint_chrome: Option<&mut dyn FnMut(&egui::Painter, Rect)>,
) {
    if let Some(res) = resolved {
        if !res.layout.shell.is_empty() {
            crate::theme_renderer::render_shell(
                app,
                ui,
                actions,
                res,
                bg_tex,
                logo_tex,
                paint_bg,
                paint_chrome,
            );
            return;
        }
    }

    let t = app.prefs.theme.clone();
    let wr = crate::chrome::window_rounding(ui.ctx());
    let top_round = egui::CornerRadius {
        nw: wr.nw,
        ne: wr.ne,
        sw: 0,
        se: 0,
    };
    let bot_round = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: wr.sw,
        se: wr.se,
    };

    egui::Panel::top("topbar")
        .exact_size(TOP_BAR)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(t.header_bg())
                .corner_radius(top_round)
                .inner_margin(Margin {
                    left: 10,
                    right: 0,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ui, |ui| {
            if let Some(f) = paint_chrome.as_deref_mut() {
                f(ui.painter(), ui.max_rect());
            }
            top_bar(app, ui, &t, actions);
        });

    egui::Panel::bottom("statusbar")
        .exact_size(34.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(t.chrome)
                .corner_radius(bot_round)
                .inner_margin(Margin::symmetric(16, 0)),
        )
        .show(ui, |ui| status_bar(app, ui, &t));

    if app.prefs.friends_open && app.prefs.page != "community" {
        egui::Panel::right("friends")
            .exact_size(290.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(t.chrome).inner_margin(Margin {
                left: 14,
                right: 10,
                top: 16,
                bottom: 8,
            }))
            .show(ui, |ui| friends_drawer(app, ui, &t, actions));
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(t.bg))
        .show(ui, |ui| {
            let panel_rect = ui.max_rect();
            if let (Some(tex), Some(res)) = (bg_tex, resolved) {
                crate::theme_renderer::paint_background_texture(
                    ui,
                    panel_rect,
                    tex,
                    res.background_fit,
                    res.background_opacity,
                    res.background_tint,
                );
            }
            if let Some(f) = paint_bg.as_deref_mut() {
                f(ui.painter(), panel_rect);
            }
            show_active_page(app, ui, &t, actions);
        });
}

/// Compact single-column library view (`View -> Small Mode`).
pub fn show_small_mode(app: &mut SteamApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let t = app.prefs.theme.clone();
    let wr = crate::chrome::window_rounding(ui.ctx());
    let top_round = egui::CornerRadius {
        nw: wr.nw,
        ne: wr.ne,
        sw: 0,
        se: 0,
    };
    let bot_round = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: wr.sw,
        se: wr.se,
    };

    egui::Panel::top("small-topbar")
        .exact_size(TOP_BAR)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(t.header_bg())
                .corner_radius(top_round)
                .inner_margin(Margin {
                    left: 8,
                    right: 6,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ui, |ui| {
            let rect = ui.max_rect();
            crate::chrome::drag_area(ui, rect.expand2(vec2(8.0, 0.0)), true);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                app_menu(app, ui, &t, actions);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    crate::chrome::window_buttons(ui, &t, TOP_BAR, true);
                    if w::icon_button_sized(ui, &t, icons::GRID, t!("Large Mode"), false, 0, CTRL)
                        .clicked()
                    {
                        actions.push(Action::ToggleSmallMode);
                    }
                    if w::icon_button_sized(
                        ui,
                        &t,
                        icons::MONITOR,
                        t!("Big Picture mode"),
                        false,
                        0,
                        CTRL,
                    )
                    .clicked()
                    {
                        actions.push(Action::EnterBigPicture);
                    }
                    let unread = app.state.total_unread();
                    if w::icon_button_sized(
                        ui,
                        &t,
                        icons::USERS,
                        t!("Friends"),
                        app.friends_window.open,
                        unread,
                        CTRL,
                    )
                    .clicked()
                    {
                        app.friends_window.open = !app.friends_window.open;
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(t.bg)
                .corner_radius(bot_round)
                .inner_margin(Margin::symmetric(10, 8)),
        )
        .show(ui, |ui| {
            let env = Env {
                state: &app.state,
                local: &app.local,
                theme: &app.prefs.theme,
                zoom: app.prefs.zoom,
                client: &app.client,
                actions: &mut *actions,
            };
            app.registry
                .with_ext::<crate::builtin::library::Library, _>("library", env, |lib, mut cx| {
                    lib.show_small_mode(ui, &t, &mut cx);
                });
        });
}

pub(crate) fn show_active_page(
    app: &mut SteamApp,
    ui: &mut Ui,
    t: &Theme,
    actions: &mut Vec<Action>,
) {
    let page = app.prefs.page.clone();
    // Offline: pages that need Steam say so instead.
    if crate::offline_ui::page(app, ui, &page) {
        return;
    }
    if page == "downloads" {
        crate::offline_ui::downloads_notice(app, ui, t);
    }
    let env = Env {
        state: &app.state,
        local: &app.local,
        theme: &app.prefs.theme,
        zoom: app.prefs.zoom,
        client: &app.client,
        actions: &mut *actions,
    };
    if !app.registry.show_page(&page, ui, env) {
        w::empty(ui, t, icons::WARNING, t!("Page not found"), &page);
    }
}

fn top_bar(app: &mut SteamApp, ui: &mut Ui, t: &Theme, actions: &mut Vec<Action>) {
    let rect = ui.max_rect();
    // Empty parts of the bar move the window (we draw our own title bar).
    crate::chrome::drag_area(ui, rect.expand2(vec2(10.0, 0.0)), true);
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(4.0);
        app_menu(app, ui, t, actions);
        ui.add_space(6.0);

        let pages = app.registry.pages();
        let current = app.prefs.page.clone();
        let mut hover_menu = HoverMenuBar::new(egui::Id::unique("nav-hover-menu"));
        for p in pages.iter().filter(|p| p.placement == Placement::Main) {
            let icon = (!p.icon.is_empty()).then_some(p.icon.as_str());
            let tab = w::nav_tab_icon(
                ui,
                t,
                icon,
                &i18n::tr_dyn(&p.title),
                current == p.id,
                TOP_BAR,
            );
            if tab.clicked() {
                actions.push(Action::Navigate {
                    page: p.id.clone(),
                    arg: None,
                });
            }
            hover_menu.add(&p.id, &tab, tab_menu_items(app, &p.id));
        }
        if let Some(pick) = hover_menu.show(ui, t) {
            apply_hover_pick(app, actions, pick);
        }
        let plugin_pages: Vec<_> = pages
            .iter()
            .filter(|p| p.placement == Placement::Apps)
            .collect();
        if !plugin_pages.is_empty() {
            let active = plugin_pages.iter().any(|p| p.id == current);
            let resp = w::nav_tab_icon(
                ui,
                t,
                Some(icons::PLUGS),
                &format!("{} {}", t!("Plugins"), icons::CARET_DOWN),
                active,
                TOP_BAR,
            );
            egui::Popup::menu(&resp).width(220.0).show(|ui| {
                for p in &plugin_pages {
                    let label = format!("{}   {}", p.icon, p.title);
                    if ui
                        .add(
                            egui::Button::selectable(
                                current == p.id,
                                w::text_medium(label, 14.0, t.text),
                            )
                            .min_size(vec2(200.0, 34.0)),
                        )
                        .clicked()
                    {
                        actions.push(Action::Navigate {
                            page: p.id.clone(),
                            arg: None,
                        });
                    }
                }
            });
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            crate::chrome::window_buttons(ui, t, TOP_BAR, true);
            ui.add_space(6.0);
            account_menu(app, ui, t, actions);
            crate::offline_ui::badge(app, ui, t);
            // Like Steam: no wallet button while it's empty.
            if let Some((balance, currency)) = app
                .state
                .wallet
                .filter(|(b, _)| *b > 0 || app.state.wallet_pending > 0)
            {
                wallet_button(ui, t, balance, currency, app.state.wallet_pending, actions);
            }
            let unread = app.state.total_unread();
            if w::icon_button_sized(
                ui,
                t,
                icons::MONITOR,
                t!("Big Picture mode"),
                false,
                0,
                CTRL,
            )
            .clicked()
            {
                app.bigpicture.enter(ui.ctx());
            }
            notifications_button(app, ui, t, actions);
            let fr = w::icon_button_sized(
                ui,
                t,
                icons::USERS,
                t!("Friends"),
                app.prefs.friends_open,
                unread,
                CTRL,
            );
            if fr.clicked() {
                app.prefs.friends_open = !app.prefs.friends_open;
            }
            friends_hover(app, ui, t, &fr, actions);
        });
    });
}

/// One entry of a header tab's hover menu.
#[derive(Clone)]
pub(crate) enum HoverItem {
    Separator,
    Link {
        icon: &'static str,
        label: String,
        page: &'static str,
        arg: Option<String>,
    },
    Status {
        state: PersonaState,
        active: bool,
    },
}

pub(crate) enum HoverPick {
    Navigate(String, Option<String>),
    Status(PersonaState),
}

pub(crate) fn apply_hover_pick(app: &mut SteamApp, actions: &mut Vec<Action>, pick: HoverPick) {
    match pick {
        HoverPick::Navigate(page, arg) => actions.push(Action::Navigate { page, arg }),
        HoverPick::Status(s) => app.set_persona_state(s),
    }
}

/// Shortcuts into a page, like Steam's menus under STORE / LIBRARY /
/// COMMUNITY / your name.
pub(crate) fn tab_menu_items(app: &SteamApp, page: &str) -> Vec<HoverItem> {
    let e = |icon, label: &str, page, arg: Option<String>| HoverItem::Link {
        icon,
        label: label.to_string(),
        page,
        arg,
    };
    let me = app.state.steam_id;
    match page {
        "store" => vec![
            e(icons::SPARKLE, t!("Featured"), "store", None),
            e(icons::SLIDERS, t!("Browse"), "store", Some("browse".into())),
            HoverItem::Separator,
            e(
                icons::TAG,
                t!("Specials"),
                "store",
                Some("section:specials".into()),
            ),
            e(
                icons::FIRE,
                t!("Top sellers"),
                "store",
                Some("section:top_sellers".into()),
            ),
            e(
                icons::STAR,
                t!("New releases"),
                "store",
                Some("section:new_releases".into()),
            ),
            e(
                icons::CALENDAR,
                t!("Coming soon"),
                "store",
                Some("section:coming_soon".into()),
            ),
            HoverItem::Separator,
            e(
                icons::HEART,
                t!("Wishlist"),
                "store",
                Some("wishlist".into()),
            ),
            e(icons::CART, t!("Cart"), "store", Some("cart".into())),
        ],
        "library" => vec![
            e(icons::HOUSE, t!("Home"), "library", None),
            e(icons::DOWNLOAD, t!("Downloads"), "downloads", None),
            HoverItem::Separator,
            e(
                icons::RESTORE,
                t!("Restore game backup…"),
                "library",
                Some("restore".into()),
            ),
        ],
        crate::builtin::community_home::PAGE => vec![
            e(
                icons::HOUSE,
                t!("Home"),
                crate::builtin::community_home::PAGE,
                None,
            ),
            e(
                icons::LIGHTNING,
                t!("Friends activity"),
                crate::builtin::community_home::PAGE,
                Some("friends".into()),
            ),
            e(
                icons::COMPASS,
                t!("Explore"),
                crate::builtin::community_home::PAGE,
                Some("explore".into()),
            ),
            e(
                icons::NOTE,
                t!("Developers"),
                crate::builtin::community_home::PAGE,
                Some("developers".into()),
            ),
            e(
                icons::CHATS,
                t!("Discussions"),
                crate::builtin::community_home::PAGE,
                Some("discussions".into()),
            ),
            HoverItem::Separator,
            e(icons::USERS, t!("Friends"), "community", None),
            e(icons::CUBE, t!("Workshop"), "workshop", None),
            e(icons::BACKPACK, t!("Inventory"), "inventory", None),
        ],
        "profile" => {
            let mut items = vec![
                e(icons::USER_CIRCLE, t!("My profile"), "profile", None),
                e(
                    icons::CONTROLLER,
                    t!("Games"),
                    "profile",
                    Some(format!("{me}/games")),
                ),
                e(icons::BACKPACK, t!("Inventory"), "inventory", None),
                HoverItem::Separator,
            ];
            let current = app
                .state
                .me()
                .map(|p| p.state)
                .unwrap_or(app.prefs.persona_state);
            for state in PersonaState::SELECTABLE {
                items.push(HoverItem::Status {
                    state,
                    active: current == state,
                });
            }
            if let Some((b, c)) = app.state.wallet {
                let amount = if app.state.wallet_pending > 0 {
                    format!(
                        "{} (+{})",
                        model::format_money(b, c),
                        model::format_money(app.state.wallet_pending, c)
                    )
                } else {
                    model::format_money(b, c)
                };
                items.push(HoverItem::Separator);
                items.push(e(
                    icons::COINS,
                    &format!("{}: {amount}", t!("Steam Wallet")),
                    "settings",
                    Some("history".into()),
                ));
            }
            items
        }
        _ => Vec::new(),
    }
}

struct HoverTab {
    page_id: String,
    pill: Rect,
    bridge: Rect,
    hovered: bool,
    items: Vec<HoverItem>,
}

#[derive(Clone, Default)]
struct HoverMenuState {
    active: Option<String>,
    open_since: Option<f64>,
    last_over: f64,
    is_open: bool,
    open_t: f32,
    switched_at: f64,
    last_frame: f64,
    anim_x: Option<f32>,
    anim_w: Option<f32>,
    anim_h: Option<f32>,
    menu_rect: Option<Rect>,
}

/// Shared hover menu for a row of header tabs: waits briefly before opening,
/// then glides smoothly between tabs with height morphing and content fade.
pub(crate) struct HoverMenuBar {
    id: egui::Id,
    tabs: Vec<HoverTab>,
}

impl HoverMenuBar {
    pub(crate) fn new(id: egui::Id) -> Self {
        Self {
            id,
            tabs: Vec::new(),
        }
    }

    pub(crate) fn add(&mut self, page_id: &str, anchor: &egui::Response, items: Vec<HoverItem>) {
        if items.is_empty() {
            return;
        }
        let pill = Rect::from_center_size(
            anchor.rect.center(),
            vec2(anchor.rect.width(), w::CONTROL_LG),
        );
        // Bridge covers the gap down to the menu so sliding diagonally off a tab never drops it.
        let bridge = Rect::from_min_max(
            pill.left_top(),
            egui::pos2(pill.right(), anchor.rect.bottom() + 8.0),
        );
        self.tabs.push(HoverTab {
            page_id: page_id.to_string(),
            pill,
            bridge,
            hovered: anchor.hovered(),
            items,
        });
    }

    pub(crate) fn show(self, ui: &mut Ui, t: &Theme) -> Option<HoverPick> {
        const OPEN_DELAY: f64 = 0.20;
        const CLOSE_GRACE: f64 = 0.18;
        const PENDING_GRACE: f64 = 0.08;
        const FADE_TIME: f64 = 0.12;
        const ROW_SPACING: f32 = 2.0;

        let now = ui.input(|i| i.time);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let mut state: HoverMenuState = ui.data(|d| d.get_temp(self.id)).unwrap_or_default();

        let popup_open = egui::Popup::is_any_open(ui.ctx());
        let over_menu = !popup_open
            && pointer
                .zip(state.menu_rect)
                .is_some_and(|(p, r)| r.expand(8.0).contains(p));
        let hovered_tab = if popup_open {
            None
        } else {
            self.tabs.iter().find(|tab| {
                tab.hovered || (state.is_open && pointer.is_some_and(|p| tab.bridge.contains(p)))
            })
        };
        let pointer_on_controls = hovered_tab.is_some() || (over_menu && state.is_open);

        if popup_open {
            state.is_open = false;
            state.open_since = None;
        } else if let Some(tab) = hovered_tab {
            state.last_over = now;
            if !state.is_open {
                if state.open_t > 0.01 {
                    // Pointer returned during fade-out: re-open immediately.
                    state.is_open = true;
                    state.open_since = None;
                    if state.active.as_deref() != Some(tab.page_id.as_str()) {
                        state.active = Some(tab.page_id.clone());
                        state.switched_at = now;
                    }
                } else {
                    if state.active.as_deref() != Some(tab.page_id.as_str()) {
                        state.active = Some(tab.page_id.clone());
                        state.open_since = Some(now);
                    }
                    if state.open_since.is_some_and(|s| now - s >= OPEN_DELAY) {
                        state.is_open = true;
                        state.switched_at = now;
                        state.last_frame = now;
                        state.anim_x = None;
                        state.anim_w = None;
                        state.anim_h = None;
                    }
                }
            } else if state.active.as_deref() != Some(tab.page_id.as_str()) {
                state.active = Some(tab.page_id.clone());
                state.switched_at = now;
            }
        } else if over_menu && state.is_open {
            state.last_over = now;
        } else if state.is_open {
            if now - state.last_over > CLOSE_GRACE {
                state.is_open = false;
                state.open_since = None;
            }
        } else if state.open_t <= 0.01 && now - state.last_over > PENDING_GRACE {
            state = HoverMenuState::default();
        }

        if !state.is_open && state.open_t <= 0.01 {
            if state.open_since.is_some() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(40));
            }
            ui.data_mut(|d| d.insert_temp(self.id, state));
            return None;
        }

        let Some(tab) = state
            .active
            .as_deref()
            .and_then(|id| self.tabs.iter().find(|tab| tab.page_id == id))
        else {
            ui.data_mut(|d| d.remove::<HoverMenuState>(self.id));
            return None;
        };

        let dt = (now - state.last_frame).clamp(0.0, 0.05) as f32;
        if state.is_open {
            let step = if state.open_t == 0.0 {
                dt.max(1.0 / 60.0)
            } else {
                dt
            };
            state.open_t = (state.open_t + step / FADE_TIME as f32).min(1.0);
        } else {
            state.open_t = (state.open_t - dt.max(1.0 / 60.0) / FADE_TIME as f32).max(0.0);
        }

        if state.open_t <= 0.01 && !state.is_open {
            ui.data_mut(|d| d.remove::<HoverMenuState>(self.id));
            return None;
        }

        let target_w = menu_content_width(ui, &tab.items);
        let target_h = menu_content_height(t, &tab.items, ROW_SPACING);

        let k = 1.0 - (-dt * 18.0).exp();
        let cur_w = match state.anim_w {
            Some(w) if (target_w - w).abs() >= 0.5 => w + (target_w - w) * k,
            _ => target_w,
        };
        let screen = ui.ctx().content_rect();
        let max_x = (screen.right() - (cur_w + 12.0) - 8.0).max(screen.left() + 8.0);
        let target_x = tab.pill.left().clamp(screen.left() + 8.0, max_x);
        let y = tab.pill.bottom() + 6.0;

        let cur_x = match state.anim_x {
            Some(x) if (target_x - x).abs() >= 0.5 => x + (target_x - x) * k,
            _ => target_x,
        };
        let cur_h = match state.anim_h {
            Some(h) if (target_h - h).abs() >= 0.5 => h + (target_h - h) * k,
            _ => target_h,
        };
        state.anim_x = Some(cur_x);
        state.anim_w = Some(cur_w);
        state.anim_h = Some(cur_h);
        state.last_frame = now;

        let content_alpha = (((now - state.switched_at) / FADE_TIME) as f32).clamp(0.0, 1.0);
        let mut picked = None;
        let area = egui::Area::new(self.id.with("area"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(cur_x, y))
            .show(ui.ctx(), |ui| {
                ui.multiply_opacity(state.open_t);
                egui::Frame::new()
                    .fill(t.chrome)
                    .stroke(if t.widget_style == ui::WidgetStyle::Adwaita {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, t.border)
                    })
                    .corner_radius(t.corner())
                    .shadow(egui::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(130),
                    })
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let (content_rect, _) =
                            ui.allocate_exact_size(vec2(cur_w, cur_h), Sense::hover());
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(Rect::from_min_size(
                                    content_rect.min,
                                    vec2(cur_w.max(target_w), target_h.max(cur_h)),
                                ))
                                .layout(Layout::top_down(Align::LEFT)),
                        );
                        child.set_clip_rect(content_rect.intersect(ui.clip_rect()));
                        child.multiply_opacity(content_alpha);
                        child.spacing_mut().item_spacing.y = ROW_SPACING;
                        for item in &tab.items {
                            match item {
                                HoverItem::Separator => {
                                    let (r, _) =
                                        child.allocate_exact_size(vec2(cur_w, 9.0), Sense::hover());
                                    child.painter().hline(
                                        r.x_range().shrink(6.0),
                                        r.center().y,
                                        Stroke::new(1.0, t.border),
                                    );
                                }
                                HoverItem::Link {
                                    icon,
                                    label,
                                    page,
                                    arg,
                                } => {
                                    if w::menu_item(&mut child, t, icon, label).clicked()
                                        && state.is_open
                                    {
                                        picked = Some(HoverPick::Navigate(
                                            page.to_string(),
                                            arg.clone(),
                                        ));
                                    }
                                }
                                HoverItem::Status { state: s, active } => {
                                    let row_h = if t.widget_style == ui::WidgetStyle::Adwaita {
                                        t.native_metrics
                                            .map(|m| m.min_height)
                                            .unwrap_or(34.0)
                                            .max(30.0)
                                    } else {
                                        30.0
                                    };
                                    let (r, resp) = child.allocate_exact_size(
                                        vec2(child.available_width(), row_h),
                                        Sense::click(),
                                    );
                                    if *active || resp.hovered() {
                                        child.painter().rect_filled(
                                            r,
                                            t.corner_small(),
                                            if *active {
                                                w::active_fill(t)
                                            } else {
                                                t.surface_hover
                                            },
                                        );
                                    }
                                    let probe = model::Persona {
                                        state: *s,
                                        ..Default::default()
                                    };
                                    child.painter().circle_filled(
                                        egui::pos2(r.left() + 18.0, r.center().y),
                                        4.5,
                                        steam_status_color(&probe),
                                    );
                                    child.painter().text(
                                        egui::pos2(r.left() + 36.0, r.center().y),
                                        Align2::LEFT_CENTER,
                                        i18n::tr_dyn(s.label()),
                                        w::font_medium(13.5),
                                        if *active {
                                            t.text
                                        } else {
                                            w::mix(t.text_dim, t.text, 0.6)
                                        },
                                    );
                                    if *active {
                                        child.painter().text(
                                            egui::pos2(r.right() - 14.0, r.center().y),
                                            Align2::RIGHT_CENTER,
                                            icons::CHECK,
                                            w::font(13.0),
                                            t.accent_text(),
                                        );
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                        && state.is_open
                                    {
                                        picked = Some(HoverPick::Status(*s));
                                    }
                                }
                            }
                        }
                    });
            });

        state.menu_rect = Some(area.response.rect);
        if picked.is_some() {
            state.is_open = false;
            state.open_since = None;
            state.menu_rect = None;
        }
        if !state.is_open
            || state.open_t < 1.0
            || (target_x - cur_x).abs() >= 0.5
            || (target_w - cur_w).abs() >= 0.5
            || (target_h - cur_h).abs() >= 0.5
            || content_alpha < 1.0
        {
            ui.ctx().request_repaint();
        } else if !pointer_on_controls {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(40));
        }

        ui.data_mut(|d| d.insert_temp(self.id, state));
        picked
    }
}

fn menu_content_width(ui: &Ui, items: &[HoverItem]) -> f32 {
    let max_label = items
        .iter()
        .filter_map(|item| match item {
            HoverItem::Separator => None,
            HoverItem::Link { label, .. } => Some((label.clone(), 52.0)),
            HoverItem::Status { state, .. } => Some((i18n::tr_dyn(state.label()), 68.0)),
        })
        .map(|(label, pad)| {
            ui.painter()
                .layout_no_wrap(label, w::font_medium(13.5), egui::Color32::WHITE)
                .size()
                .x
                + pad
        })
        .fold(0.0f32, f32::max);
    max_label.clamp(210.0, 340.0)
}

fn menu_content_height(t: &Theme, items: &[HoverItem], spacing: f32) -> f32 {
    if items.is_empty() {
        return 0.0;
    }
    let row_h = if t.widget_style == ui::WidgetStyle::Adwaita {
        t.native_metrics
            .map(|m| m.min_height)
            .unwrap_or(34.0)
            .max(30.0)
    } else {
        30.0
    };
    let rows: f32 = items
        .iter()
        .map(|i| {
            if matches!(i, HoverItem::Separator) {
                9.0
            } else {
                row_h
            }
        })
        .sum();
    rows + spacing * items.len().saturating_sub(1) as f32
}

/// Hovering the friends button shows a quick friends list, like Steam's,
/// with a way into the undocked Friends & Chat window.
pub(crate) fn friends_hover(
    app: &mut SteamApp,
    ui: &mut Ui,
    t: &Theme,
    button: &egui::Response,
    actions: &mut Vec<Action>,
) {
    let id = egui::Id::unique("friends-hover");
    let now = ui.input(|i| i.time);
    let mut since: Option<f64> = ui.data(|d| d.get_temp(id));
    let popup_rect: Option<Rect> = ui.data(|d| d.get_temp(id.with("rect")));
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let over_popup = pointer
        .zip(popup_rect)
        .is_some_and(|(p, r)| r.expand(6.0).contains(p));
    let bridge = Rect::from_min_max(
        button.rect.left_top(),
        egui::pos2(button.rect.right(), button.rect.bottom() + 8.0),
    );
    let over_button = button.hovered() || pointer.is_some_and(|p| bridge.contains(p));
    if over_button || over_popup {
        since.get_or_insert(now);
        ui.data_mut(|d| d.insert_temp(id.with("left"), now));
    } else if pointer.is_none() {
        since = None;
    } else {
        let left: f64 = ui.data(|d| d.get_temp(id.with("left"))).unwrap_or(0.0);
        if now - left > 0.25 {
            since = None;
        }
    }
    ui.data_mut(|d| match since {
        Some(s) => {
            d.insert_temp(id, s);
        }
        None => d.remove::<f64>(id),
    });
    let visible = since.is_some_and(|start| now - start >= 0.35);
    let open_t = ui
        .ctx()
        .animate_bool_with_time(id.with("open_t"), visible, 0.12);
    if !visible && open_t <= 0.01 {
        ui.data_mut(|d| d.remove::<Rect>(id.with("rect")));
        if since.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
        }
        return;
    }
    let pos = egui::pos2(button.rect.right() - 300.0, button.rect.bottom() + 6.0);
    let area = egui::Area::new(id.with("area"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            ui.multiply_opacity(open_t);
            egui::Frame::new()
                .fill(t.chrome)
                .stroke(if t.widget_style == ui::WidgetStyle::Adwaita {
                    Stroke::NONE
                } else {
                    Stroke::new(1.0, t.border)
                })
                .corner_radius(t.corner())
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 30,
                    spread: 0,
                    color: egui::Color32::from_black_alpha(140),
                })
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    let online: Vec<_> = app
                        .state
                        .friend_refs()
                        .into_iter()
                        .filter_map(|(_, p)| {
                            p.filter(|p| p.state != PersonaState::Offline).cloned()
                        })
                        .collect();
                    ui.horizontal(|ui| {
                        ui.label(w::text_bold(t!("Friends"), 15.0, t.text));
                        ui.label(w::text(t!("{n} online", n = online.len()), 12.5, t.online));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if w::icon_button(
                                ui,
                                t,
                                icons::EXTERNAL,
                                t!("Open Friends & Chat"),
                                false,
                                0,
                            )
                            .clicked()
                            {
                                app.friends_window.open = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            let groups: Vec<_> = app
                                .state
                                .group_list()
                                .into_iter()
                                .map(|g| {
                                    (
                                        g.id,
                                        app.state.group_display_name(g),
                                        g.avatar_url.clone(),
                                        g.unread_count(),
                                        g.default_text_channel_id(),
                                        g.active_member_count.max(g.members.len() as u32),
                                    )
                                })
                                .collect();
                            if online.is_empty() && groups.is_empty() {
                                ui.label(w::text(t!("No friends online"), 13.0, t.text_faint));
                            }
                            for p in &online {
                                let (r, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 42.0),
                                    Sense::click(),
                                );
                                if !ui.is_rect_visible(r) {
                                    continue;
                                }
                                if resp.hovered() {
                                    ui.painter()
                                        .rect_filled(r, t.corner_small(), t.surface_hover);
                                }
                                let av =
                                    Rect::from_min_size(r.min + vec2(4.0, 5.0), vec2(32.0, 32.0));
                                if !w::paint_cover(
                                    ui,
                                    av,
                                    &art::avatar(p.avatar_hash.as_deref()),
                                    egui::CornerRadius::same(4),
                                ) {
                                    w::skeleton(ui, t, av, egui::CornerRadius::same(4));
                                }
                                let color = status_color(t, p);
                                ui.painter().circle_filled(
                                    av.right_bottom() - vec2(1.0, 1.0),
                                    4.5,
                                    color,
                                );
                                let unread =
                                    app.state.unread.get(&p.steam_id).copied().unwrap_or(0);
                                let text_right = if unread > 0 {
                                    r.right() - 26.0
                                } else {
                                    r.right() - 6.0
                                };
                                let text_rect = Rect::from_min_max(
                                    egui::pos2(av.right() + 10.0, r.top() + 3.0),
                                    egui::pos2(text_right, r.bottom() - 3.0),
                                );
                                let mut child = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(text_rect)
                                        .layout(Layout::top_down(Align::Min)),
                                );
                                child.spacing_mut().item_spacing.y = 0.0;
                                child.add(
                                    egui::Label::new(w::text_semibold(
                                        p.display_name(),
                                        13.0,
                                        if p.in_game() { t.in_game } else { t.text },
                                    ))
                                    .truncate(),
                                );
                                let status = status_text(&app.state, p);
                                child.add(
                                    egui::Label::new(w::text(&status, 11.5, color)).truncate(),
                                );
                                if unread > 0 {
                                    let c = egui::pos2(r.right() - 12.0, r.center().y);
                                    ui.painter().circle_filled(c, 8.0, t.accent);
                                    ui.painter().text(
                                        c,
                                        Align2::CENTER_CENTER,
                                        unread.to_string(),
                                        w::font_bold(10.0),
                                        egui::Color32::WHITE,
                                    );
                                }
                                if resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(t!("Send a message"))
                                    .clicked()
                                {
                                    // Chat in the undocked window, like Steam.
                                    app.friends_window.open = true;
                                    app.friends_window.chat = Some(
                                        crate::builtin::group_chat::ChatTarget::Friend(p.steam_id),
                                    );
                                    app.client.send(Command::LoadHistory { friend: p.steam_id });
                                    actions.push(Action::MarkRead(p.steam_id));
                                }
                            }
                            if !groups.is_empty() {
                                if !online.is_empty() {
                                    ui.add_space(6.0);
                                }
                                ui.label(w::text_semibold(t!("Group chats"), 11.5, t.text_dim));
                                ui.add_space(2.0);
                                for (gid, name, avatar_url, unread, default_ch, count) in groups {
                                    let (r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 40.0),
                                        Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            r,
                                            t.corner_small(),
                                            t.surface_hover,
                                        );
                                    }
                                    let av = Rect::from_min_size(
                                        r.min + vec2(4.0, 4.0),
                                        vec2(32.0, 32.0),
                                    );
                                    let radius = egui::CornerRadius::same(7);
                                    if !avatar_url
                                        .as_deref()
                                        .is_some_and(|u| w::paint_cover(ui, av, u, radius))
                                    {
                                        ui.painter().rect_filled(
                                            av,
                                            radius,
                                            w::mix(t.raised, t.accent, 0.25),
                                        );
                                        let init: String = name
                                            .chars()
                                            .filter(|c| c.is_alphanumeric())
                                            .take(2)
                                            .collect();
                                        ui.painter().text(
                                            av.center(),
                                            Align2::CENTER_CENTER,
                                            init.to_uppercase(),
                                            w::font_bold(12.0),
                                            t.text,
                                        );
                                    }
                                    let text_right = if unread > 0 {
                                        r.right() - 26.0
                                    } else {
                                        r.right() - 6.0
                                    };
                                    let text_rect = Rect::from_min_max(
                                        egui::pos2(av.right() + 10.0, r.top() + 3.0),
                                        egui::pos2(text_right, r.bottom() - 3.0),
                                    );
                                    let mut child = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(text_rect)
                                            .layout(Layout::top_down(Align::Min)),
                                    );
                                    child.spacing_mut().item_spacing.y = 0.0;
                                    child.add(
                                        egui::Label::new(w::text_semibold(&name, 13.0, t.text))
                                            .truncate(),
                                    );
                                    child.add(
                                        egui::Label::new(w::text(
                                            t!("{n} members", n = count),
                                            11.5,
                                            t.text_dim,
                                        ))
                                        .truncate(),
                                    );
                                    if unread > 0 {
                                        let c = egui::pos2(r.right() - 12.0, r.center().y);
                                        ui.painter().circle_filled(c, 8.0, t.accent);
                                        ui.painter().text(
                                            c,
                                            Align2::CENTER_CENTER,
                                            unread.min(99).to_string(),
                                            w::font_bold(10.0),
                                            egui::Color32::WHITE,
                                        );
                                    }
                                    if resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(t!("Open group chat"))
                                        .clicked()
                                    {
                                        app.friends_window.open = true;
                                        app.friends_window.chat = Some(
                                            crate::builtin::group_chat::ChatTarget::Group(gid),
                                        );
                                        app.friends_window.group_ui.chat_id = default_ch;
                                        if let Some(cid) = default_ch {
                                            app.client.send(Command::LoadGroupHistory {
                                                group_id: gid,
                                                chat_id: cid,
                                                before: None,
                                            });
                                            actions.push(Action::MarkGroupRead {
                                                group_id: gid,
                                                chat_id: cid,
                                            });
                                        }
                                    }
                                }
                            }
                        });
                    ui.separator();
                    if ui
                        .add(
                            egui::Button::new(w::text_medium(
                                format!("{}   {}", icons::USERS, t!("All friends")),
                                13.0,
                                t.accent_text(),
                            ))
                            .frame(false),
                        )
                        .clicked()
                    {
                        actions.push(Action::Navigate {
                            page: "community".into(),
                            arg: None,
                        });
                    }
                });
        });
    ui.data_mut(|d| d.insert_temp(id.with("rect"), area.response.rect));
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(150));
}

/// Icon and plain-language text for a notification. Covers every type
/// Steam defines (ESteamNotificationType).
pub fn notification_text(state: &client::State, n: &model::Notification) -> (&'static str, String) {
    let who = || {
        n.from
            .map(|id| state.persona(id).name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| t!("Someone").to_string())
    };
    let game_of = |id: Option<model::AppId>| {
        id.filter(|a| *a != 0 && *a != 753)
            .and_then(|a| state.app_name(a).map(String::from))
            .or_else(|| n.text.clone())
    };
    let game = |id: Option<model::AppId>| game_of(id).unwrap_or_else(|| t!("a game").to_string());
    let s = |x: &str| x.to_string();
    let (icon, text) = match n.kind {
        1 => (icons::BELL, t!("Test notification").to_string()),
        2 => match game_of(n.app_id) {
            Some(g) if n.from.is_some() => (
                icons::GIFT,
                t!("{name} sent you {game} as a gift", name = who(), game = g),
            ),
            Some(g) => (icons::GIFT, t!("You received {game} as a gift", game = g)),
            None if n.from.is_some() => (icons::GIFT, t!("{name} sent you a gift", name = who())),
            None => (icons::GIFT, s(t!("You received a gift"))),
        },
        3 if n.from == Some(state.steam_id) || n.from.is_none() => {
            (icons::CHAT, s(t!("New comment on your profile")))
        }
        3 => (
            icons::CHAT,
            t!("{name} replied in a discussion you follow", name = who()),
        ),
        4 if n.app_id == Some(753) && n.source_app.is_some_and(|a| a != 0) => (
            icons::BACKPACK,
            t!("New item from {game}", game = game(n.source_app)),
        ),
        4 if n.app_id == Some(753) => (icons::BACKPACK, s(t!("New item in your Steam inventory"))),
        4 => (
            icons::BACKPACK,
            t!("New item in your {game} inventory", game = game(n.app_id)),
        ),
        5 => (
            icons::USER_PLUS,
            t!("{name} sent you a friend request", name = who()),
        ),
        6 => (icons::TAG, s(t!("A big Steam sale has started"))),
        7 => (
            icons::DOWNLOAD,
            t!("{game} is ready to preload", game = game(n.app_id)),
        ),
        8 => (
            icons::HEART,
            t!(
                "{game} from your wishlist is on sale",
                game = game(n.app_id)
            ),
        ),
        9 => (
            icons::SWAP,
            t!("{name} sent you a trade offer", name = who()),
        ),
        10 => (
            icons::BELL,
            n.text
                .clone()
                .unwrap_or_else(|| s(t!("New Steam notification"))),
        ),
        11 => (icons::INFO, s(t!("Steam Support replied to your request"))),
        12 => (
            icons::CONTROLLER,
            t!("It's your turn in {game}", game = game(n.app_id)),
        ),
        13 => (icons::CHATS, t!("New message from {name}", name = who())),
        14 => (
            icons::SHIELD,
            s(t!("You have a message from Steam moderators")),
        ),
        15 => (
            icons::USERS_THREE,
            t!("{name} asked to use a feature", name = who()),
        ),
        16 => (
            icons::USERS_THREE,
            t!("{name} invited you to their Steam Family", name = who()),
        ),
        17 => (
            icons::CART,
            t!(
                "{name} asked you to buy {game}",
                name = who(),
                game = game(n.app_id)
            ),
        ),
        18 => (
            icons::CLOCK,
            t!("{name} asked for more playtime", name = who()),
        ),
        19 => (
            icons::CART,
            t!(
                "Your request to buy {game} was answered",
                game = game(n.app_id)
            ),
        ),
        20 => (
            icons::USERS_THREE,
            s(t!("Your feature request was answered")),
        ),
        21 => (icons::CLOCK, s(t!("Your playtime request was answered"))),
        22 => (
            icons::BOOKS,
            t!("{game} was added to your library", game = game(n.app_id)),
        ),
        23 => (icons::SEND, s(t!("Sent to your phone"))),
        24 => (
            icons::CAMERA,
            t!("Your {game} clip is ready", game = game(n.app_id)),
        ),
        25 => (
            icons::KEY,
            s(t!(
                "Someone is signing in to your account. Check the Steam Mobile app."
            )),
        ),
        26 => (
            icons::SHIELD,
            s(t!(
                "Something is waiting for you to confirm in the Steam Mobile app"
            )),
        ),
        27 => (
            icons::CALENDAR,
            t!("{game} has a new event", game = game(n.app_id)),
        ),
        28 => (
            icons::CONTROLLER,
            t!(
                "You're invited to the {game} playtest",
                game = game(n.app_id)
            ),
        ),
        29 => (icons::WARNING, s(t!("A trade was reversed"))),
        30 => (
            icons::SHIELD,
            s(t!("Steam took action on content you reported")),
        ),
        _ => (
            icons::BELL,
            n.text
                .clone()
                .unwrap_or_else(|| s(t!("New Steam notification"))),
        ),
    };
    // "{game} ..." can open with the lowercase fallback "a game".
    let mut chars = text.chars();
    let text = chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or(text);
    (icon, text)
}

#[derive(Debug)]
enum NotificationTarget {
    Action(Action),
    Web(String),
    None,
}

fn notification_steam_url(n: &model::Notification) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&n.data).ok()?;
    let url = v.get("url").and_then(|u| u.as_str()).map(str::trim)?;
    if url.starts_with("https://steamcommunity.com/") {
        Some(url.to_string())
    } else {
        None
    }
}

fn notification_target(state: &client::State, n: &model::Notification) -> NotificationTarget {
    let nav = |page: &str, arg: Option<String>| {
        NotificationTarget::Action(Action::Navigate {
            page: page.into(),
            arg,
        })
    };
    let web = |url: String| NotificationTarget::Web(url);
    let me = state.steam_id;
    let app = n.app_id.filter(|a| *a != 0 && *a != 753);
    match n.kind {
        2 => {
            if me != 0 {
                web(format!(
                    "https://steamcommunity.com/profiles/{me}/inventory/#pending_gifts"
                ))
            } else {
                NotificationTarget::None
            }
        }
        3 => {
            if let Some(url) = notification_steam_url(n)
                .filter(|u| u.contains("/discussions/") || u.contains("/app/"))
            {
                nav("thread", Some(url))
            } else if n.from.is_some_and(|id| id != me) {
                match app {
                    Some(a) => nav("discussions", Some(a.to_string())),
                    None => nav("profile", (me != 0).then(|| me.to_string())),
                }
            } else {
                nav("profile", (me != 0).then(|| me.to_string()))
            }
        }
        4 => nav(
            "inventory",
            Some(format!(
                "{me}/{}",
                n.app_id.filter(|a| *a != 0).unwrap_or(753)
            )),
        ),
        5 => match n.from {
            Some(id) if state.friends.get(&id) != Some(&model::Relationship::RequestRecipient) => {
                nav("profile", Some(id.to_string()))
            }
            _ => nav("community", Some("invites".into())),
        },
        6 => nav("store", None),
        7 | 12 | 22 | 24 => nav("library", app.map(|a| a.to_string())),
        8 => nav(
            "store",
            Some(app.map_or_else(|| "wishlist".to_string(), |a| format!("app:{a}"))),
        ),
        9 | 29 => {
            if me != 0 {
                web(format!(
                    "https://steamcommunity.com/profiles/{me}/tradeoffers/"
                ))
            } else {
                NotificationTarget::None
            }
        }
        11 => nav("support", n.ticket.as_ref().map(|t| format!("ticket:{t}"))),
        13 => match n.from {
            Some(id) => NotificationTarget::Action(Action::OpenChat(id)),
            None => nav("community", None),
        },
        15..=21 => nav("settings", Some("family".into())),
        25 | 26 => nav("settings", Some("security".into())),
        27 => match app {
            Some(a) => nav("hub", Some(format!("{a}/news"))),
            None => nav("store", None),
        },
        28 => nav("store", app.map(|a| format!("app:{a}"))),
        _ => NotificationTarget::None,
    }
}

/// Where clicking a notification takes you.
pub(crate) fn open_notification(
    state: &client::State,
    n: &model::Notification,
    actions: &mut Vec<Action>,
) {
    match notification_target(state, n) {
        NotificationTarget::Action(a) => actions.push(a),
        NotificationTarget::Web(url) => {
            crate::links::open_http(&url);
        }
        NotificationTarget::None => {}
    }
}

/// The picture for a notification: which game it's about or who sent it,
/// with the kind of notification as a small badge, like Steam's.
fn notification_picture(
    ui: &Ui,
    t: &Theme,
    state: &client::State,
    n: &model::Notification,
    icon: &str,
    rect: Rect,
) {
    notification_picture_scaled(ui, t, state, n, icon, rect, 1.0);
}

pub(crate) fn notification_picture_scaled(
    ui: &Ui,
    t: &Theme,
    state: &client::State,
    n: &model::Notification,
    icon: &str,
    rect: Rect,
    s: f32,
) {
    let adwaita = t.widget_style == ui::WidgetStyle::Adwaita;
    let radius = egui::CornerRadius::same((6.0 * s).round().clamp(4.0, 255.0) as u8);
    let game = match n.kind {
        4 if n.app_id == Some(753) => n.source_app,
        _ => n.app_id,
    }
    .filter(|a| *a != 0 && *a != 753);
    let person = n.from.filter(|id| *id != state.steam_id);
    // People first where the person is the point; the game otherwise.
    let person_first = matches!(n.kind, 3 | 5 | 9 | 13 | 15 | 16 | 18);
    let draw_person = |id: u64| {
        w::paint_cover(
            ui,
            rect,
            &art::avatar(state.persona(id).avatar_hash.as_deref()),
            radius,
        )
    };
    // Portrait library art crops well to a square; fall back to the header.
    let draw_game = |app: model::AppId| {
        w::paint_cover(ui, rect, &art::capsule(app), radius)
            || w::paint_cover(ui, rect, &art::header(app), radius)
    };
    let drawn = match (person, game) {
        (Some(p), _) if person_first => draw_person(p),
        (_, Some(g)) => draw_game(g),
        (Some(p), None) => draw_person(p),
        (None, None) => false,
    };
    let p = ui.painter();
    if !drawn {
        let (ph_radius, ph_fill) = if adwaita {
            let r = egui::CornerRadius::same((rect.width() * 0.5).round().clamp(4.0, 255.0) as u8);
            let f = if t.dark {
                egui::Color32::from_white_alpha(18)
            } else {
                egui::Color32::from_black_alpha(14)
            };
            (r, f)
        } else {
            (radius, t.raised)
        };
        p.rect_filled(rect, ph_radius, ph_fill);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            icon,
            w::font(20.0 * s),
            if n.read { t.text_dim } else { t.accent_text() },
        );
        return;
    }
    // Kind badge in the corner.
    let c = rect.right_bottom() - vec2(3.0 * s, 3.0 * s);
    p.circle_filled(c, 10.5 * s, if adwaita { t.raised } else { t.chrome });
    p.circle_filled(c, 8.8 * s, if n.read { t.surface_hover } else { t.accent });
    p.text(
        c,
        Align2::CENTER_CENTER,
        icon,
        w::font(10.5 * s),
        if n.read { t.text_dim } else { t.on_accent },
    );
}

/// The bell: Steam notifications with an unread badge.
fn notifications_button(app: &SteamApp, ui: &mut Ui, t: &Theme, actions: &mut Vec<Action>) {
    let Some(data) = &app.state.notifications else {
        return;
    };
    let waiting = data.pending_gifts + data.pending_friends + data.confirmations;
    let badge = (data.unread + waiting) as usize;
    let r = w::icon_button_sized(ui, t, icons::BELL, t!("Notifications"), false, badge, CTRL);
    notifications_popup(app, &r, t, data, actions);
}

pub(crate) fn notifications_popup(
    app: &SteamApp,
    r: &egui::Response,
    t: &Theme,
    data: &model::Notifications,
    actions: &mut Vec<Action>,
) {
    let adwaita = t.widget_style == ui::WidgetStyle::Adwaita;
    let open_id = r.id.with("notifications-open");
    let was_open = r.ctx.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let mut popup = egui::Popup::from_toggle_button_response(r)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(380.0);
    if adwaita {
        let stroke = Stroke::new(
            1.0,
            if t.dark {
                egui::Color32::from_white_alpha(18)
            } else {
                egui::Color32::from_black_alpha(20)
            },
        );
        popup = popup.gap(6.0).frame(
            egui::Frame::new()
                .fill(t.raised)
                .corner_radius(t.corner())
                .inner_margin(Margin::same(12))
                .stroke(stroke)
                .shadow(r.ctx.global_style().visuals.popup_shadow),
        );
    }
    let is_open = popup
        .show(|ui| {
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.label(w::text_semibold(
                        t!("Notifications"),
                        if adwaita { 15.0 } else { 16.0 },
                        t.text,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if data.unread > 0 {
                            let mark_all = if adwaita {
                                w::button(
                                    ui,
                                    t,
                                    None,
                                    t!("Mark all as read"),
                                    w::Kind::Ghost,
                                    w::Size::Sm,
                                )
                                .clicked()
                            } else {
                                ui.link(w::text(t!("Mark all as read"), 12.5, t.accent_text()))
                                    .clicked()
                            };
                            if mark_all {
                                app.client
                                    .send(Command::MarkNotificationsRead { ids: vec![] });
                            }
                        }
                    });
                });
                // Things waiting for you, like the summary rows in Steam's bell.
                let mut summary = Vec::new();
                if data.pending_gifts > 0 {
                    summary.push((
                        icons::GIFT,
                        t!("{n} gifts waiting for you", n = data.pending_gifts),
                        2,
                    ));
                }
                if data.pending_friends > 0 {
                    summary.push((
                        icons::USER_PLUS,
                        t!("{n} friend requests", n = data.pending_friends),
                        5,
                    ));
                }
                if data.confirmations > 0 {
                    summary.push((
                        icons::SHIELD,
                        t!(
                            "{n} confirmations waiting in the Steam Mobile app",
                            n = data.confirmations
                        ),
                        26,
                    ));
                }
                for (icon, text, kind) in summary {
                    if w::menu_item_tinted(ui, t, icon, &text, Some(t.accent_text())).clicked() {
                        let row = model::Notification {
                            kind,
                            ..Default::default()
                        };
                        open_notification(&app.state, &row, actions);
                    }
                }
                w::menu_separator(ui, t);
                if data.items.is_empty() {
                    ui.label(w::text(t!("You're all caught up."), 13.0, t.text_faint));
                    return;
                }
                egui::ScrollArea::vertical()
                    .max_height(440.0)
                    .show(ui, |ui| {
                        w::menu_spacing(ui);
                        for n in data.items.iter().take(40) {
                            let (icon, text) = notification_text(&app.state, n);
                            // Up to two lines of text, then the time.
                            let mut job = egui::text::LayoutJob::simple(
                                text.clone(),
                                w::font_medium(13.0),
                                if n.read { t.text_dim } else { t.text },
                                ui.available_width() - 86.0,
                            );
                            job.wrap.max_rows = 2;
                            job.wrap.overflow_character = Some('…');
                            let galley = ui.painter().layout_job(job);
                            let h = (galley.size().y + 34.0).max(58.0);
                            let (rect, resp) = ui
                                .allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(rect, t.corner_small(), t.surface_hover);
                            }
                            let color = if n.read { t.text_dim } else { t.text };
                            notification_picture(
                                ui,
                                t,
                                &app.state,
                                n,
                                icon,
                                Rect::from_min_size(rect.min + vec2(6.0, 7.0), vec2(44.0, 44.0)),
                            );
                            let p = ui.painter();
                            let text_h = galley.size().y;
                            p.galley(
                                egui::pos2(rect.left() + 60.0, rect.top() + 9.0),
                                galley,
                                color,
                            );
                            p.text(
                                egui::pos2(rect.left() + 60.0, rect.top() + 14.0 + text_h),
                                Align2::LEFT_TOP,
                                ui::ago(n.time),
                                w::font(11.5),
                                t.text_faint,
                            );
                            if !n.read {
                                p.circle_filled(
                                    egui::pos2(rect.right() - 12.0, rect.center().y),
                                    4.0,
                                    t.accent_text(),
                                );
                            }
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(&text)
                                .clicked()
                            {
                                if !n.read {
                                    app.client
                                        .send(Command::MarkNotificationsRead { ids: vec![n.id] });
                                }
                                open_notification(&app.state, n, actions);
                                egui::Popup::close_all(ui.ctx());
                            }
                        }
                    });
            });
        })
        .is_some();
    if is_open && !was_open && data.unread > 0 {
        app.client
            .send(Command::MarkNotificationsRead { ids: vec![] });
    }
    r.ctx.data_mut(|d| d.insert_temp(open_id, is_open));
}

/// Wallet balance in the top bar; obscured until hovered, click for pending funds and wallet actions.
pub(crate) fn wallet_button(
    ui: &mut Ui,
    t: &Theme,
    balance: i64,
    currency: i32,
    pending: i64,
    actions: &mut Vec<Action>,
) {
    let mut label = model::format_money(balance, currency);
    if pending > 0 {
        label = format!("{label}  ·  +{}", model::format_money(pending, currency));
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label, w::font_medium(13.0), t.text);
    let height = if t.widget_style == ui::WidgetStyle::Adwaita {
        28.0
    } else {
        CTRL
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, height), Sense::click());
    let menu_open = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(resp.id))
        .unwrap_or(false);
    let revealed = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered() || menu_open, 0.14);
    let (fill, radius) = if t.widget_style == ui::WidgetStyle::Adwaita {
        (
            w::mix(
                t.text.gamma_multiply(0.08),
                t.text.gamma_multiply(0.14),
                revealed,
            ),
            egui::CornerRadius::same(6),
        )
    } else {
        (
            w::mix(t.raised, t.surface_hover, revealed),
            t.corner_small(),
        )
    };
    ui.painter().rect_filled(rect, radius, fill);
    if revealed > 0.01 {
        let pos = egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y * 0.5);
        ui.painter()
            .galley(pos, galley, t.text.gamma_multiply(revealed));
    }
    if revealed < 0.99 {
        let alpha = 1.0 - revealed;
        let mask = rect.shrink2(vec2(6.0, 5.0));
        ui.painter().rect_filled(
            mask,
            egui::CornerRadius::same(4),
            t.text.gamma_multiply(0.10 * alpha),
        );
        ui.painter().rect_filled(
            mask.shrink(2.0),
            egui::CornerRadius::same(3),
            t.text.gamma_multiply(0.12 * alpha),
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            icons::EYE_SLASH,
            w::font(12.0),
            t.text_faint.gamma_multiply(alpha),
        );
    }
    let r = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t!("Steam Wallet"));
    let shown = egui::Popup::menu(&r).show(|ui| {
        ui.set_width(300.0);
        // Menus justify their text; the notes read better left-aligned.
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
        ui.label(w::caption_text(t, t!("Steam Wallet")));
        ui.label(w::text_bold(model::format_money(balance, currency), 24.0, t.text));
        ui.label(w::text(t!("Available to spend"), 12.5, t.text_dim));
        if pending > 0 {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(w::text(icons::CLOCK, 14.0, t.away));
                ui.label(w::text_semibold(t!("Pending: {amount}", amount = model::format_money(pending, currency)), 13.5, t.away));
            });
            ui.add(egui::Label::new(w::text(t!("Money from recent Market sales or refunds that Steam hasn't released yet. It's added to your balance automatically."), 12.0, t.text_dim)).wrap());
        }
        ui.add_space(6.0);
        ui.add(egui::Label::new(w::text(t!("Wallet funds can be spent in the Store and on the Community Market. They can't be withdrawn."), 12.0, t.text_faint)).wrap());
        });
        ui.separator();
        let item = |ui: &mut Ui, icon: &str, label: &str| w::menu_item(ui, t, icon, label).clicked();
        if item(ui, icons::PLUS, t!("Add funds…")) {
            crate::links::open_http("https://store.steampowered.com/steamaccount/addfunds");
        }
        if item(ui, icons::TAG, t!("Redeem a Steam Wallet code…")) {
            crate::links::open_http("https://store.steampowered.com/account/redeemwalletcode");
        }
        if item(ui, icons::STOREFRONT, t!("My market listings")) {
            actions.push(Action::Navigate { page: "inventory".into(), arg: Some("listings".into()) });
        }
        if item(ui, icons::SCROLL, t!("Purchase history")) {
            actions.push(Action::Navigate { page: "settings".into(), arg: Some("history".into()) });
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(r.id, shown.is_some()));
}

/// The logo is a menu, like Steam's "Steam" menu.
fn app_menu(app: &mut SteamApp, ui: &mut Ui, t: &Theme, actions: &mut Vec<Action>) {
    let galley = ui
        .painter()
        .layout_no_wrap(i18n::BRAND.into(), w::font_bold(15.0), t.text);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(24.0 + 8.0 + galley.size().x + 28.0, CTRL),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    ui.painter().rect_filled(
        rect,
        t.corner_small(),
        w::mix(egui::Color32::TRANSPARENT, t.surface_hover, hover),
    );
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        rect.min + vec2(6.0, (CTRL - 24.0) / 2.0),
        vec2(24.0, 24.0),
    )));
    w::logo(&mut c, t, 24.0);
    ui.painter().galley(
        egui::pos2(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0),
        galley,
        t.text,
    );
    ui.painter().text(
        rect.right_center() - vec2(10.0, 0.0),
        Align2::CENTER_CENTER,
        icons::CARET_DOWN,
        w::font(12.0),
        t.text_faint,
    );
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    egui::Popup::menu(&resp).width(320.0).show(|ui| {
        let item =
            |ui: &mut Ui, icon: &str, label: &str| w::menu_item(ui, t, icon, label).clicked();
        let view = w::submenu_item(ui, t, icons::EYE, t!("View"));
        egui::containers::menu::SubMenu::new().show(ui, &view, |ui| {
            ui.set_min_width(230.0);
            w::menu_spacing(ui);
            let sub_item = |ui: &mut Ui, icon: &str, label: &str| {
                let clicked = w::menu_item(ui, t, icon, label).clicked();
                if clicked {
                    ui.close();
                }
                clicked
            };
            if sub_item(ui, icons::BOOKS, t!("Library")) {
                actions.push(Action::Navigate {
                    page: "library".into(),
                    arg: None,
                });
            }
            if sub_item(ui, icons::EYE_SLASH, t!("Hidden Games")) {
                actions.push(Action::Navigate {
                    page: "library".into(),
                    arg: Some("hidden".into()),
                });
            }
            if sub_item(ui, icons::SPEAKER_HIGH, t!("Soundtracks")) {
                actions.push(Action::Navigate {
                    page: "library".into(),
                    arg: Some("soundtracks".into()),
                });
            }
            if sub_item(ui, icons::DOWNLOAD, t!("Downloads")) {
                actions.push(Action::Navigate {
                    page: "downloads".into(),
                    arg: None,
                });
            }
            w::menu_separator(ui, t);
            let (mode_icon, mode_label) = if app.prefs.small_mode {
                (icons::GRID, t!("Large Mode"))
            } else {
                (icons::LIST, t!("Small Mode"))
            };
            if sub_item(ui, mode_icon, mode_label) {
                actions.push(Action::ToggleSmallMode);
            }
            if sub_item(ui, icons::MONITOR, t!("Big Picture Mode")) {
                actions.push(Action::EnterBigPicture);
            }
            w::menu_separator(ui, t);
            if sub_item(ui, icons::USERS, t!("Friends List")) {
                app.friends_window.open = true;
            }
            if sub_item(ui, icons::CLOCK, t!("Players")) {
                actions.push(Action::Navigate {
                    page: "community".into(),
                    arg: Some("players".into()),
                });
            }
            if sub_item(ui, icons::GLOBE, t!("Game Servers")) {
                actions.push(Action::Navigate {
                    page: "servers".into(),
                    arg: None,
                });
            }
            if sub_item(ui, icons::CAMERA, t!("Screenshots")) {
                actions.push(Action::Navigate {
                    page: "screenshots".into(),
                    arg: None,
                });
            }
            if sub_item(ui, icons::BACKPACK, t!("Inventory")) {
                actions.push(Action::Navigate {
                    page: "inventory".into(),
                    arg: None,
                });
            }
            if sub_item(ui, icons::NOTE, t!("Update News")) {
                actions.push(Action::Navigate {
                    page: "library".into(),
                    arg: Some("news".into()),
                });
            }
            w::menu_separator(ui, t);
            if sub_item(ui, icons::GEAR, t!("Settings")) {
                actions.push(Action::Navigate {
                    page: "settings".into(),
                    arg: None,
                });
            }
        });
        ui.separator();
        if item(ui, icons::GEAR, t!("Settings")) {
            actions.push(Action::Navigate {
                page: "settings".into(),
                arg: None,
            });
        }
        if item(ui, icons::DOWNLOAD, t!("Downloads")) {
            actions.push(Action::Navigate {
                page: "downloads".into(),
                arg: None,
            });
        }
        if item(ui, icons::MONITOR, t!("Big Picture mode")) {
            app.bigpicture.enter(ui.ctx());
        }
        if item(ui, icons::INFO, t!("Steam Support")) {
            actions.push(Action::Navigate {
                page: "support".into(),
                arg: None,
            });
        }
        ui.separator();
        if item(ui, icons::KEY, t!("Activate a product…")) {
            app.activate = Some(Default::default());
        }
        if item(ui, icons::TAG, t!("Redeem a Steam Wallet code…")) {
            crate::links::open_http("https://store.steampowered.com/account/redeemwalletcode");
        }
        if item(ui, icons::PLUGS, t!("Plugins")) {
            actions.push(Action::Navigate {
                page: "settings".into(),
                arg: Some("plugins".into()),
            });
        }
        // Like Steam's "Check for Steam Client Updates…".
        if item(ui, icons::REFRESH, t!("Check for SteamOxide updates…")) {
            crate::updater::check(ui.ctx().clone(), true);
        }
        ui.separator();
        if item(ui, icons::USERS, t!("Switch account…")) {
            app.client.send(Command::LogOut);
        }
        if item(ui, icons::POWER, t!("Exit")) {
            app.request_exit(ui.ctx());
        }
    });
}

/// "Activate a product" dialog (product keys).
pub fn activate_dialog(app: &mut SteamApp, ctx: &egui::Context) {
    let t = app.prefs.theme.clone();
    let Some(dlg) = &mut app.activate else { return };
    let mut close = false;
    ui::widgets::modal(ctx, egui::Id::unique("activate")).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(w::text(icons::KEY, 28.0, t.accent));
        ui.label(w::text_bold(
            t!("Activate a product on Steam"),
            20.0,
            t.text,
        ));
        ui.add_space(4.0);
        ui.label(w::text(
            t!("Enter a product key from a retail box, a bundle or a gift email."),
            13.5,
            t.text_dim,
        ));
        ui.add_space(10.0);
        ui.add_enabled(
            !dlg.busy,
            egui::TextEdit::singleline(&mut dlg.key)
                .hint_text("XXXXX-XXXXX-XXXXX")
                .font(w::font_semibold(18.0))
                .desired_width(f32::INFINITY)
                .margin(vec2(12.0, 10.0)),
        )
        .with_edit_menu();
        match &dlg.result {
            Some(Ok(items)) => {
                ui.label(w::text(
                    format!("{}  {}", icons::CHECK, t!("Activated!")),
                    14.0,
                    t.play,
                ));
                for i in items {
                    ui.label(w::text(format!("•  {i}"), 13.5, t.text));
                }
            }
            Some(Err(e)) => {
                ui.label(w::text(
                    format!("{}  {}", icons::WARNING, i18n::tr_dyn(e)),
                    13.5,
                    t.danger,
                ));
            }
            None => {}
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let ready = dlg.key.trim().len() >= 5 && !dlg.busy;
            if ui
                .add_enabled_ui(ready, |ui| {
                    w::button(ui, &t, None, t!("Activate"), w::Kind::Primary, w::Size::Md)
                })
                .inner
                .clicked()
            {
                dlg.busy = true;
                dlg.result = None;
                app.client.send(Command::ActivateKey {
                    key: dlg.key.trim().to_string(),
                });
            }
            if dlg.busy {
                ui.add(egui::Spinner::new().color(t.accent));
            }
            if w::button(ui, &t, None, t!("Close"), w::Kind::Secondary, w::Size::Md).clicked() {
                close = true;
            }
        });
    });
    if close {
        app.activate = None;
    }
}

fn account_menu(app: &mut SteamApp, ui: &mut Ui, t: &Theme, actions: &mut Vec<Action>) {
    let me = app.state.me().cloned().unwrap_or_default();
    let name = if app.state.persona_name.is_empty() {
        &app.state.account
    } else {
        &app.state.persona_name
    };
    let short: String = if name.chars().count() > 16 {
        name.chars().take(15).chain(std::iter::once('…')).collect()
    } else {
        name.clone()
    };
    let color = status_color(t, &me);
    // Painted as one fixed-size widget so it behaves inside right-to-left layouts.
    // NEVKO's account button: avatar and name in one filled 32 px control,
    // the name in the status color (blue online, green in game).
    let name_color = if me.in_game() {
        t.in_game
    } else if me.state == PersonaState::Offline {
        t.text
    } else {
        color
    };
    let name_g = ui
        .painter()
        .layout_no_wrap(short, w::font_medium(13.5), name_color);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(6.0 + 24.0 + 8.0 + name_g.size().x + 28.0, CTRL),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    ui.painter().rect_filled(
        rect,
        t.corner_small(),
        w::mix(t.raised, t.surface_hover, hover),
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        rect.min + vec2(6.0, (CTRL - 24.0) / 2.0),
        vec2(24.0, 24.0),
    )));
    // Square, rounded like the rest of the controls.
    w::avatar_rounded(
        &mut child,
        t,
        &art::avatar(me.avatar_hash.as_deref()),
        24.0,
        Some(color),
        t.corner_small(),
    );
    let p = ui.painter();
    p.galley(
        egui::pos2(rect.left() + 38.0, rect.center().y - name_g.size().y / 2.0),
        name_g,
        name_color,
    );
    p.text(
        rect.right_center() - vec2(12.0, 0.0),
        Align2::CENTER_CENTER,
        icons::CARET_DOWN,
        w::font(12.0),
        t.text_faint,
    );
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    account_menu_popup(app, &resp, t, &me, actions);
}

pub(crate) fn account_menu_popup(
    app: &mut SteamApp,
    resp: &egui::Response,
    t: &Theme,
    me: &Persona,
    actions: &mut Vec<Action>,
) {
    egui::Popup::menu(resp).width(250.0).show(|ui| {
        // Every row is a full-width menu row: icon column at 18 px, text at
        // 36 px, same height and hover, so nothing sits against the border.
        ui.spacing_mut().item_spacing.y = 2.0;
        crate::offline_ui::account_items(app, ui, t);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(w::caption_text(t, t!("Status")));
        });
        ui.add_space(2.0);
        for s in PersonaState::SELECTABLE {
            // A colored dot per status, like Steam's.
            let on = me.state == s;
            let (r, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
            if on || resp.hovered() {
                ui.painter().rect_filled(
                    r,
                    t.corner_small(),
                    if on {
                        w::active_fill(t)
                    } else {
                        t.surface_hover
                    },
                );
            }
            let probe = model::Persona {
                state: s,
                ..Default::default()
            };
            ui.painter().circle_filled(
                egui::pos2(r.left() + 18.0, r.center().y),
                4.5,
                status_color(t, &probe),
            );
            ui.painter().text(
                egui::pos2(r.left() + 36.0, r.center().y),
                Align2::LEFT_CENTER,
                i18n::tr_dyn(s.label()),
                w::font_medium(13.5),
                if on {
                    t.text
                } else {
                    w::mix(t.text_dim, t.text, 0.6)
                },
            );
            if on {
                ui.painter().text(
                    egui::pos2(r.right() - 14.0, r.center().y),
                    Align2::RIGHT_CENTER,
                    icons::CHECK,
                    w::font(13.0),
                    t.accent_text(),
                );
            }
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                app.set_persona_state(s);
            }
        }
        ui.separator();
        if let Some((b, c)) = app.state.wallet {
            let amount = if app.state.wallet_pending > 0 {
                format!(
                    "{} (+{})",
                    model::format_money(b, c),
                    model::format_money(app.state.wallet_pending, c)
                )
            } else {
                model::format_money(b, c)
            };
            if w::menu_item(
                ui,
                t,
                icons::COINS,
                &format!("{}: {amount}", t!("Steam Wallet")),
            )
            .clicked()
            {
                actions.push(Action::Navigate {
                    page: "settings".into(),
                    arg: Some("history".into()),
                });
            }
            ui.separator();
        }
        if w::menu_item(ui, t, icons::USER_CIRCLE, t!("View profile")).clicked() {
            actions.push(Action::Navigate {
                page: "profile".into(),
                arg: None,
            });
        }
        if w::menu_item(ui, t, icons::GEAR, t!("Settings")).clicked() {
            actions.push(Action::Navigate {
                page: "settings".into(),
                arg: None,
            });
        }
        ui.separator();
        if w::menu_item(ui, t, icons::SIGN_OUT, t!("Sign out of account")).clicked() {
            app.client.send(Command::LogOut);
        }
        if w::menu_item_tinted(ui, t, icons::POWER, t!("Exit SteamOxide"), Some(t.danger)).clicked() {
            app.request_exit(ui.ctx());
        }
    });
}

fn status_bar(app: &mut SteamApp, ui: &mut Ui, t: &Theme) {
    let bar = ui.max_rect();
    // Left: offline note and the game being played.
    ui.horizontal_centered(|ui| {
        crate::offline_ui::status_note(app, ui, t);
        if let Some(id) = app.state.playing {
            let name = app.state.app_name(id).unwrap_or("").to_string();
            ui.label(w::text(
                format!(
                    "{}  {}",
                    icons::CONTROLLER,
                    t!("Playing {game}", game = name)
                ),
                12.5,
                t.in_game,
            ));
            if cfg!(windows) {
                ui.label(w::text(
                    t!("· Shift+Tab opens the overlay"),
                    12.5,
                    t.text_faint,
                ));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = format!("{}  {}", icons::CHATS, t!("Friends & Chat"));
            let r = ui.add(
                egui::Label::new(w::text_medium(label, 12.5, t.text_dim)).sense(Sense::click()),
            );
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.friends_window.open = !app.friends_window.open;
            }
        });
    });
    downloads_control(app, ui, t, bar);
}

/// Center of the bottom bar, like Steam's "Manage downloads": the game
/// downloading and a thin progress line, nothing else. Numbers (percent,
/// queue) are in the tooltip and on the Downloads page.
pub(crate) fn downloads_control(app: &mut SteamApp, ui: &mut Ui, t: &Theme, bar: Rect) {
    let active = app
        .state
        .downloads
        .values()
        .find(|d| {
            !matches!(
                d.phase,
                model::DownloadPhase::Done | model::DownloadPhase::Failed
            )
        })
        .cloned();
    let waiting = app
        .state
        .download_queue
        .iter()
        .filter(|id| active.as_ref().is_none_or(|d| d.app_id != **id))
        .count();
    let progress = active
        .as_ref()
        .map(|d| (d.disk_done as f64 / d.disk_total.max(1) as f64).clamp(0.0, 1.0) as f32);
    let label = match &active {
        Some(d) => app.state.app_name(d.app_id).unwrap_or("").to_string(),
        None => t!("Downloads").to_string(),
    };
    let paused = active.as_ref().is_some_and(|d| d.paused);
    let galley =
        ui.painter()
            .layout_no_wrap(label, w::font_medium(12.5), egui::Color32::PLACEHOLDER);
    let width = (galley.size().x + 52.0).clamp(160.0, 340.0);
    let rect = Rect::from_center_size(bar.center(), vec2(width, 26.0));
    let resp = ui.interact(
        rect,
        ui.scope_id().with("downloads-control"),
        Sense::click(),
    );
    let hover = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
    let p = ui.painter();
    if hover > 0.0 {
        p.rect_filled(rect, t.corner_small(), t.raised.gamma_multiply(hover));
    }
    let busy = active.is_some();
    let icon_c = if busy && !paused {
        t.accent
    } else {
        t.text_dim
    };
    let text_c = if busy {
        w::mix(t.text_dim, t.text, 0.6 + 0.4 * hover)
    } else {
        w::mix(t.text_dim, t.text, hover)
    };
    // Icon and name centered together; long names are cut to fit.
    let text_w = galley.size().x.min(width - 44.0);
    let left = rect.center().x - (text_w + 22.0) / 2.0;
    let y = rect.center().y - if busy { 1.5 } else { 0.0 };
    p.text(
        egui::pos2(left + 7.0, y),
        Align2::CENTER_CENTER,
        if paused { "\u{E39E}" } else { icons::DOWNLOAD },
        w::font(13.0),
        icon_c,
    );
    let clip = Rect::from_min_max(
        egui::pos2(left + 22.0, rect.top()),
        egui::pos2(left + 22.0 + text_w, rect.bottom()),
    );
    ui.painter_at(clip).galley(
        egui::pos2(left + 22.0, y - galley.size().y / 2.0),
        galley,
        text_c,
    );
    if let Some(f) = progress {
        let track = Rect::from_min_size(
            egui::pos2(rect.left() + 10.0, rect.bottom() - 4.0),
            vec2(rect.width() - 20.0, 2.0),
        );
        p.rect_filled(track, egui::CornerRadius::same(1), t.raised);
        let fill = Rect::from_min_size(track.min, vec2(track.width() * f, track.height()));
        p.rect_filled(
            fill,
            egui::CornerRadius::same(1),
            if paused { t.text_faint } else { t.accent },
        );
    }
    let tip = match (&active, progress) {
        (Some(_), Some(f)) => {
            let pct = format!("{:.0}", f * 100.0);
            let state = if paused {
                t!("Paused at {pct}%", pct = pct)
            } else {
                t!("{pct}% downloaded", pct = pct)
            };
            if waiting > 0 {
                format!("{state} · {}", t!("+{n} queued", n = waiting))
            } else {
                state
            }
        }
        _ if waiting > 0 => t!("{n} queued", n = waiting),
        _ => t!("Nothing in the queue").to_string(),
    };
    if resp
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        app.navigate("downloads".into(), None);
    }
}

pub fn status_color(t: &Theme, p: &Persona) -> egui::Color32 {
    if p.in_game() {
        return t.in_game;
    }
    match p.state {
        PersonaState::Offline | PersonaState::Invisible => t.text_faint,
        PersonaState::Busy => t.danger,
        PersonaState::Away | PersonaState::Snooze => t.away,
        _ => t.online,
    }
}

/// Standard Steam status colors (independent of UI theme palette).
pub fn steam_status_color(p: &Persona) -> egui::Color32 {
    if p.in_game() {
        return egui::Color32::from_rgb(0x9C, 0xCC, 0x4B);
    }
    match p.state {
        PersonaState::Offline | PersonaState::Invisible => {
            egui::Color32::from_rgb(0x89, 0x89, 0x89)
        }
        PersonaState::Busy => egui::Color32::from_rgb(0xF0, 0x54, 0x4F),
        PersonaState::Away | PersonaState::Snooze => egui::Color32::from_rgb(0xF2, 0xB8, 0x4B),
        _ => egui::Color32::from_rgb(0x4F, 0xC3, 0xF7),
    }
}

/// What a friend can be invited to while you play, like Steam's friend menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Invite {
    /// The game's matchmaking lobby.
    Lobby(model::AppId, u64),
    /// The game itself, with its join string (rich presence `connect`).
    Game(model::AppId, String),
    /// Just start the game (it says nothing about how to join).
    Play(model::AppId),
}

/// The invites that make sense right now, best first, with their labels.
pub fn invite_options(state: &client::State) -> Vec<(Invite, String)> {
    let Some(app) = state.playing else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(lobby) = state.game_lobby {
        out.push((Invite::Lobby(app, lobby), t!("Invite to lobby").to_string()));
    }
    if let Some(connect) = state.game_connect.clone() {
        out.push((Invite::Game(app, connect), t!("Invite to game").to_string()));
    }
    if out.is_empty() {
        let game = state.app_name(app).unwrap_or_default().to_string();
        out.push((
            Invite::Play(app),
            t!("Invite to play {game}", game = game).to_string(),
        ));
    }
    out
}

/// Send an invite. Lobby invites are Steam's own (every client shows them).
/// The others are a `steam://run` link with the join arguments: Steam
/// strips invite markup that doesn't come from its own client, and any Steam
/// client opens the link. Ours shows it as an invite card.
pub fn send_invite(app: &mut SteamApp, to: &Persona, invite: Invite, actions: &mut Vec<Action>) {
    let friend = to.steam_id;
    let game = |id| app.state.app_name(id).unwrap_or_default().to_string();
    match invite {
        Invite::Lobby(app_id, lobby) => app.client.send(Command::InviteToLobby {
            app_id,
            lobby,
            friend,
        }),
        Invite::Game(app_id, connect) => {
            let link = model::GameInvite { app_id, connect }.link();
            let text = t!(
                "Join me in {game}! {link}",
                game = game(app_id),
                link = link
            )
            .to_string();
            app.client.send(Command::SendMessage { to: friend, text });
        }
        Invite::Play(app_id) => {
            let link = model::GameInvite {
                app_id,
                connect: String::new(),
            }
            .link();
            let text = t!(
                "Play {game} with me! {link}",
                game = game(app_id),
                link = link
            )
            .to_string();
            app.client.send(Command::SendMessage { to: friend, text });
        }
    }
    let offline = to.state == PersonaState::Offline;
    actions.push(Action::Toast(if offline {
        t!(
            "Invite sent. {name} will see it when they come online.",
            name = to.name
        )
    } else {
        t!("Invite sent to {name}", name = to.name)
    }));
}

/// Where a game opens: your library if you own it, else its store page.
pub fn game_page(state: &client::State, app: model::AppId) -> Action {
    let owned = state.apps.as_ref().is_some_and(|a| a.contains_key(&app));
    if owned {
        Action::Navigate {
            page: "library".into(),
            arg: Some(app.to_string()),
        }
    } else {
        Action::Navigate {
            page: "store".into(),
            arg: Some(format!("app:{app}")),
        }
    }
}

pub fn status_text(state: &client::State, p: &Persona) -> String {
    let game = p
        .game_app_id
        .and_then(|id| state.app_name(id).map(String::from))
        .or_else(|| p.game_name.clone());
    if p.in_game() {
        let mut line = t!(
            "Playing {game}",
            game = game.unwrap_or_else(|| t!("a game").to_string())
        );
        if let Some(rich) = &p.rich_status {
            line = format!("{line} · {rich}");
        }
        return line;
    }
    match (p.state, p.last_logoff) {
        (PersonaState::Offline, Some(t)) if t > 0 => t!("Last online {when}", when = ui::ago(t)),
        (s, _) => i18n::tr_dyn(s.label()),
    }
}

pub(crate) fn friends_drawer(
    app: &mut SteamApp,
    ui: &mut Ui,
    t: &Theme,
    actions: &mut Vec<Action>,
) {
    let list = app.state.friend_list();
    let online = list
        .iter()
        .filter(|p| p.state != PersonaState::Offline)
        .count();
    ui.horizontal(|ui| {
        ui.label(w::text_bold(t!("Friends"), 17.0, t.text));
        ui.label(w::text(t!("{n} online", n = online), 13.0, t.text_dim));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if w::icon_button(ui, t, icons::X, t!("Close"), false, 0).clicked() {
                app.prefs.friends_open = false;
            }
        });
    });
    ui.add_space(6.0);
    let width = ui.available_width() - 4.0;
    w::search(ui, t, &mut app.friend_filter, t!("Search friends"), width);
    ui.add_space(10.0);
    crate::offline_ui::friends_notice(app, ui, t);
    friend_list(app, ui, t, actions, &list, None);
}

/// Grouped friend list, shared by the drawer and the Community page.
/// Returns the friend that was clicked.
pub fn friend_list(
    app: &mut SteamApp,
    ui: &mut Ui,
    t: &Theme,
    actions: &mut Vec<Action>,
    list: &[Persona],
    selected: Option<u64>,
) -> Option<u64> {
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("friend-list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            clicked = friend_list_sections(app, ui, t, actions, list, selected, false);
        });
    clicked
}

/// Render friend groups directly (without creating an inner `ScrollArea`).
pub(crate) fn friend_list_sections(
    app: &mut SteamApp,
    ui: &mut Ui,
    t: &Theme,
    actions: &mut Vec<Action>,
    list: &[Persona],
    selected: Option<u64>,
    collapsible_offline: bool,
) -> Option<u64> {
    let filter = app.friend_filter.to_lowercase();
    let mut favorites = Vec::new();
    let mut in_game = Vec::new();
    let mut online = Vec::new();
    let mut offline = Vec::new();
    for p in list {
        if !filter.is_empty()
            && !model::contains_ignore_case(&p.name, &filter)
            && !p
                .nickname
                .as_ref()
                .is_some_and(|n| model::contains_ignore_case(n, &filter))
        {
            continue;
        }
        if app.prefs.favorite_friends.contains(&p.steam_id) {
            favorites.push(p);
            continue;
        }
        if p.state == PersonaState::Offline {
            offline.push(p);
        } else if !p.in_game() {
            online.push(p);
        }
        if p.in_game() {
            in_game.push(p);
        }
    }
    let mut clicked = None;
    let adwaita = t.widget_style == ui::WidgetStyle::Adwaita;

    if list.is_empty() {
        ui.label(w::text(t!("Loading friends…"), 13.0, t.text_faint));
    }
    for (idx, (title, group)) in [
        (t!("Favorites"), &favorites),
        (t!("In game"), &in_game),
        (t!("Online"), &online),
        (t!("Offline"), &offline),
    ]
    .into_iter()
    .enumerate()
    {
        if group.is_empty() {
            continue;
        }
        let is_offline = idx == 3;
        ui.add_space(4.0);
        let expanded = if is_offline && collapsible_offline && filter.is_empty() {
            let id = egui::Id::unique("fw-offline-expanded");
            let mut open = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            let arrow = if open {
                icons::CARET_DOWN
            } else {
                icons::CARET_RIGHT
            };
            let r = ui
                .horizontal(|ui| {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                    ui.painter().text(
                        egui::pos2(rect.left() + 2.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{title} · {}", group.len()),
                        w::font_semibold(11.5),
                        t.text_dim,
                    );
                    ui.painter().text(
                        egui::pos2(rect.right() - 6.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        arrow,
                        w::font(12.0),
                        t.text_dim,
                    );
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                })
                .inner;
            if r.clicked() {
                open = !open;
                ui.ctx().data_mut(|d| d.insert_temp(id, open));
            }
            open
        } else {
            w::caption(ui, t, &format!("{title} · {}", group.len()));
            true
        };
        if !expanded {
            ui.add_space(4.0);
            continue;
        }
        ui.add_space(if adwaita { 4.0 } else { 2.0 });
        let mut draw_group = |ui: &mut Ui| {
            let count = group.len();
            for (i, p) in group.iter().enumerate() {
                if friend_row(app, ui, t, p, actions, selected == Some(p.steam_id)) {
                    clicked = Some(p.steam_id);
                }
                if adwaita && i + 1 < count {
                    let y = ui.min_rect().bottom();
                    ui.painter().hline(
                        ui.max_rect().left() + 52.0..=ui.max_rect().right() - 8.0,
                        y,
                        Stroke::new(1.0, t.border),
                    );
                }
            }
        };
        if adwaita {
            egui::Frame::new()
                .fill(t.surface)
                .stroke(Stroke::new(1.0, t.border))
                .corner_radius(t.corner())
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    draw_group(ui);
                });
        } else {
            draw_group(ui);
        }
        ui.add_space(8.0);
    }
    if let Some(id) = clicked {
        if selected.is_none() {
            actions.push(Action::OpenChat(id));
        }
    }
    clicked
}

fn friend_row(
    app: &mut SteamApp,
    ui: &mut Ui,
    t: &Theme,
    p: &Persona,
    actions: &mut Vec<Action>,
    selected: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    if !ui.is_rect_visible(rect) && !resp.context_menu_opened() {
        return false;
    }
    let offline = p.state == PersonaState::Offline;
    let color = status_color(t, p);
    let name = p.display_name();
    let status = if app.state.is_typing(p.steam_id) {
        t!("typing…").to_string()
    } else {
        status_text(&app.state, p)
    };
    let unread = app.state.unread.get(&p.steam_id).copied().unwrap_or(0);

    // The whole row lights up wherever the pointer is in it (also over the
    // game link inside it), and clearly enough to see on the dark list.
    let pointer_in = ui.rect_contains_pointer(rect) || resp.context_menu_opened();
    let hover = ui.ctx().animate_bool_with_time(resp.id, pointer_in, 0.1);
    if selected {
        ui.painter()
            .rect_filled(rect, t.corner_small(), t.accent.gamma_multiply(0.18));
    } else if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            t.corner_small(),
            w::mix(egui::Color32::TRANSPARENT, t.surface_hover, hover),
        );
    }
    // Leave room on the right for the unread badge, so text never runs under it.
    let inner = rect.shrink2(vec2(6.0, 6.0));
    let inner = if unread > 0 {
        Rect::from_min_max(inner.min, egui::pos2(inner.right() - 26.0, inner.bottom()))
    } else {
        inner
    };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    w::avatar(
        &mut child,
        t,
        &art::avatar(p.avatar_hash.as_deref()),
        36.0,
        Some(color),
    );
    child.add_space(4.0);
    child.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add_space(1.0);
        let nc = if offline {
            t.text_faint
        } else if p.in_game() {
            t.in_game
        } else {
            t.text
        };
        ui.add(egui::Label::new(w::text_medium(&name, 14.0, nc)).truncate());
        // The game is a link to its page.
        let r = ui.add(
            egui::Label::new(w::text(
                &status,
                12.0,
                if offline {
                    t.text_faint
                } else if p.in_game() {
                    t.in_game
                } else {
                    t.text_dim
                },
            ))
            .truncate()
            .sense(Sense::click()),
        );
        if let Some(target) = p.game_app_id.filter(|_| p.in_game()) {
            // The game is a link of its own: underlined while the pointer is
            // on it, so it's clear a click opens the game, not the chat.
            if r.hovered() {
                ui.painter().hline(
                    r.rect.x_range(),
                    r.rect.bottom() - 1.0,
                    Stroke::new(1.0, t.in_game),
                );
            }
            let r = r
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("Open the game's page"));
            if r.clicked() {
                actions.push(game_page(&app.state, target));
            }
        }
    });
    if unread > 0 {
        let c = rect.right_center() - vec2(16.0, 0.0);
        ui.painter().circle_filled(c, 9.0, t.accent);
        ui.painter().text(
            c,
            Align2::CENTER_CENTER,
            unread.min(99).to_string(),
            w::font_bold(10.0),
            t.on_accent,
        );
    }

    let persona = p;
    let vp = ui.ctx().viewport_id();
    resp.context_menu(|ui| {
        w::menu_spacing(ui);
        ui.label(w::text_semibold(&name, 14.0, t.text));
        if persona.nickname.is_some() && !persona.name.is_empty() {
            ui.label(w::text(&persona.name, 12.0, t.text_dim));
        }
        w::menu_separator(ui, t);
        if w::menu_item(ui, t, icons::CHAT, t!("Send a message")).clicked() {
            actions.push(Action::OpenChat(persona.steam_id));
            ui.close();
        }
        // In a game: join them, see their server, watch their broadcast, like Steam.
        if let Some(game) = persona.game_app_id.filter(|_| persona.in_game()) {
            let game_name = app
                .state
                .app_name(game)
                .map(String::from)
                .unwrap_or_else(|| t!("the game").to_string());
            w::menu_separator(ui, t);
            if let Some(args) = persona.join_args() {
                if w::menu_item(ui, t, icons::PLAY, t!("Join game"))
                    .on_hover_text(&args)
                    .clicked()
                {
                    match app.local.games.iter().find(|g| g.app_id == game) {
                        Some(g) => {
                            app.client.send(Command::Launch {
                                app_id: game,
                                install_dir: g.install_dir.clone(),
                                args: client::LaunchArgs::connect(args),
                            });
                            actions.push(Action::Toast(t!(
                                "Joining {name} in {game}…",
                                name = persona.display_name(),
                                game = game_name
                            )));
                        }
                        None => actions.push(Action::Toast(t!(
                            "Install {game} to join {name}.",
                            game = game_name,
                            name = persona.display_name()
                        ))),
                    }
                    ui.close();
                }
            }
            if let Some(addr) = persona.server.clone() {
                if w::menu_item(ui, t, icons::INFO, t!("View server info")).clicked() {
                    app.client.send(Command::QueryServer { addr: addr.clone() });
                    app.friend_dialog = Some((
                        vp,
                        FriendDialog::Server {
                            name: persona.display_name(),
                            game,
                            addr,
                        },
                    ));
                    ui.close();
                }
            }
            if persona.broadcasting
                && w::menu_item(ui, t, icons::EYE, t!("Watch game"))
                    .on_hover_text(t!("Opens their Steam broadcast"))
                    .clicked()
            {
                crate::links::open_http(&format!(
                    "https://steamcommunity.com/broadcast/watch/{}",
                    persona.steam_id
                ));
                ui.close();
            }
            if w::menu_item(ui, t, icons::CONTROLLER, t!("View game info")).clicked() {
                actions.push(game_page(&app.state, game));
                ui.close();
            }
        }
        // While you're in a game: invite them to it, its lobby or its match.
        for (invite, label) in invite_options(&app.state) {
            if w::menu_item(ui, t, icons::USER_PLUS, &label).clicked() {
                send_invite(app, persona, invite, actions);
                ui.close();
            }
        }
        w::menu_separator(ui, t);
        if w::menu_item(ui, t, icons::USER_CIRCLE, t!("View profile")).clicked() {
            actions.push(Action::Navigate {
                page: "profile".into(),
                arg: Some(persona.steam_id.to_string()),
            });
            ui.close();
        }
        if w::menu_item(ui, t, icons::BACKPACK, t!("Inventory")).clicked() {
            actions.push(Action::Navigate {
                page: "inventory".into(),
                arg: Some(persona.steam_id.to_string()),
            });
            ui.close();
        }
        let invitable_groups: Vec<_> = app
            .state
            .group_list()
            .into_iter()
            .filter(|g| {
                g.effective_permissions(model::steam_id_to_account(app.state.steam_id))
                    .can_invite
            })
            .map(|g| {
                (
                    g.id,
                    app.state.group_display_name(g),
                    g.default_text_channel_id(),
                )
            })
            .collect();
        let inv_btn = w::submenu_item(ui, t, icons::USER_PLUS, t!("Invite to group chat"));
        egui::containers::menu::SubMenu::new().show(ui, &inv_btn, |ui| {
            w::menu_spacing(ui);
            for (gid, gname, cid) in &invitable_groups {
                if w::menu_item(ui, t, icons::USERS_THREE, gname).clicked() {
                    app.client.send(Command::InviteToChatGroup {
                        group_id: *gid,
                        chat_id: *cid,
                        friend: persona.steam_id,
                    });
                    actions.push(Action::Toast(t!(
                        "Invited {name} to {group}",
                        name = persona.display_name(),
                        group = gname.clone()
                    )));
                    ui.close();
                }
            }
            if !invitable_groups.is_empty() {
                w::menu_separator(ui, t);
            }
            if w::menu_item(
                ui,
                t,
                icons::PLUS,
                &t!("New group chat with {name}", name = persona.display_name()),
            )
            .clicked()
            {
                app.client.send(Command::CreateChatGroup {
                    name: None,
                    invitees: vec![persona.steam_id],
                });
                ui.close();
            }
        });
        let manage_btn = w::submenu_item(ui, t, icons::GEAR, t!("Manage"));
        egui::containers::menu::SubMenu::new().show(ui, &manage_btn, |ui| {
            w::menu_spacing(ui);
            if w::menu_item(ui, t, icons::NOTE, t!("Add nickname…")).clicked() {
                app.friend_dialog = Some((
                    vp,
                    FriendDialog::Nickname {
                        id: persona.steam_id,
                        text: persona.nickname.clone().unwrap_or_default(),
                    },
                ));
                ui.close();
            }
            if persona.nickname.is_some()
                && w::menu_item(ui, t, icons::TRASH, t!("Remove nickname")).clicked()
            {
                app.client.send(Command::SetNickname {
                    steam_id: persona.steam_id,
                    nickname: None,
                });
                ui.close();
            }
            let is_fav = app.prefs.favorite_friends.contains(&persona.steam_id);
            if w::menu_item(
                ui,
                t,
                icons::STAR,
                if is_fav {
                    t!("Remove from Favorites")
                } else {
                    t!("Add to Favorites")
                },
            )
            .clicked()
            {
                if is_fav {
                    app.prefs
                        .favorite_friends
                        .retain(|f| *f != persona.steam_id);
                } else {
                    app.prefs.favorite_friends.push(persona.steam_id);
                }
                ui.close();
            }
            if w::menu_item(ui, t, icons::COPY, t!("Copy SteamID")).clicked() {
                ui.ctx().copy_text(persona.steam_id.to_string());
                ui.close();
            }
            w::menu_separator(ui, t);
            if w::menu_item_tinted(ui, t, icons::X, t!("Remove friend…"), Some(t.danger)).clicked()
            {
                app.friend_dialog = Some((
                    vp,
                    FriendDialog::Remove {
                        id: persona.steam_id,
                        name: persona.display_name(),
                    },
                ));
                ui.close();
            }
            if w::menu_item_tinted(
                ui,
                t,
                icons::X,
                t!("Block all communication…"),
                Some(t.danger),
            )
            .clicked()
            {
                app.friend_dialog = Some((
                    vp,
                    FriendDialog::Block {
                        id: persona.steam_id,
                        name: persona.display_name(),
                    },
                ));
                ui.close();
            }
        });
        let env = Env {
            state: &app.state,
            local: &app.local,
            theme: &app.prefs.theme,
            zoom: app.prefs.zoom,
            client: &app.client,
            actions: &mut *actions,
        };
        app.registry.friend_menu(&persona, ui, env);
    });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

pub fn toasts(app: &mut SteamApp, ctx: &egui::Context, keyboard_inset: f32) {
    let now = ctx.input(|i| i.time);
    app.toasts.retain(|t| t.until > now);
    if app.toasts.is_empty() {
        return;
    }
    let t = &app.prefs.theme;
    egui::Area::new(egui::Id::unique("toasts"))
        .anchor(
            Align2::RIGHT_BOTTOM,
            vec2(-20.0, -48.0_f32.max(keyboard_inset + 12.0)),
        )
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            for toast in app.toasts.iter().rev().take(4) {
                let card = egui::Frame::new()
                    .fill(t.raised)
                    .stroke(if t.widget_style == ui::WidgetStyle::Adwaita {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0, t.border)
                    })
                    .corner_radius(t.corner())
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(120),
                    })
                    .inner_margin(Margin {
                        left: 22,
                        right: 16,
                        top: 12,
                        bottom: 12,
                    })
                    .show(ui, |ui| {
                        ui.set_width(320.0);
                        ui.label(w::text_semibold(&toast.title, 14.0, t.text));
                        if !toast.body.is_empty() {
                            ui.add(egui::Label::new(w::text(&toast.body, 13.0, t.text_dim)).wrap());
                        }
                    });
                // Accent bar inside the card, sized to it once the text is laid out.
                let r = card.response.rect;
                let bar = Rect::from_min_max(
                    egui::pos2(r.left() + 9.0, r.top() + 10.0),
                    egui::pos2(r.left() + 12.0, r.bottom() - 10.0),
                );
                ui.painter()
                    .rect_filled(bar, egui::CornerRadius::same(2), t.accent);
                ui.add_space(8.0);
            }
        });
    ctx.request_repaint_after(std::time::Duration::from_millis(200));
}

/// Dialogs opened from a friend's menu.
#[derive(Clone)]
pub enum FriendDialog {
    Nickname {
        id: model::SteamId,
        text: String,
    },
    Server {
        name: String,
        game: model::AppId,
        addr: String,
    },
    Remove {
        id: model::SteamId,
        name: String,
    },
    Block {
        id: model::SteamId,
        name: String,
    },
}

/// Draw the open friend dialog, in the window it was opened from.
pub fn friend_dialogs(app: &mut SteamApp, ctx: &egui::Context) {
    let Some((vp, dialog)) = app.friend_dialog.clone() else {
        return;
    };
    if vp != ctx.viewport_id() {
        return;
    }
    let t = app.prefs.theme.clone();
    let mut close = false;
    let mut keep = dialog.clone();
    // Fits narrow windows too (the Friends window can be ~300 px wide).
    let width = (ctx.content_rect().width() - 64.0).clamp(220.0, 400.0);
    ui::widgets::modal(ctx, egui::Id::unique("friend-dialog")).show(ctx, |ui| {
        ui.set_width(width);
        match &mut keep {
            FriendDialog::Nickname { id, text } => {
                ui.label(w::text_bold(t!("Add a nickname"), 17.0, t.text));
                ui.label(w::text(t!("Only you see it. Steam keeps it on all your devices."), 12.5, t.text_dim));
                ui.add_space(8.0);
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY).hint_text(t!("Nickname"))).with_edit_menu();
                w::autofocus(&r, true);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let save = w::button(ui, &t, None, t!("Save"), w::Kind::Primary, w::Size::Sm).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if save {
                        let nick = text.trim().to_string();
                        app.client.send(Command::SetNickname { steam_id: *id, nickname: (!nick.is_empty()).then_some(nick) });
                        close = true;
                    }
                    if w::button(ui, &t, None, t!("Cancel"), w::Kind::Ghost, w::Size::Sm).clicked() {
                        close = true;
                    }
                });
            }
            FriendDialog::Server { name, game, addr } => {
                let game_name = app.state.app_name(*game).unwrap_or_default().to_string();
                ui.add(egui::Label::new(w::text_bold(t!("{name}'s server", name = name), 17.0, t.text)).wrap());
                ui.label(w::text(&game_name, 12.5, t.text_dim));
                ui.add_space(8.0);
                match app.state.servers.get(addr.as_str()) {
                    None => {
                        ui.label(w::text(t!("Asking the server…"), 13.0, t.text_dim));
                    }
                    Some(Err(e)) => {
                        ui.label(w::text(e, 13.0, t.text_dim));
                    }
                    Some(Ok(s)) => {
                        egui::Grid::new("server-info").num_columns(2).spacing(vec2(14.0, 6.0)).show(ui, |ui| {
                            for (k, v) in [
                                (t!("Name"), s.name.clone()),
                                (t!("Map"), s.map.clone()),
                                (t!("Players"), format!("{} / {}{}", s.players, s.max_players, if s.bots > 0 { format!(" (+{} bots)", s.bots) } else { String::new() })),
                                (t!("Ping"), format!("{} ms", s.ping_ms)),
                                (t!("Anti-cheat"), if s.vac { "VAC".to_string() } else { "—".to_string() }),
                                (t!("Password"), if s.password { t!("Yes").to_string() } else { t!("No").to_string() }),
                            ] {
                                ui.label(w::caption_text(&t, k));
                                ui.add(egui::Label::new(w::text(v, 13.0, t.text)).truncate());
                                ui.end_row();
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(w::text(addr.as_str(), 12.5, t.text_dim));
                    if ui.small_button(t!("Copy")).clicked() {
                        ui.ctx().copy_text(addr.clone());
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if let Some(g) = app.local.games.iter().find(|g| g.app_id == *game) {
                        if w::button(ui, &t, Some(icons::PLAY), t!("Join"), w::Kind::Primary, w::Size::Sm).clicked() {
                            app.client.send(Command::Launch { app_id: *game, install_dir: g.install_dir.clone(), args: client::LaunchArgs::connect(format!("+connect {addr}")) });
                            close = true;
                        }
                    }
                    if w::button(ui, &t, Some(icons::REFRESH), t!("Refresh"), w::Kind::Secondary, w::Size::Sm).clicked() {
                        app.client.send(Command::QueryServer { addr: addr.clone() });
                    }
                    if w::button(ui, &t, None, t!("Close"), w::Kind::Ghost, w::Size::Sm).clicked() {
                        close = true;
                    }
                });
            }
            FriendDialog::Remove { id, name } => {
                ui.add(egui::Label::new(w::text_bold(t!("Remove {name} from your friends?", name = name), 17.0, t.text)).wrap());
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if w::button(ui, &t, None, t!("Remove friend"), w::Kind::Danger, w::Size::Sm).clicked() {
                        app.client.send(Command::RemoveFriend { steam_id: *id });
                        close = true;
                    }
                    if w::button(ui, &t, None, t!("Cancel"), w::Kind::Ghost, w::Size::Sm).clicked() {
                        close = true;
                    }
                });
            }
            FriendDialog::Block { id, name } => {
                ui.add(egui::Label::new(w::text_bold(t!("Block all communication with {name}?", name = name), 17.0, t.text)).wrap());
                ui.add(egui::Label::new(w::text(t!("They'll be removed from your friends and can't message you or invite you."), 12.5, t.text_dim)).wrap());
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if w::button(ui, &t, None, t!("Block"), w::Kind::Danger, w::Size::Sm).clicked() {
                        app.client.send(Command::BlockFriend { steam_id: *id, block: true });
                        close = true;
                    }
                    if w::button(ui, &t, None, t!("Cancel"), w::Kind::Ghost, w::Size::Sm).clicked() {
                        close = true;
                    }
                });
            }
        }
    });
    if close {
        app.friend_dialog = None;
    } else if let Some((_, d)) = &mut app.friend_dialog {
        *d = keep;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state(me: u64) -> client::State {
        let mut s = client::State::default();
        s.steam_id = me;
        s
    }

    fn assert_nav(target: NotificationTarget, expected_page: &str, expected_arg: Option<&str>) {
        match target {
            NotificationTarget::Action(Action::Navigate { page, arg }) => {
                assert_eq!(page, expected_page);
                assert_eq!(arg.as_deref(), expected_arg);
            }
            other => {
                panic!("expected Navigate({expected_page:?}, {expected_arg:?}), got {other:?}")
            }
        }
    }

    #[test]
    fn family_notifications_route_natively_to_settings_family() {
        let state = test_state(76561197960265729);
        for kind in 15..=21 {
            let n = model::Notification {
                kind,
                ..Default::default()
            };
            assert_nav(notification_target(&state, &n), "settings", Some("family"));
            let mut actions = Vec::new();
            open_notification(&state, &n, &mut actions);
            assert_eq!(actions.len(), 1);
            match &actions[0] {
                Action::Navigate { page, arg } => {
                    assert_eq!(page, "settings");
                    assert_eq!(arg.as_deref(), Some("family"));
                }
                other => panic!("expected Navigate, got {other:?}"),
            }
        }
    }

    #[test]
    fn native_notifications_route_to_expected_pages_and_dialogs() {
        let me = 76561197960265729;
        let friend = 76561197960265828;
        let mut state = test_state(me);
        state.friends.insert(friend, model::Relationship::Friend);
        let requester = 76561197960265829;
        state
            .friends
            .insert(requester, model::Relationship::RequestRecipient);

        // Kind 3: profile comment vs discussion reply vs thread URL.
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 3,
                    from: Some(me),
                    ..Default::default()
                },
            ),
            "profile",
            Some(&me.to_string()),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 3,
                    from: Some(friend),
                    app_id: Some(570),
                    ..Default::default()
                },
            ),
            "discussions",
            Some("570"),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 3,
                    from: Some(friend),
                    data: r#"{"url":"https://steamcommunity.com/app/570/discussions/0/123/"}"#
                        .into(),
                    ..Default::default()
                },
            ),
            "thread",
            Some("https://steamcommunity.com/app/570/discussions/0/123/"),
        );

        // Kind 4: inventory item (handles None and Some(0) cleanly).
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 4,
                    app_id: Some(730),
                    ..Default::default()
                },
            ),
            "inventory",
            Some(&format!("{me}/730")),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 4,
                    app_id: Some(0),
                    ..Default::default()
                },
            ),
            "inventory",
            Some(&format!("{me}/753")),
        );

        // Kind 5: friend request summary or pending invite -> community/invites; accepted friend -> profile.
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 5,
                    ..Default::default()
                },
            ),
            "community",
            Some("invites"),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 5,
                    from: Some(requester),
                    ..Default::default()
                },
            ),
            "community",
            Some("invites"),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 5,
                    from: Some(friend),
                    ..Default::default()
                },
            ),
            "profile",
            Some(&friend.to_string()),
        );

        // Kind 6: store sale.
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 6,
                    ..Default::default()
                },
            ),
            "store",
            None,
        );

        // Kind 7, 12, 22, 24: library game page.
        for kind in [7, 12, 22, 24] {
            assert_nav(
                notification_target(
                    &state,
                    &model::Notification {
                        kind,
                        app_id: Some(1145360),
                        ..Default::default()
                    },
                ),
                "library",
                Some("1145360"),
            );
        }

        // Kind 8: wishlist sale (specific app or wishlist page).
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 8,
                    app_id: Some(1145360),
                    ..Default::default()
                },
            ),
            "store",
            Some("app:1145360"),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 8,
                    ..Default::default()
                },
            ),
            "store",
            Some("wishlist"),
        );

        // Kind 11: support ticket.
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 11,
                    ticket: Some("HTDEMO".into()),
                    ..Default::default()
                },
            ),
            "support",
            Some("ticket:HTDEMO"),
        );

        // Kind 13: chat message (specific friend opens chat; missing sender opens community).
        match notification_target(
            &state,
            &model::Notification {
                kind: 13,
                from: Some(friend),
                ..Default::default()
            },
        ) {
            NotificationTarget::Action(Action::OpenChat(id)) => assert_eq!(id, friend),
            other => panic!("expected OpenChat, got {other:?}"),
        }
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 13,
                    ..Default::default()
                },
            ),
            "community",
            None,
        );

        // Kind 25, 26: Steam Guard sign-in / mobile confirmation alerts -> settings/security.
        for kind in [25, 26] {
            assert_nav(
                notification_target(
                    &state,
                    &model::Notification {
                        kind,
                        ..Default::default()
                    },
                ),
                "settings",
                Some("security"),
            );
        }

        // Kind 27: game event -> hub news (or store when app missing).
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 27,
                    app_id: Some(570),
                    ..Default::default()
                },
            ),
            "hub",
            Some("570/news"),
        );
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 27,
                    ..Default::default()
                },
            ),
            "store",
            None,
        );

        // Kind 28: playtest invite -> store app page.
        assert_nav(
            notification_target(
                &state,
                &model::Notification {
                    kind: 28,
                    app_id: Some(1145360),
                    ..Default::default()
                },
            ),
            "store",
            Some("app:1145360"),
        );
    }

    #[test]
    fn web_fallback_and_noop_notifications() {
        let me = 76561197960265729;
        let state = test_state(me);

        match notification_target(
            &state,
            &model::Notification {
                kind: 2,
                ..Default::default()
            },
        ) {
            NotificationTarget::Web(url) => assert_eq!(
                url,
                format!("https://steamcommunity.com/profiles/{me}/inventory/#pending_gifts")
            ),
            other => panic!("expected Web, got {other:?}"),
        }
        for kind in [9, 29] {
            match notification_target(
                &state,
                &model::Notification {
                    kind,
                    ..Default::default()
                },
            ) {
                NotificationTarget::Web(url) => assert_eq!(
                    url,
                    format!("https://steamcommunity.com/profiles/{me}/tradeoffers/")
                ),
                other => panic!("expected Web, got {other:?}"),
            }
        }
        for kind in [1, 10, 14, 23, 30, 999] {
            assert!(matches!(
                notification_target(
                    &state,
                    &model::Notification {
                        kind,
                        ..Default::default()
                    }
                ),
                NotificationTarget::None
            ));
        }
    }

    #[test]
    fn hover_menu_bar_switches_tabs_smoothly_without_closing() {
        let ctx = egui::Context::default();
        let theme = Theme::adwaita(true);
        let id = egui::Id::unique("test-hover-menu-bar");
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));

        let link = |label: &str, page: &'static str| super::HoverItem::Link {
            icon: "",
            label: label.to_string(),
            page,
            arg: None,
        };
        let tab_a_items = vec![link("Alpha 1", "a"), link("Alpha 2", "a")];
        let tab_b_items = vec![
            link("Beta 1", "b"),
            link("Restore game backup from long label archive", "b"),
            super::HoverItem::Separator,
            link("Beta 3", "b"),
            link("Beta 4", "b"),
            link("Beta 5", "b"),
        ];

        let step = |time: f64, pointer: Option<egui::Pos2>| -> (HoverMenuState, Rect, Rect) {
            let mut events = Vec::new();
            if let Some(p) = pointer {
                events.push(egui::Event::PointerMoved(p));
            } else {
                events.push(egui::Event::PointerGone);
            }
            let mut tab_a_rect = Rect::NOTHING;
            let mut tab_b_rect = Rect::NOTHING;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::top("test-bar")
                        .exact_size(48.0)
                        .show(ui, |ui| {
                            ui.horizontal_centered(|ui| {
                                let mut bar = HoverMenuBar::new(id);
                                let a = ui.button("Tab A");
                                let b = ui.button("Tab B");
                                tab_a_rect = a.rect;
                                tab_b_rect = b.rect;
                                bar.add("a", &a, tab_a_items.clone());
                                bar.add("b", &b, tab_b_items.clone());
                                bar.show(ui, &theme);
                            });
                        });
                },
            );
            out.textures_delta.clear();
            let state = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
            (state, tab_a_rect, tab_b_rect)
        };

        // Initial frame discovers tab coordinates.
        let (s0, tab_a_rect, tab_b_rect) = step(0.0, None);
        assert!(!s0.is_open);

        // Hover Tab A: waits out open delay, then opens at Tab A without flying in.
        let (s1, _, _) = step(0.10, Some(tab_a_rect.center()));
        assert!(!s1.is_open);
        let (s2, _, _) = step(0.25, Some(tab_a_rect.center()));
        assert!(!s2.is_open);
        let (s3, _, _) = step(0.32, Some(tab_a_rect.center()));
        assert!(s3.is_open);
        assert_eq!(s3.active.as_deref(), Some("a"));
        let x_a = s3.anim_x.expect("x initialized");
        let w_a = s3.anim_w.expect("w initialized");
        let h_a = s3.anim_h.expect("h initialized");
        assert!((x_a - tab_a_rect.left().max(8.0)).abs() < 1.0);

        // Sweep directly onto Tab B: menu stays open immediately and morphs toward Tab B.
        let (s4, _, _) = step(0.34, Some(tab_b_rect.center()));
        assert!(s4.is_open, "menu must stay open on immediate switch");
        assert_eq!(s4.active.as_deref(), Some("b"));
        let x_mid = s4.anim_x.unwrap();
        let w_mid = s4.anim_w.unwrap();
        let h_mid = s4.anim_h.unwrap();
        assert!(
            x_mid > x_a && x_mid < tab_b_rect.left(),
            "expected mid-glide x ({x_mid}) between {x_a} and {}",
            tab_b_rect.left()
        );
        assert!(
            w_mid > w_a,
            "expected width expanding beyond {w_a} for long item, got {w_mid}"
        );
        let h_b_target = menu_content_height(&theme, &tab_b_items, 2.0);
        assert!(
            h_mid > h_a && h_mid < h_b_target,
            "expected mid-morph h ({h_mid}) between {h_a} and {h_b_target}"
        );

        // Continue holding on Tab B: settles at Tab B position, width, and height.
        let mut s_settled = s4;
        for step_i in 1..=20 {
            s_settled = step(0.34 + step_i as f64 * 0.02, Some(tab_b_rect.center())).0;
        }
        assert!(s_settled.is_open);
        assert!((s_settled.anim_x.unwrap() - tab_b_rect.left()).abs() < 0.5);
        assert!(s_settled.anim_w.unwrap() > 210.0);
        assert!((s_settled.anim_h.unwrap() - h_b_target).abs() < 0.5);

        // Leave tabs and menu: stays briefly during grace, then fades out smoothly before closing.
        let outside = egui::pos2(700.0, 500.0);
        let (s_grace, _, _) = step(0.80, Some(outside));
        assert!(s_grace.is_open);
        let (s_fading_1, _, _) = step(0.95, Some(outside));
        assert!(!s_fading_1.is_open);
        assert!(
            s_fading_1.open_t > 0.0 && s_fading_1.open_t < 1.0,
            "expected partial fade-out opacity, got {}",
            s_fading_1.open_t
        );
        let mut s_closed = s_fading_1;
        for step_i in 1..=10 {
            s_closed = step(0.95 + step_i as f64 * 0.03, Some(outside)).0;
        }
        assert!(!s_closed.is_open);
        assert!(s_closed.open_t <= 0.01);
    }

    #[test]
    fn hover_menu_bar_ignores_tabs_while_popup_is_open() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let theme = Theme::default();
        let id = egui::Id::unique("hover-popup-block");
        let items = vec![super::HoverItem::Link {
            icon: icons::HOUSE,
            label: "Home".into(),
            page: "community",
            arg: None,
        }];
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0));
        let mut tab_rect = Rect::NOTHING;

        for (time, hover_tab, open_popup) in
            [(0.0, false, true), (0.05, true, false), (0.35, true, false)]
        {
            let events = if hover_tab {
                vec![egui::Event::PointerMoved(tab_rect.center())]
            } else {
                vec![]
            };
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::Panel::top("test-bar")
                        .exact_size(48.0)
                        .show(ui, |ui| {
                            let mut bar = HoverMenuBar::new(id);
                            let tab = ui.button("Community");
                            tab_rect = tab.rect;
                            bar.add("community", &tab, items.clone());
                            bar.show(ui, &theme);
                        });
                    egui::CentralPanel::default().show(ui, |ui| {
                        let btn = ui.button("Context");
                        let popup = egui::Popup::menu(&btn);
                        if open_popup {
                            egui::Popup::open_id(ui.ctx(), popup.get_id());
                        }
                        popup.show(|ui| {
                            ui.label("Create desktop shortcut");
                        });
                    });
                },
            );
            out.textures_delta.clear();
        }
        let state: HoverMenuState = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
        assert!(
            !state.is_open,
            "hover menu must stay closed while a context popup is open"
        );
    }
}
