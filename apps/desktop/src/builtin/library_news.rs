//! Game updates feed and the in-app post reader (no browser).

use super::Library;
use egui::{Align, Align2, Color32, CornerRadius, Layout, Margin, Rect, Sense, Stroke, Ui, vec2};
use extensions::Ctx;
use i18n::t;
use model::AppId;
use std::sync::{Arc, Mutex};
use store::events::{EventKind, GameEvent};
use ui::{Theme, icons, widgets as w};

pub type EventsSlot = Arc<Mutex<Option<Arc<Vec<GameEvent>>>>>;
/// People playing a game right now, once Steam has answered.
pub type PlayersSlot = Arc<Mutex<Option<u32>>>;

/// Which post is open in the reader.
pub struct Reader {
    pub app: AppId,
    pub index: usize,
    pub doc: Option<(String, crate::builtin::hub::rich::Doc)>,
}

pub fn kind_color(t: &Theme, k: EventKind) -> Color32 {
    match k {
        EventKind::MajorUpdate => t.accent_2,
        EventKind::SmallUpdate | EventKind::Update => t.accent,
        EventKind::InGameEvent => t.in_game,
        _ => t.text_dim,
    }
}

pub fn date(unix: u64) -> String {
    ui::date(unix)
}

impl Library {
    /// A game's news (shared, not copied: the page asks every frame).
    pub(super) fn events(&mut self, id: AppId) -> Option<Arc<Vec<GameEvent>>> {
        if let Some(old) = self.recent.touch(id) {
            self.events.remove(&old);
            self.players.remove(&old);
        }
        if !self.events.contains_key(&id) {
            let slot: EventsSlot = Arc::new(Mutex::new(None));
            if let (Some(rt), Some(ctx)) = (&self.rt, &self.egui) {
                let (out, ctx) = (slot.clone(), ctx.clone());
                let api = store::StoreClient::new("us", i18n::language().steam_name());
                rt.spawn(async move {
                    let items = api.events(id, 12).await.unwrap_or_else(|e| {
                        tracing::warn!("events for {id}: {e}");
                        Vec::new()
                    });
                    *out.lock().unwrap() = Some(Arc::new(items));
                    ctx.request_repaint();
                });
            }
            self.events.insert(id, slot);
        }
        self.events[&id].lock().unwrap().clone()
    }

    /// People in the game right now (Steam's count), asked again every
    /// minute while the page is open. The last number stays meanwhile.
    pub(super) fn current_players(&mut self, id: AppId) -> Option<u32> {
        const EVERY: std::time::Duration = std::time::Duration::from_secs(60);
        let (Some(rt), Some(ctx)) = (self.rt.clone(), self.egui.clone()) else {
            return None;
        };
        if self
            .players
            .get(&id)
            .is_none_or(|(asked, _)| asked.elapsed() >= EVERY)
        {
            let slot = self
                .players
                .get(&id)
                .map(|(_, s)| s.clone())
                .unwrap_or_default();
            let (out, repaint) = (slot.clone(), ctx.clone());
            let api = store::StoreClient::new("us", i18n::language().steam_name());
            rt.spawn(async move {
                match api.current_players(id).await {
                    Ok(n) => *out.lock().unwrap() = n,
                    Err(e) => tracing::debug!("players in {id}: {e}"),
                }
                repaint.request_repaint();
            });
            self.players.insert(id, (std::time::Instant::now(), slot));
        }
        ctx.request_repaint_after(EVERY);
        *self.players[&id].1.lock().unwrap()
    }

    /// The updates feed on a game's page.
    pub(super) fn updates_feed(&mut self, ui: &mut Ui, t: &Theme, id: AppId) {
        ui.label(w::caption_text(&t, t!("UPDATES AND NEWS")));
        ui.add_space(6.0);
        let Some(events) = self.events(id) else {
            for _ in 0..3 {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::hover());
                w::skeleton(ui, t, r, t.corner());
                ui.add_space(10.0);
            }
            return;
        };
        if events.is_empty() {
            ui.label(w::text(
                t!("No news for this game yet."),
                13.5,
                t.text_faint,
            ));
            return;
        }
        for (i, e) in events.iter().enumerate() {
            ui.label(w::caption_text(&t, &date(e.time)));
            ui.add_space(4.0);
            let art_url = [e.capsule.as_deref(), e.header.as_deref()]
                .into_iter()
                .flatten()
                .find(|u| !u.is_empty() && w::image_state(ui, u) != w::ImageState::Missing);
            let card_h = if art_url.is_some() { 160.0 } else { 120.0 };
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), card_h), Sense::click());
            let hover = ui
                .ctx()
                .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
            ui.painter()
                .rect_filled(rect, t.corner(), w::mix(t.surface, t.surface_hover, hover));
            if t.widget_style != ui::WidgetStyle::Adwaita {
                ui.painter().rect_stroke(
                    rect,
                    t.corner(),
                    Stroke::new(1.0, t.border),
                    egui::StrokeKind::Inside,
                );
            }
            let text_left = if let Some(u) = art_url {
                let img = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(244.0, 136.0));
                w::image_or_skeleton(ui, t, img, u, t.corner_small());
                img.right() + 16.0
            } else {
                rect.left() + 14.0
            };
            paint_news_card_text(ui, t, rect, text_left, e);
            if resp
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.reader = Some(Reader {
                    app: id,
                    index: i,
                    doc: None,
                });
            }
            ui.add_space(14.0);
        }
    }

    /// Full-window post reader with up/down navigation, like Steam's.
    pub(super) fn reader(&mut self, ui: &mut Ui, t: &Theme, _ctx: &mut Ctx) {
        let Some((app, wanted)) = self.reader.as_ref().map(|r| (r.app, r.index)) else {
            return;
        };
        let Some(events) = self.events(app) else {
            return;
        };
        if events.is_empty() {
            self.reader = None;
            return;
        }
        let index = wanted.min(events.len() - 1);
        let e = &events[index];
        let cached_doc = if e.raw_body.is_empty() {
            None
        } else {
            let r = self.reader.as_mut().unwrap();
            if r.doc.as_ref().is_none_or(|(gid, _)| gid != &e.gid) {
                r.doc = Some((e.gid.clone(), crate::builtin::hub::rich::parse(&e.raw_body)));
            }
            r.doc.as_ref().map(|(_, d)| d)
        };
        let mut close = false;
        let mut step: i32 = 0;
        let screen = ui.ctx().content_rect();
        egui::Area::new(egui::Id::unique("news-reader"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ui.ctx(), |ui| {
                let bg = ui.allocate_rect(screen, Sense::click());
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(190),
                );
                if bg.clicked() {
                    close = true;
                }
                let width = (screen.width() - 200.0).min(900.0);
                let panel =
                    Rect::from_center_size(screen.center(), vec2(width, screen.height() - 60.0));
                ui.painter().rect_filled(panel, t.corner(), t.bg);
                if t.widget_style != ui::WidgetStyle::Adwaita {
                    ui.painter().rect_stroke(
                        panel,
                        t.corner(),
                        Stroke::new(1.0, t.border),
                        egui::StrokeKind::Inside,
                    );
                }
                let mut c = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(panel)
                        .layout(Layout::top_down(Align::Min)),
                );
                c.spacing_mut().item_spacing.y = 0.0;
                let news_url = format!(
                    "https://store.steampowered.com/news/app/{app}/view/{}",
                    e.gid
                );
                let top_r = CornerRadius {
                    nw: t.corner().nw,
                    ne: t.corner().ne,
                    sw: 0,
                    se: 0,
                };
                // Pin the rounded title header above the ScrollArea so scrolling never exposes square corners.
                egui::Frame::new()
                    .fill(t.surface)
                    .corner_radius(top_r)
                    .inner_margin(Margin::symmetric(24, 18))
                    .show(&mut c, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.horizontal(|ui| {
                            ui.label(w::text_bold(
                                i18n::tr_dyn(e.kind.label()).to_uppercase(),
                                11.5,
                                kind_color(t, e.kind),
                            ));
                            ui.label(w::caption_text(&t, t!("PUBLISHED")));
                            ui.label(w::text(date(e.time), 12.0, t.text_faint));
                        });
                        ui.add(
                            egui::Label::new(w::text_bold(&e.title, 24.0, t.accent_text())).wrap(),
                        );
                        if let Some(sub) = e.subtitle.as_deref() {
                            ui.add(egui::Label::new(w::text(sub, 15.0, t.text_dim)).wrap());
                        }
                    });
                let (sep, _) =
                    c.allocate_exact_size(vec2(c.available_width(), 1.0), Sense::hover());
                c.painter()
                    .hline(sep.x_range(), sep.center().y, Stroke::new(1.0, t.border));

                egui::ScrollArea::vertical()
                    .id_salt(("reader", app, index))
                    .auto_shrink([false, false])
                    .show(&mut c, |ui| {
                        let full_w = ui.available_width();
                        ui.spacing_mut().item_spacing.y = 0.0;
                        if let Some(h) = e.header.as_deref().filter(|u| {
                            !u.is_empty() && w::image_state(ui, u) != w::ImageState::Missing
                        }) {
                            let hgt = (full_w * 0.30).min(240.0);
                            let (r, _) = ui.allocate_exact_size(vec2(full_w, hgt), Sense::hover());
                            if !w::paint_cover(ui, r, h, CornerRadius::ZERO) {
                                w::skeleton(ui, t, r, CornerRadius::ZERO);
                            }
                        }

                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(24, 18))
                            .show(ui, |ui| {
                                let wdt = ui.available_width();
                                ui.set_max_width(wdt);
                                if let Some(doc) = cached_doc {
                                    if let Some(click) =
                                        crate::builtin::hub::rich::show_news(ui, t, doc, 14.0)
                                    {
                                        match click {
                                            crate::builtin::hub::rich::Click::Link(url) => {
                                                crate::links::open_http(&url);
                                            }
                                            crate::builtin::hub::rich::Click::Image(url) => {
                                                crate::builtin::chat_render::open_lightbox(
                                                    ui.ctx(),
                                                    url,
                                                    None,
                                                );
                                            }
                                        }
                                    }
                                } else {
                                    crate::builtin::store::blocks(ui, t, &e.body, wdt);
                                }
                            });

                        let (foot_sep, _) =
                            ui.allocate_exact_size(vec2(full_w, 1.0), Sense::hover());
                        ui.painter().hline(
                            foot_sep.x_range(),
                            foot_sep.center().y,
                            Stroke::new(1.0, t.border),
                        );
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(24, 14))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    ui.label(w::text(
                                        format!("{}  {}", icons::THUMBS_UP, e.votes_up),
                                        13.0,
                                        t.text_dim,
                                    ));
                                    ui.label(w::text(
                                        format!("{}  {}", icons::CHAT, e.comments),
                                        13.0,
                                        t.text_dim,
                                    ));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if w::button(
                                            ui,
                                            t,
                                            Some(icons::EXTERNAL),
                                            t!("Open in browser"),
                                            w::Kind::Ghost,
                                            w::Size::Sm,
                                        )
                                        .clicked()
                                        {
                                            crate::links::open_http(&news_url);
                                        }
                                        if w::button(
                                            ui,
                                            t,
                                            Some(icons::COPY),
                                            t!("Copy link"),
                                            w::Kind::Ghost,
                                            w::Size::Sm,
                                        )
                                        .clicked()
                                        {
                                            ui.ctx().copy_text(news_url.clone());
                                        }
                                    });
                                });
                            });
                    });
                // Side buttons: close, previous, next, and jump to game.
                let x = panel.right() + 16.0;
                let buttons = [
                    (icons::X, 0, 50.0),
                    (icons::CARET_DOWN, 1, 30.0),
                    (icons::CARET_DOWN, 2, 30.0),
                ];
                let mut y = panel.top();
                for (icon, kind, h) in buttons {
                    let r = Rect::from_min_size(egui::pos2(x, y), vec2(50.0, h));
                    let resp =
                        ui.interact(r, egui::Id::unique(("reader-btn", kind)), Sense::click());
                    let enabled = match kind {
                        1 => index > 0,
                        2 => index + 1 < events.len(),
                        _ => true,
                    };
                    let fill = if resp.hovered() && enabled {
                        t.surface_hover
                    } else {
                        t.raised
                    };
                    ui.painter().rect_filled(r, t.corner_small(), fill);
                    if t.widget_style != ui::WidgetStyle::Adwaita {
                        ui.painter().rect_stroke(
                            r,
                            t.corner_small(),
                            Stroke::new(1.0, t.border),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let glyph = if kind == 1 { icons::CARET_UP } else { icon };
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        glyph,
                        w::font(if kind == 0 { 24.0 } else { 16.0 }),
                        if enabled { t.text } else { t.text_faint },
                    );
                    if resp.clicked() && enabled {
                        match kind {
                            0 => close = true,
                            1 => step = -1,
                            _ => step = 1,
                        }
                    }
                    y += h + 8.0;
                }
                if let Some(a) = _ctx.state.apps.as_ref().and_then(|apps| apps.get(&app))
                    && let Some(icon_hash) = a.icon.as_deref()
                {
                    let r = Rect::from_min_size(egui::pos2(x, y), vec2(50.0, 50.0));
                    let resp = ui.interact(r, egui::Id::unique("reader-btn-game"), Sense::click());
                    let fill = if resp.hovered() {
                        t.surface_hover
                    } else {
                        t.raised
                    };
                    ui.painter().rect_filled(r, t.corner_small(), fill);
                    if t.widget_style != ui::WidgetStyle::Adwaita {
                        ui.painter().rect_stroke(
                            r,
                            t.corner_small(),
                            Stroke::new(1.0, t.border),
                            egui::StrokeKind::Inside,
                        );
                    }
                    w::image_or_skeleton(
                        ui,
                        t,
                        r.shrink(6.0),
                        &super::art::icon(app, icon_hash),
                        CornerRadius::same(4),
                    );
                    if resp
                        .on_hover_text(&a.name)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.selected = Some(app);
                        self.custom_selected = None;
                        close = true;
                    }
                }
            });
        let keys = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
            )
        });
        if keys.0 && !crate::builtin::chat_render::is_lightbox_open(ui.ctx()) {
            close = true;
        }
        if keys.1 && index > 0 {
            step = -1;
        }
        if keys.2 && index + 1 < events.len() {
            step = 1;
        }
        if close {
            self.reader = None;
        } else if let Some(r) = &mut self.reader {
            r.index = (index as i32 + step).max(0) as usize;
        }
    }
}

fn paint_news_card_text(ui: &mut Ui, t: &Theme, rect: Rect, text_left: f32, e: &GameEvent) {
    let left = text_left;
    let right = rect.right() - 12.0;
    let foot = Rect::from_min_max(
        egui::pos2(left, rect.bottom() - 28.0),
        egui::pos2(right, rect.bottom() - 12.0),
    );
    let text = Rect::from_min_max(
        egui::pos2(left, rect.top() + 12.0),
        egui::pos2(right, foot.top() - 4.0),
    );
    if text.is_positive() {
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text)
                .layout(Layout::top_down(Align::Min)),
        );
        c.set_clip_rect(ui.clip_rect().intersect(text));
        c.label(w::text_bold(
            i18n::tr_dyn(e.kind.label()).to_uppercase(),
            11.0,
            kind_color(t, e.kind),
        ));
        c.add(egui::Label::new(w::text_bold(&e.title, 17.0, t.text)).truncate());
        c.add_space(2.0);
        let avail_h = (text.bottom() - c.cursor().top()).max(0.0);
        let font = w::font(13.0);
        let line_h = c.fonts_mut(|f| f.row_height(&font)).max(1.0);
        let max_rows = (avail_h / line_h).floor() as usize;
        let avail_w = c.available_width();
        if max_rows > 0 && avail_w > 1.0 && !e.summary.is_empty() {
            let summary: String = e.summary.chars().take(260).collect();
            let mut job = egui::text::LayoutJob::simple(summary, font, t.text_dim, avail_w);
            job.wrap.max_rows = max_rows;
            job.wrap.overflow_character = Some('…');
            c.label(job);
        }
    }
    if foot.is_positive() {
        let mut f = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(foot)
                .layout(Layout::right_to_left(Align::Center)),
        );
        f.label(w::text(
            format!("{}  {}", icons::THUMBS_UP, e.votes_up),
            12.5,
            t.text_faint,
        ));
        f.label(w::text(
            format!("{}  {}", icons::CHAT, e.comments),
            12.5,
            t.text_faint,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_card_summary_truncates_above_footer() {
        let ctx = egui::Context::default();
        let theme = Theme::adwaita(true);
        let event = GameEvent {
            gid: "1".into(),
            title: "Long update title that truncates cleanly".into(),
            kind: EventKind::MajorUpdate,
            time: 1_700_000_000,
            summary: "Привет, прокси! Ниже вы найдёте информацию о новом контенте версии 3.4 и компенсации. Начало обновления 02.12.2026 06:00 (UTC+8). По предварительным расчётам технические работы продлятся около пяти часов, после чего серверы откроются снова.".into(),
            subtitle: None,
            body: Vec::new(),
            raw_body: String::new(),
            header: None,
            capsule: None,
            votes_up: 1261,
            comments: 0,
        };
        let card = Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(500.0, 160.0));
        let img = Rect::from_min_size(card.min + vec2(12.0, 12.0), vec2(244.0, 136.0));
        let foot_top = card.bottom() - 26.0;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(card),
                ..Default::default()
            },
            |ui| {
                paint_news_card_text(ui, &theme, card, img.right() + 16.0, &event);
            },
        );
        out.textures_delta.clear();
        let summary_shape = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(text) if text.galley.job.text.starts_with("Привет") => {
                    Some((s.clip_rect, text))
                }
                _ => None,
            })
            .expect("summary text shape");
        assert!(
            summary_shape.0.bottom() <= foot_top - 4.0 + 0.5,
            "summary clip extends into footer: {:?}",
            summary_shape.0
        );
        assert!(
            summary_shape.1.galley.elided,
            "long summary in narrow card must be elided"
        );
    }

    #[test]
    fn text_only_news_card_uses_full_width_above_footer() {
        let ctx = egui::Context::default();
        let theme = Theme::adwaita(true);
        let event = GameEvent {
            gid: "2".into(),
            title: "Repentance Online patch".into(),
            kind: EventKind::SmallUpdate,
            time: 1_700_000_000,
            summary: "Happy Spring!".into(),
            subtitle: None,
            body: Vec::new(),
            raw_body: String::new(),
            header: None,
            capsule: None,
            votes_up: 10,
            comments: 0,
        };
        let card = Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(500.0, 120.0));
        let text_left = card.left() + 14.0;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(card),
                ..Default::default()
            },
            |ui| {
                paint_news_card_text(ui, &theme, card, text_left, &event);
            },
        );
        out.textures_delta.clear();
        let title_shape = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(text) if text.galley.job.text == "Repentance Online patch" => {
                    Some(text)
                }
                _ => None,
            })
            .expect("title text shape");
        assert!(
            (title_shape.pos.x - text_left).abs() < 1.0,
            "expected title at {text_left}, got {}",
            title_shape.pos.x
        );
        assert!(title_shape.pos.y + title_shape.galley.size().y < card.bottom() - 28.0);
    }
}
