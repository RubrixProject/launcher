use super::*;
use crate::draw::{Style::*, *};
use egui::{Color32, Key, Rect, Stroke, StrokeKind, TextureOptions, Ui, pos2, vec2};
fn mb(n: u64) -> String {
    if n == 0 {
        "0 bytes".into()
    } else if n < 100000 {
        format!("{:.1} KB", n as f64 / 1000.)
    } else {
        format!("{:.2} MB", n as f64 / 1e6)
    }
}
fn card(ui: &Ui, w: f32, h: f32) -> (f32, f32, f32) {
    let a = ui.max_rect();
    let w = w.min(a.width() - 96.);
    ((a.width() - w) * 0.5, 84. + ((a.height() - 100. - h) * 0.40).max(0.), w)
}
impl App {
    pub fn frame(&mut self, ui: &mut Ui) {
        self.hits.clear();
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let area = ui.max_rect();
        let (w, h) = (area.width(), area.height());
        let thin = w < 1100.;
        let nav = 68.;
        ui.painter().rect_filled(area, 0., INK);
        ui.painter().rect_filled(rect(0., 0., w, nav), 0., BAR);
        line(ui, 0., nav, w);
        let margin = if thin { 24. } else { 36. };
        mark(ui, margin, 15., 37.);
        let word = text(ui, margin + 32., 18., "Rubrix", 23., true, PAPER);
        text(ui, word.right() + 5., 20., "Launcher", 21., false, QUIET);
        let mut x = if thin { 230. } else { 285. };
        for (page, name, glyph, wide) in [
            (Page::Library, "Library", "library", 115.),
            (Page::Network, "Local network", "network", 168.),
            (Page::Downloads, "Downloads", "down", 143.),
            (Page::Settings, "Settings", "settings", 126.),
        ] {
            let width = if thin { wide - 9. } else { wide };
            let active = self.page == page || self.page == Page::Host && page == Page::Network;
            if self.button(ui, rect(x, 0., width, nav), name, glyph, Tab(active)) {
                self.navigate(page);
                if page == Page::Network && !self.busy() {
                    self.scan()
                }
            }
            x += width;
        }
        if self.button(ui, rect(w - margin - 134., 15., 134., 38.), "Add game", "add", Outline) {
            self.link.clear();
            self.navigate(Page::Add)
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::O)) {
            self.open_file = true
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.navigate(Page::Library)
        }
        match self.page {
            Page::Library if self.games.is_empty() => self.empty(ui, w, h),
            Page::Library => self.library(ui, w, h),
            Page::Network => self.network(ui),
            Page::Downloads => self.downloads(ui),
            Page::Add => self.add(ui),
            Page::Review => self.review(ui),
            Page::Host => self.host_ui(ui),
            Page::Settings => self.settings(ui),
            Page::Remove => self.remove_ui(ui),
        }
        let busy = self.job.as_ref().map(|j| format!("{}…", j.label)).unwrap_or_default();
        let message = if !self.error.is_empty() {
            self.error.clone()
        } else if self.busy() && self.page != Page::Downloads {
            busy
        } else {
            self.notice.clone()
        };
        let bad = !self.error.is_empty();
        let bar = if bad { 73. } else { 36. };
        if !message.is_empty() || (self.serving.is_some() && self.page != Page::Host) || self.playing.is_some() {
            let y = h - bar;
            ui.painter().rect_filled(rect(0., y, w, bar), 0., if bad { Color32::from_rgb(63, 39, 37) } else { BAR });
            line(ui, 0., y, w);
            let mut end = w - 18.;
            if bad || !message.is_empty() && !self.busy() {
                end -= 78.;
                if self.button(ui, rect(end, y, 78., bar), "Dismiss", "", Bare) {
                    self.error.clear();
                    self.notice.clear();
                }
            }
            if self.serving.is_some() && self.page != Page::Host {
                end -= 155.;
                if self.button(ui, rect(end, y, 155., bar), "Hosting", "network", Bare) {
                    self.navigate(Page::Host);
                }
            }
            if self.playing.is_some() {
                end -= 130.;
                if self.button(ui, rect(end, y, 130., bar), "End game", "", Bare) {
                    self.playing = None;
                    self.notice.clear();
                }
            }
            if bad {
                prose(ui, rect(28., y + 6., end - 50., 62.), &message, ROSE);
            } else {
                label(ui, rect(28., y, end - 50., bar), &message, 14., false, QUIET);
            }
        }
        if self.above {
            ui.painter().rect_filled(area, 0., Color32::from_black_alpha(202));
            ui.painter().rect_stroke(area.shrink(18.), 10., Stroke::new(2., HOT), StrokeKind::Inside);
            ui.painter().text(
                area.center(),
                egui::Align2::CENTER_CENTER,
                "Drop a .rbix file to review it",
                font(24., true),
                PAPER,
            );
        }
    }
    fn empty(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let wide = (w - 132.).min(1180.);
        let x = (w - wide) / 2.;
        let y = (h - 334.) / 2. + 18.;
        island(ui, rect(w / 2. + 8., y - 36., wide / 2., 420.));
        text(ui, x, y, "GAME LIBRARY", 14., true, HOT);
        text(ui, x, y + 34., "Your first game", if wide > 940. { 56. } else { 45. }, true, PAPER);
        prose(
            ui,
            rect(x, y + 124., wide * 0.46, 65.),
            "Drop a .rbix file here or open a link from a creator. Once installed, your games work offline.",
            QUIET,
        );
        if self.button(ui, rect(x, y + 205., 165., 46.), "Open file", "folder", Primary) {
            self.open_file = true;
        }
        if self.button(ui, rect(x + 178., y + 205., 150., 46.), "Use a link", "link", Outline) {
            self.link.clear();
            self.navigate(Page::Add)
        }
        line(ui, x, y + 284., wide * 0.42);
        if self.button(ui, rect(x - 9., y + 302., 193., 38.), "Find a local game", "network", Bare) {
            self.navigate(Page::Network);
            self.scan()
        }
    }
    fn picture(&mut self, ui: &Ui, r: &Release, area: Rect) {
        let key = &r.game.files[r.game.files.len() - 1].0;
        if self.cover.as_ref().is_none_or(|(id, _)| id != key) {
            let mut data = self.lib.cover(r);
            if data.is_err()
                && let Some(p) = &self.preview
                && p.release.bytes == r.bytes
            {
                data = p.local_cover();
            }
            self.cover = data.ok().map(|rgb| {
                (
                    key.clone(),
                    ui.ctx().load_texture(
                        "game cover",
                        egui::ColorImage::from_rgb([960, 540], &rgb),
                        TextureOptions::LINEAR,
                    ),
                )
            });
        }
        if let Some((_, tex)) = &self.cover {
            let ratio = area.aspect_ratio() * 9. / 16.;
            let height = (1. / ratio).min(1.);
            let uv = Rect::from_center_size(pos2(0.5, 0.5 - (1. - height) * 0.29), vec2(ratio.min(1.), height));
            ui.painter().image(tex.id(), area, uv, Color32::WHITE);
        } else {
            ui.painter().rect_filled(area, 4., BAR);
            island(ui, area.shrink(16.));
        }
    }
    fn library(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let rail = (w * 0.225).clamp(244., 350.);
        ui.painter().rect_filled(rect(0., 69., rail, h - 69.), 0., Color32::from_rgb(31, 29, 27));
        ui.painter().vline(rail, 69.0..=h, Stroke::new(1., LINE));
        text(ui, 28., 103., "My games", 23., true, PAPER);
        text(ui, rail - 44., 109., &self.games.len().to_string(), 15., true, FAINT);
        field(ui, rect(22., 150., rail - 44., 39.), &mut self.query, "Search library");
        let matches: Vec<_> = self
            .games
            .iter()
            .enumerate()
            .filter(|(_, r)| r.game.title.to_lowercase().contains(&self.query.to_lowercase()))
            .map(|(i, _)| i)
            .collect();
        if matches.is_empty() {
            text(ui, 26., 215., "No matching games", 15., false, QUIET);
        }
        let mut side =
            ui.new_child(egui::UiBuilder::new().id_salt("installed").max_rect(rect(12., 205., rail - 24., h - 254.)));
        egui::ScrollArea::vertical().show_rows(&mut side, 58., matches.len(), |ui, range| {
            for n in range {
                let i = matches[n];
                let g = &self.games[i].game;
                let (a, response) = ui.allocate_exact_size(vec2(rail - 26., 58.), egui::Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    self.selected = i;
                    self.cover = None;
                    self.notice.clear();
                    self.error.clear();
                }
                if self.selected == i || response.hovered() {
                    ui.painter().rect_filled(
                        a,
                        5.,
                        if self.selected == i { Color32::from_rgb(57, 48, 42) } else { LINE },
                    );
                    if self.selected == i {
                        ui.painter().rect_filled(rect(a.left(), a.top() + 9., 3., 40.), 1., RED);
                    }
                }
                label(ui, rect(a.left() + 16., a.top() + 7., a.width() - 32., 22.), &g.title, 16., true, PAPER);
                label(
                    ui,
                    rect(a.left() + 16., a.top() + 31., a.width() - 32., 18.),
                    &format!("v{}   ·   {}", g.version, g.creator),
                    13.,
                    false,
                    QUIET,
                );
            }
        });
        let Some(r) = self.games.get(self.selected).cloned() else { return };
        let g = &r.game;
        let pad = (w * 0.033).clamp(26., 68.);
        let (x, width) = (rail + pad, w - rail - 2. * pad);
        let top = 68. + pad * 0.74;
        let height = (h - top - 264.).min(width * 0.56).max(176.);
        self.picture(ui, &r, rect(x, top, width, height));
        let y = top + height + 23.;
        let size = if width > 900. { 44. } else { 35. };
        label(ui, rect(x, y, width - 285., 55.), &g.title, size, true, PAPER);
        label(
            ui,
            rect(x, y + 55., width - 280., 25.),
            &format!("{}   /   Release {}", g.creator, g.version),
            16.,
            false,
            QUIET,
        );
        if self.button(ui, rect(x + width - 258., y + 10., 114., 47.), "Host", "network", Outline) {
            if self.serving.is_none() {
                self.hosted = None;
            }
            self.navigate(Page::Host);
        }
        if self.button(ui, rect(x + width - 131., y + 10., 131., 47.), "Play", "play", Primary) {
            self.launch(&r)
        }
        if !g.description.is_empty() {
            prose(ui, rect(x, y + 94., width.min(840.), 49.), &g.description, QUIET);
        }
        let foot = y + 155.;
        line(ui, x, foot, width);
        if self.lib.runtime(&r, true).is_err() {
            label(
                ui,
                rect(x, foot + 10., width - 242., 34.),
                "Engine missing. Restore the trusted runtime folder.",
                15.,
                false,
                ROSE,
            );
        } else if self.lib.missing(&r) > 0 {
            label(
                ui,
                rect(x, foot + 10., width - 242., 34.),
                "Files missing. Reopen the package to repair.",
                15.,
                false,
                ROSE,
            );
        } else {
            icon(ui, "check", pos2(x + 9., foot + 27.), QUIET);
            label(
                ui,
                rect(x + 25., foot + 10., width - 295., 34.),
                &format!("Available offline     ·     {}     ·     Engine {}", mb(r.total()), g.engine),
                14.,
                false,
                QUIET,
            );
        }
        if self.button(ui, rect(x + width - 224., foot + 7., 119., 39.), "Update…", "", Bare) {
            self.open_file = true;
        }
        if self.button(ui, rect(x + width - 96., foot + 7., 96., 39.), "Uninstall", "", Bare) {
            self.navigate(Page::Remove)
        }
    }
    fn add(&mut self, ui: &mut Ui) {
        let (x, y, w) = card(ui, 720., 382.);
        text(ui, x, y, "Add a game", 40., true, PAPER);
        text(ui, x, y + 73., "Open a game from your computer or drop its .rbix file anywhere here.", 17., false, QUIET);
        if self.button(ui, rect(x, y + 114., 167., 44.), "Open .rbix", "folder", Primary) {
            self.open_file = true;
        }
        line(ui, x, y + 192., w);
        text(ui, x, y + 222., "Game link or invitation", 19., true, PAPER);
        let enter =
            field(ui, rect(x, y + 263., w - 140., 42.), &mut self.link, "Paste an HTTPS link or rubrix:// invitation")
                .lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter));
        if self.button(ui, rect(x + w - 126., y + 263., 126., 42.), "Inspect", "link", Outline) || enter {
            self.inspect()
        }
        prose(
            ui,
            rect(x, y + 326., w, 52.),
            "Inspect contacts the address above to read game information. You choose whether to install or join.",
            QUIET,
        );
    }
    fn review(&mut self, ui: &mut Ui) {
        let Some(p) = self.preview.clone() else { return };
        let r = &p.release;
        let g = &r.game;
        let (x, y, w) = card(ui, 976., 492.);
        let installed = self.games.iter().any(|a| a.bytes == r.bytes);
        let familiar = self.games.iter().any(|a| a.signer == r.signer);
        let previous = self.games.iter().filter(|a| a.id == r.id).map(|a| a.game.version).max();
        let missing = self.lib.missing(r);
        let title = if p.room.is_some() {
            "Join a game"
        } else if installed {
            "Already in your library"
        } else if previous.is_some() {
            "Install another release"
        } else {
            "Install a game"
        };
        text(ui, x, y, title, 36., true, PAPER);
        let wide = w * 0.44;
        self.picture(ui, r, rect(x, y + 78., wide, wide * 0.5625));
        let left = x + wide + 32.;
        let right = w - wide - 32.;
        label(ui, rect(left, y + 75., right, 43.), &g.title, 32., true, PAPER);
        label(
            ui,
            rect(left, y + 125., right, 24.),
            &format!("{}   /   Release {}", g.creator, g.version),
            16.,
            true,
            QUIET,
        );
        prose(ui, rect(left, y + 165., right, 64.), &g.description, QUIET);
        label(
            ui,
            rect(left, y + 236., right, 24.),
            &format!(
                "Engine {}   ·   Interface {}.{}   ·   {}",
                g.engine,
                g.interface[0],
                g.interface[1],
                mb(r.total())
            ),
            15.,
            false,
            PAPER,
        );
        let origin = match &p.source {
            Source::File(path) | Source::Folder(path) => {
                path.file_name().unwrap_or_default().to_string_lossy().to_string()
            }
            Source::Web(url) => url.clone(),
            Source::Invite(addr, _) => {
                format!("Host {addr}   ·   {} seats per room", p.room.as_ref().map_or(0, |v| v.capacity))
            }
        };
        label(ui, rect(left, y + 267., right, 26.), &origin, 15., false, QUIET);
        let row = y + 335.;
        line(ui, x, row, w);
        text(
            ui,
            x,
            row + 16.,
            if familiar { "Signing key seen before" } else { "Unknown creator key" },
            16.,
            true,
            if familiar { PAPER } else { HOT },
        );
        text(
            ui,
            x + 205.,
            row + 17.,
            "Verify this fingerprint with the creator. A valid signature cannot prove identity.",
            14.,
            false,
            QUIET,
        );
        label(ui, rect(x, row + 42., w - 110., 24.), &r.signer, 14., false, QUIET);
        if self.button(ui, rect(x + w - 114., row + 38., 114., 32.), "Copy key", "", Bare) {
            ui.ctx().copy_text(r.signer.clone());
        }
        let at = y + 440.;
        if let Some(room) = &p.room {
            if room.count > 1 {
                self.stepper(ui, (x, at), "Room", self.room, room.count, 0);
            }
            let start = if room.count > 1 { 215. } else { 0. };
            text(ui, x + start, at + 12., &format!("{} to transfer", mb(missing)), 15., false, QUIET);
        } else if let Some(old) = previous.filter(|_| !installed) {
            text(ui, x, at + 12., &format!("Release {old} will stay available."), 15., false, QUIET);
        } else {
            text(ui, x, at + 12., &format!("{} of new content", mb(missing)), 15., false, QUIET);
        }
        if self.button(ui, rect(x + w - 306., at, 105., 44.), "Cancel", "", Bare) {
            self.navigate(Page::Library)
        }
        if installed
            && missing == 0
            && p.room.is_none()
            && self.button(ui, rect(x + w - 452., at, 140., 44.), "Verify files", "", Outline)
        {
            self.install();
        }
        let action = if p.room.is_some() {
            if missing > 0 { "Install and join" } else { "Join game" }
        } else if installed && missing == 0 {
            "Play"
        } else if installed {
            "Repair"
        } else if previous.is_some() {
            "Install release"
        } else {
            "Install"
        };
        if self.button(
            ui,
            rect(x + w - 186., at, 186., 44.),
            action,
            if action == "Play" { "play" } else { "down" },
            Primary,
        ) {
            if let Err(e) = self.lib.runtime(r, true) {
                self.error = e.to_string();
            } else if action == "Play" {
                self.navigate(Page::Library);
                self.selected = self.games.iter().position(|a| a.bytes == r.bytes).unwrap_or(0);
                self.launch(r)
            } else {
                self.install()
            }
        }
    }
    fn network(&mut self, ui: &mut Ui) {
        let (x, y, w) = card(ui, 904., 498.);
        text(ui, x, y, "Local network", 38., true, PAPER);
        if self.button(ui, rect(x + w - 150., y + 5., 150., 40.), "Host game", "network", Outline) {
            if self.games.is_empty() {
                self.error = "Install a game before hosting it.".into()
            } else {
                self.navigate(Page::Host)
            }
        }
        text(ui, x, y + 69., "Nearby games", 21., true, PAPER);
        if self.button(ui, rect(x + w - 110., y + 63., 110., 36.), "Refresh", "", Bare) && !self.busy() {
            self.scan()
        }
        line(ui, x, y + 111., w);
        if self.results.is_empty() {
            let msg = if self.busy() {
                "Looking for local games…"
            } else if self.searched {
                "No games found on this network."
            } else {
                "Refresh to find open games."
            };
            text(ui, x, y + 154., msg, 18., true, PAPER);
            prose(
                ui,
                rect(x, y + 192., w - 40., 54.),
                "Ask the host to start a local game. If discovery is blocked, paste their invitation below.",
                QUIET,
            );
        } else {
            let mut list = ui.new_child(egui::UiBuilder::new().id_salt("network").max_rect(rect(x, y + 118., w, 176.)));
            egui::ScrollArea::vertical().show(&mut list, |ui| {
                for (i, (link, title)) in self.results.clone().into_iter().enumerate() {
                    let (a, _) = ui.allocate_exact_size(vec2(w - 14., 78.), egui::Sense::hover());
                    icon(ui, "network", pos2(a.left() + 16., a.center().y), HOT);
                    label(ui, rect(a.left() + 48., a.top() + 9., w - 250., 30.), &title, 20., true, PAPER);
                    let addr = link.trim_start_matches("rubrix://join/").split('/').next().unwrap_or("");
                    label(
                        ui,
                        rect(a.left() + 48., a.top() + 39., w - 250., 24.),
                        &format!("{addr}    ·    Unverified host"),
                        14.,
                        false,
                        QUIET,
                    );
                    ui.push_id(i, |ui| {
                        if self.button(
                            ui,
                            rect(a.right() - 138., a.top() + 16., 138., 41.),
                            "Inspect",
                            "arrow",
                            Outline,
                        ) {
                            self.link = link;
                            self.inspect()
                        }
                    });
                    line(ui, a.left(), a.bottom(), a.width());
                }
            });
        }
        line(ui, x, y + 308., w);
        text(ui, x, y + 339., "Join by invitation", 21., true, PAPER);
        field(ui, rect(x, y + 390., w - 162., 42.), &mut self.link, "rubrix://join/…");
        if self.button(ui, rect(x + w - 147., y + 390., 147., 42.), "Open link", "link", Outline) {
            self.inspect();
        }
        prose(
            ui,
            rect(x, y + 448., w, 45.),
            "Confirm the host and creator before accepting game files from someone else.",
            QUIET,
        );
    }
    fn stepper(&mut self, ui: &mut Ui, (x, y): (f32, f32), name: &str, v: u16, max: u16, which: u8) {
        text(ui, x, y + 10., name, 16., true, PAPER);
        let a = x + if which == 0 { 60. } else { 209. };
        let mut next = v;
        ui.push_id(name, |ui| {
            if self.button(ui, rect(a, y, 40., 40.), "−", "", Outline) {
                next = v.saturating_sub(1).max(1);
            }
            ui.painter().text(
                pos2(a + 67., y + 20.),
                egui::Align2::CENTER_CENTER,
                v.to_string(),
                font(16., true),
                PAPER,
            );
            if self.button(ui, rect(a + 94., y, 40., 40.), "+", "", Outline) {
                next = (v + 1).min(max);
            }
        });
        match which {
            0 => self.room = next,
            1 => self.host.rooms = next,
            _ => self.host.capacity = next,
        }
    }
    fn host_ui(&mut self, ui: &mut Ui) {
        let (x, y, w) = card(ui, 918., 438.);
        let Some(r) =
            self.hosted.clone().filter(|_| self.serving.is_some()).or_else(|| self.games.get(self.selected).cloned())
        else {
            self.navigate(Page::Library);
            return;
        };
        let active = self.serving.is_some();
        text(ui, x, y, if active { "Your server is running" } else { "Host a local game" }, 37., true, PAPER);
        let a = w * 0.42;
        self.picture(ui, &r, rect(x, y + 78., a, a * 0.5625));
        label(ui, rect(x, y + 90. + a * 0.5625, a, 36.), &r.game.title, 24., true, PAPER);
        label(
            ui,
            rect(x, y + 130. + a * 0.5625, a, 22.),
            &format!("Release {}   ·   {}", r.game.version, r.game.creator),
            15.,
            false,
            QUIET,
        );
        let b = x + a + 42.;
        if let Some(server) = self.serving.as_ref().and_then(|s| s.server.as_ref()) {
            let link = server.link.clone();
            let discovery = server.discovery.is_some();
            text(
                ui,
                b,
                y + 80.,
                &format!(
                    "{} {}   /   {} {} each",
                    self.host.rooms,
                    if self.host.rooms == 1 { "room" } else { "rooms" },
                    self.host.capacity,
                    if self.host.capacity == 1 { "seat" } else { "seats" }
                ),
                20.,
                true,
                PAPER,
            );
            prose(
                ui,
                rect(b, y + 118., w - a - 46., 62.),
                if discovery {
                    "Visible to nearby players. Share the invitation with anyone who cannot find this game."
                } else {
                    "Discovery unavailable. Share the invitation directly."
                },
                QUIET,
            );
            label(ui, rect(b, y + 185., w - a - 48., 32.), &link, 14., false, PAPER);
            if self.button(ui, rect(b, y + 231., 188., 40.), "Copy invitation", "link", Outline) {
                ui.ctx().copy_text(link.clone());
                self.notice = "Invitation copied".into();
            }
            if self.host.rooms > 1 {
                self.stepper(ui, (b, y + 283.), "Room", self.room, self.host.rooms, 0);
            }
            if self.button(ui, rect(b, y + 376., 162., 45.), "Stop server", "", Outline) {
                self.serving = None;
                self.hosted = None;
                self.room = 1;
                self.navigate(Page::Library);
            }
            if self.button(ui, rect(x + w - 175., y + 376., 175., 45.), "Join game", "play", Primary) {
                if self.playing.is_some() {
                    self.error = "Close your current game before joining.".into();
                } else {
                    let options = self.options();
                    let local = self.host.bind.is_unspecified();
                    self.start("Joining your game", move |lib| {
                        let mut source = Source::parse(&link)?;
                        if local && let Source::Invite(addr, _) = &mut source {
                            addr.set_ip(Ipv4Addr::LOCALHOST);
                        }
                        let info = source.inspect()?;
                        let game = lib.play(&r, info.room.as_ref(), &options)?;
                        Ok(Update::Playing(game))
                    });
                }
            }
        } else {
            text(ui, b, y + 79., "Session settings", 22., true, PAPER);
            self.stepper(ui, (b, y + 130.), "Rooms", self.host.rooms, 64, 1);
            self.stepper(ui, (b, y + 189.), "Players per room", self.host.capacity, 64, 2);
            prose(
                ui,
                rect(b, y + 262., w - a - 50., 92.),
                "The server shares this game with anyone who can reach it. Use a trusted network. Keep Launcher open while friends play.",
                QUIET,
            );
            if self.button(ui, rect(b, y + 376., 120., 45.), "Cancel", "", Bare) {
                self.navigate(Page::Library);
            }
            if self.button(ui, rect(x + w - 181., y + 376., 181., 45.), "Start server", "network", Primary)
                && !self.busy()
            {
                self.begin_host(r)
            }
        }
    }
    fn downloads(&mut self, ui: &mut Ui) {
        let (x, y, w) = card(ui, 820., 411.);
        text(ui, x, y, "Downloads", 38., true, PAPER);
        line(ui, x, y + 79., w);
        if let Some(job) = &self.job
            && job.progress.is_some()
        {
            let title = job.label.clone();
            let p = self.progress;
            let fraction = (p.done as f32 / p.total.max(1) as f32).min(1.);
            label(ui, rect(x, y + 110., w - 115., 36.), &title, 23., true, PAPER);
            text(ui, x + w - 70., y + 114., &format!("{:.0}%", 100. * fraction), 19., true, PAPER);
            ui.painter().rect_filled(rect(x, y + 169., w, 7.), 3., LINE);
            ui.painter().rect_filled(rect(x, y + 169., w * fraction, 7.), 3., RED);
            text(ui, x, y + 202., &format!("{}   ·   {} of {}", p.stage, mb(p.done), mb(p.total)), 16., false, QUIET);
            if self.button(ui, rect(x + w - 121., y + 196., 121., 39.), "Pause", "", Outline)
                && let Some((t, _)) = self.job.as_ref().and_then(|j| j.progress.as_ref())
            {
                t.cancel()
            }
        } else {
            text(
                ui,
                x,
                y + 115.,
                if self.retry.is_empty() { "No active downloads" } else { "Installation incomplete" },
                23.,
                true,
                PAPER,
            );
            if !self.retry.is_empty() {
                if self.button(ui, rect(x + w - 140., y + 105., 140., 42.), "Try again", "down", Outline) {
                    self.link = self.retry.clone();
                    self.inspect();
                }
            } else if self.history.is_empty() {
                prose(
                    ui,
                    rect(x, y + 171., w, 52.),
                    "Install a file, open a creator link or join a local game. Progress will appear here.",
                    QUIET,
                );
            }
            for (i, row) in self.history.iter().take(4).enumerate() {
                label(ui, rect(x, y + 175. + i as f32 * 46., w, 34.), row, 16., false, QUIET);
            }
        }
        text(
            ui,
            x,
            y + 368.,
            &format!("{} installed     ·     {} cached", mb(self.storage.0), mb(self.storage.1)),
            15.,
            false,
            FAINT,
        );
    }
    fn settings(&mut self, ui: &mut Ui) {
        let (x, y, w) = card(ui, 860., 478.);
        text(ui, x, y, "Settings", 38., true, PAPER);
        text(ui, x, y + 78., "Storage", 22., true, PAPER);
        text(
            ui,
            x,
            y + 117.,
            &format!("{} installed   ·   {} of reusable downloads", mb(self.storage.0), mb(self.storage.1)),
            16.,
            false,
            QUIET,
        );
        if self.button(ui, rect(x + w - 150., y + 87., 150., 41.), "Clear cache", "", Outline) {
            self.start("Clearing cache", |lib| {
                lib.clear()?;
                Ok(Update::Done("Cleared downloads and compiled code. Installed games stay available.".into()))
            })
        }
        text(ui, x, y + 181., "Download cache limit", 17., true, PAPER);
        for (i, n) in [0u64, 128, 512, 1024].into_iter().enumerate() {
            let name = if n == 0 { "Off".into() } else { format!("{n} MiB") };
            if self.button(
                ui,
                rect(x + w - 434. + 110. * i as f32, y + 169., 102., 40.),
                &name,
                "",
                if self.budget == n << 20 { Outline } else { Bare },
            ) {
                self.start("Updating storage", move |lib| {
                    lib.set_budget(n << 20)?;
                    Ok(Update::Done("Cache limit saved".into()))
                });
            }
        }
        line(ui, x, y + 237., w);
        text(ui, x, y + 270., "Game audio", 18., true, PAPER);
        if self.button(
            ui,
            rect(x + w - 161., y + 260., 161., 39.),
            if self.silent { "Enable sound" } else { "Mute games" },
            "",
            Outline,
        ) {
            let path = self.lib.root.join("silent");
            let change = if self.silent { std::fs::remove_file(path) } else { std::fs::write(path, b"") };
            match change {
                Ok(()) => {
                    self.silent = !self.silent;
                    self.notice = "Applies to the next game".into()
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        line(ui, x, y + 326., w);
        text(ui, x, y + 354., "Trusted runtimes", 19., true, PAPER);
        let mut names = std::fs::read_dir(&self.lib.runtimes)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.path().join("player.exe").exists())
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        label(
            ui,
            rect(x, y + 391., w, 24.),
            &if names.is_empty() {
                "No player runtime found. Reinstall the trusted player folder.".into()
            } else {
                format!("Installed     {}", names.join("     "))
            },
            15.,
            false,
            QUIET,
        );
        text(
            ui,
            x,
            y + 432.,
            "Games and hosts cannot install engine updates. Use a trusted copy of Rubrix Engine.",
            15.,
            false,
            QUIET,
        );
    }
    fn remove_ui(&mut self, ui: &mut Ui) {
        let Some(r) = self.games.get(self.selected).cloned() else { return };
        let (x, y, w) = card(ui, 680., 246.);
        label(ui, rect(x, y, w, 54.), &format!("Uninstall {}?", r.game.title), 32., true, PAPER);
        prose(
            ui,
            rect(x, y + 74., w, 72.),
            &format!(
                "Remove release {} and its unused files. Other releases, shared assets and your player data will stay.",
                r.game.version
            ),
            QUIET,
        );
        if self.button(ui, rect(x, y + 181., 144., 46.), "Uninstall", "", Primary) {
            self.navigate(Page::Library);
            self.start("Removing game", move |lib| {
                lib.remove(&r)?;
                Ok(Update::Done("Game uninstalled".into()))
            });
        }
        if self.button(ui, rect(x + 161., y + 181., 107., 46.), "Cancel", "", Outline) {
            self.navigate(Page::Library);
        }
    }
}
