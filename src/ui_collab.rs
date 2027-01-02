//! File > Multiplayer: host the map open now or join one, who is in, the address to give
//! out, a chat.

use egui::{Color32, RichText};

use crate::collab::{apart::Step, presence};
use crate::vcs::{bundle::EXTENSION, merge::Side};
use crate::collab::{Collab, TunnelState, MIN_PASSWORD};
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::pal;


pub fn window(ctx: &egui::Context, c: &mut Collab, ed: &mut Editor, roots: Option<&crate::install::Roots>) {
    if c.joining() {
        // (the map here is being put together with the others': what was done to it meanwhile
        // would be lost)
        c.open = true;
        let all = ctx.content_rect();
        egui::Area::new(egui::Id::new("collab joining")).fixed_pos(all.min).order(egui::Order::Middle).show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(all.size(), egui::Sense::click_and_drag());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(120));
        });
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, egui::Id::new("collab window")));
    }
    if !c.open {
        return;
    }
    let mut open = c.open;
    egui::Window::new(icons::labelled(Icon::People, tr("Multiplayer", "Совместная правка"))).id(egui::Id::new("collab window")).open(&mut open).default_pos([380.0, 110.0]).default_width(360.0).resizable(true).show(ctx, |ui| {
        if c.live().is_some() {
            live(ui, c, ed, roots);
        } else if c.joining() {
            if clashes(ui, c) { return }
            steps(ui, c);
            if c.got() > 100_000 {
                ui.label(RichText::new(tr("The map is coming: {n} MB so far", "The map is coming: {n} MB so far").replace("{n}", &format!("{:.1}", c.got() as f64 / 1e6))).small().color(pal().text_dim));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            if ui.button(tr("Cancel", "Отмена")).clicked() {
                c.cancel_join();
            }
        } else if let Some(a) = &c.again {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(tr("The connection was lost: coming back by itself", "The connection was lost: coming back by itself")).strong());
            });
            ui.label(match a.waits() {
                Some(s) => tr("Next try in {n} s", "Next try in {n} s").replace("{n}", &s.to_string()),
                None => tr("Trying now…", "Trying now…").to_string(),
            });
            ui.label(RichText::new(tr("You can go on working: what you do meanwhile is put together with the others' when you are back.", "You can go on working: what you do meanwhile is put together with the others' when you are back.")).small().color(pal().text_dim));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            if ui.button(tr("Stay alone", "Stay alone")).clicked() { c.cancel_join() }
        } else {
            start(ui, c, ed, roots);
        }
        if let Some(e) = &c.error {
            ui.colored_label(pal().warn, e);
        }
    });
    c.open = open;
}

fn start(ui: &mut egui::Ui, c: &mut Collab, ed: &mut Editor, roots: Option<&crate::install::Roots>) {
    if let Some(doc) = ed.doc.as_mut() {
        if ui.button(icons::labelled(Icon::Backup, tr("Recover a conflicting edit…", "Восстановить конфликтующую правку…"))).clicked() {
            if let Some(path) = rfd::FileDialog::new().set_directory(doc.dir.join("openMapper").join("conflicts")).add_filter("openMapper recovery", &["json"]).pick_file() {
                match crate::collab::recovery::restore(&path, doc, &mut ed.history) {
                    Ok(()) => {
                        ed.selected = None;
                        ed.also.clear();
                        ed.hover = None;
                        ed.toast(tr("Recovered your edit; undo is available", "Правка восстановлена; её можно отменить"));
                    }
                    Err(e) => ed.error(e.to_string()),
                }
            }
        }
    }
    ui.label(RichText::new(tr("Edit one map together: one of you hosts it, the others join. Roads, objects, ground and paint are shared as they are made, and so are the streets, junctions, buildings and stops Open Agus makes. The timetable, the traffic and the descriptions are changed by the host alone while you are together. An object of a mod the other has not installed comes to them once it is placed on the map.", "Edit one map together: one of you hosts it, the others join. Roads, objects, ground and paint are shared as they are made, and so are the streets, junctions, buildings and stops Open Agus makes. The timetable, the traffic and the descriptions are changed by the host alone while you are together. An object of a mod the other has not installed comes to them once it is placed on the map.")).small().color(pal().text_dim));
    ui.label(RichText::new(tr("Everybody keeps a copy of the map. Each can go on with theirs alone, and when you meet here again what each did is put together and saved on both computers.", "Everybody keeps a copy of the map. Each can go on with theirs alone, and when you meet here again what each did is put together and saved on both computers.")).small());
    ui.add_space(4.0);
    egui::Grid::new("collab who").num_columns(2).show(ui, |ui| {
        ui.label(tr("Your name", "Ваше имя"));
        ui.add(egui::TextEdit::singleline(&mut c.name).char_limit(32).desired_width(200.0));
        ui.end_row();
        ui.label(tr("Password", "Пароль"));
        ui.add(egui::TextEdit::singleline(&mut c.password).password(true).desired_width(200.0));
        ui.end_row();
    });
    ui.checkbox(&mut c.mods, tr("Pass on the objects of mods that one has and the other lacks", "Pass on the objects of mods that one has and the other lacks")).on_hover_text(tr("Pass on the mods' objects somebody lacks: only those placed on the map, a little at a time, without touching what is installed. Untick it if you use paid add-ons: each has to buy those.", "Pass on the mods' objects somebody lacks: only those placed on the map, a little at a time, without touching what is installed. Untick it if you use paid add-ons: each has to buy those."));
    ui.separator();
    ui.heading(tr("Host this map", "Открыть доступ к этой карте"));
    ui.checkbox(&mut c.lan, tr("Others on this network can join", "Могут подключиться из этой сети"));
    ui.checkbox(&mut c.internet, tr("Others anywhere can join (a free Cloudflare tunnel, nothing to set up on the router)", "Могут подключиться откуда угодно (бесплатный туннель Cloudflare, без настройки роутера)"));
    ui.horizontal(|ui| {
        ui.label(tr("Port", "Порт"));
        ui.add(egui::DragValue::new(&mut c.port).range(1024..=65535));
    });
    // (no password: only when chosen here and confirmed, never on the internet; a password
    // typed takes it back)
    if !c.password.is_empty() || c.internet {
        c.no_password = false;
        c.asking_no_password = false;
    }
    if c.internet && c.password.chars().count() < MIN_PASSWORD {
        ui.colored_label(pal().warn, format!("{} {MIN_PASSWORD}", tr("Over the internet the password must have at least this many letters:", "Для интернета пароль должен быть не короче, букв:")));
    } else if c.password.is_empty() && c.no_password {
        ui.colored_label(pal().warn, tr("No password: anybody who reaches this computer's port can join and change the whole map.", "Без пароля: любой, кто достучится до порта этого компьютера, может подключиться и изменить всю карту."));
        if ui.small_button(icons::labelled(Icon::Lock, tr("Ask for a password after all", "Всё-таки спрашивать пароль"))).clicked() {
            c.no_password = false;
        }
    } else if c.password.is_empty() && c.asking_no_password {
        ui.colored_label(pal().warn, tr("Host without a password? Anybody on this network who finds the port can join and change the whole map.", "Открыть без пароля? Любой в этой сети, кто найдёт порт, сможет подключиться и изменить всю карту."));
        ui.horizontal(|ui| {
            if ui.button(icons::labelled(Icon::Unlock, tr("Yes, without a password", "Да, без пароля"))).clicked() {
                c.no_password = true;
                c.asking_no_password = false;
            }
            if ui.button(tr("No", "Нет")).clicked() {
                c.asking_no_password = false;
            }
        });
    } else if c.password.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Type a password the others will need.", "Введите пароль, который понадобится остальным.")).small().color(pal().text_dim));
            if ui.small_button(icons::labelled(Icon::Unlock, tr("Host without a password…", "Открыть без пароля…"))).clicked() {
                c.asking_no_password = true;
            }
        });
    }
    let password_ok = if c.internet { c.password.chars().count() >= MIN_PASSWORD } else { !c.password.is_empty() || c.no_password };
    let can_host = ed.doc.is_some() && !c.name.trim().is_empty() && (c.lan || c.internet) && password_ok;
    if ui.add_enabled(can_host, egui::Button::new(icons::labelled(Icon::Public, tr("Host", "Стать хостом")))).on_disabled_hover_text(tr("Open a map, type a name and a password first", "Сначала откройте карту, введите имя и пароль")).clicked() {
        c.host(ed, roots);
    }
    ui.separator();
    ui.heading(tr("Join a map", "Подключиться к карте"));
    ui.add(egui::TextEdit::singleline(&mut c.address).hint_text("192.168.0.10:27560  /  https://….trycloudflare.com").desired_width(f32::INFINITY));
    let unsaved = ed.doc.as_ref().map(|d| d.is_dirty()).unwrap_or(false);
    if unsaved {
        ui.colored_label(pal().warn, tr("The map open now has unsaved changes: joining closes it. Save it first.", "В открытой карте есть несохранённые изменения: подключение закроет её. Сначала сохраните."));
    }
    let can_join = !c.address.trim().is_empty() && !c.name.trim().is_empty() && !unsaved;
    if ui.add_enabled(can_join, egui::Button::new(icons::labelled(Icon::Login, tr("Join", "Подключиться")))).clicked() {
        c.join(roots);
    }
    ui.separator();
    ui.heading(tr("Without connecting", "Without connecting"));
    ui.label(RichText::new(tr("The map with what you did, in a file to send (by WhatsApp, by mail…). Whoever has a copy of it puts it together with theirs; who has none gets the map.", "The map with what you did, in a file to send (by WhatsApp, by mail…). Whoever has a copy of it puts it together with theirs; who has none gets the map.")).small().color(pal().text_dim));
    ui.horizontal_wrapped(|ui| {
        let save = ui.add_enabled(ed.doc.is_some() && roots.is_some(), egui::Button::new(icons::labelled(Icon::Save, tr("My map to a file…", "My map to a file…")))).on_disabled_hover_text(tr("Open a map first", "Сначала откройте карту"));
        if save.clicked() {
            let name = ed.doc.as_ref().and_then(|d| d.dir.file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{name}.{EXTENSION}")).add_filter("Open Agus", &[EXTENSION]).save_file() { c.give_file(p) }
        }
        let read = ui.add_enabled(!unsaved && roots.is_some(), egui::Button::new(icons::labelled(Icon::Open, tr("Put a file together with mine…", "Put a file together with mine…")))).on_disabled_hover_text(tr("Save the map first", "Сначала сохраните карту"));
        if let (true, Some(r)) = (read.clicked(), roots) {
            if let Some(p) = rfd::FileDialog::new().add_filter("Open Agus", &[EXTENSION]).pick_file() { c.take_file(p, r) }
        }
    });
}

/// How far joining has come.
fn steps(ui: &mut egui::Ui, c: &Collab) {
    let (text, part) = match &*c.step.lock().unwrap_or_else(|e| e.into_inner()) {
        Step::Start => (tr("Joining… the host's map is saved first", "Joining… the host's map is saved first"), None),
        Step::Coming(a, b) => (tr("The host's map is coming", "The host's map is coming"), Some(*a as f32 / (*b).max(1) as f32)),
        Step::Together | Step::Ask(..) => (tr("What each did is being put together", "What each did is being put together"), None),
        Step::Going(a, b) => (tr("What you did is on its way", "What you did is on its way"), Some(*a as f32 / (*b).max(1) as f32)),
        Step::There => (tr("The other side is putting it into the map", "The other side is putting it into the map"), None),
        Step::Map => (tr("Joining… (a big map takes a while to come)", "Подключение… (большая карта передаётся не сразу)"), None),
    };
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
    if let Some(p) = part { ui.add(egui::ProgressBar::new(p).desired_height(6.0)); }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
}

/// What both changed in two ways, each to choose. Whether there is any.
fn clashes(ui: &mut egui::Ui, c: &mut Collab) -> bool {
    let steps = c.step.clone();
    let mut step = steps.lock().unwrap_or_else(|e| e.into_inner());
    let Step::Ask(parts, answer) = &*step else { return false };
    let id = egui::Id::new("collab clashes");
    let mut choice: crate::collab::apart::Choice = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    ui.label(RichText::new(tr("You both changed the same: which one stays?", "You both changed the same: which one stays?")).strong());
    ui.label(RichText::new(tr("All the rest of what each did is kept. The versions of before stay in the map's history.", "All the rest of what each did is kept. The versions of before stay in the map's history.")).small().color(pal().text_dim));
    ui.horizontal(|ui| {
        for (t, s) in [(tr("All mine", "All mine"), Side::Mine), (tr("All the other's", "All the other's"), Side::Theirs)] {
            if ui.small_button(t).clicked() { for p in parts { choice.insert(p.key.clone(), s); } }
        }
    });
    egui::ScrollArea::vertical().id_salt("clashes").max_height(320.0).show(ui, |ui| {
        for p in parts {
            let now = choice.entry(p.key.clone()).or_insert(Side::Mine);
            ui.horizontal(|ui| {
                ui.selectable_value(now, Side::Mine, tr("Keep mine", "Keep mine"));
                ui.selectable_value(now, Side::Theirs, tr("Keep the other's", "Keep the other's"));
                let at = p.at.map(|a| format!("  ({:.0}, {:.0})", a.x, a.y)).unwrap_or_default();
                ui.label(RichText::new(format!("{}{at}", p.label)).small());
            });
        }
    });
    let mut done = None;
    ui.horizontal(|ui| {
        if ui.button(icons::labelled(Icon::Check, tr("Put together", "Put together"))).clicked() { done = Some(Some(choice.clone())) }
        if ui.button(tr("Cancel", "Отмена")).clicked() { done = Some(None) }
    });
    let over = done.is_some();
    if let Some(d) = done { let _ = answer.send(d); }
    ui.data_mut(|d| if over { d.remove::<crate::collab::apart::Choice>(id); } else { d.insert_temp(id, choice); });
    if over { *step = Step::Together }
    true
}

fn live(ui: &mut egui::Ui, c: &mut Collab, ed: &mut Editor, roots: Option<&crate::install::Roots>) {
    let settled = c.settled() && !ed.history.is_open();
    let (mut leave, mut again) = (false, false);
    let (mut go, mut follow) = (None, c.follow);
    {
        let Some(l) = c.live() else { return };
        ui.label(RichText::new(&l.map.name).strong());
        match &l.hosting {
            Some(h) => {
                ui.label(tr("You host this map. Give the others one of these:", "Вы хост этой карты. Дайте остальным один из адресов:"));
                for (a, what) in &h.addrs {
                    copy_row(ui, a, what);
                }
                if !h.addrs.is_empty() {
                    ui.label(RichText::new(tr("On this network the connection is not encrypted: somebody listening in can see the map, and from what they catch try passwords on their own computer. Use a long password, or the internet tunnel (encrypted).", "В локальной сети соединение не шифруется: тот, кто подслушивает, видит карту и по перехваченному может подбирать пароль на своём компьютере. Используйте длинный пароль или туннель через интернет (он шифруется).")).small().color(pal().warn));
                }
                ui.label(RichText::new(tr("Everybody who joins can change the whole map.", "Каждый подключившийся может изменить всю карту.")).small().color(pal().text_dim));
                match &*h.tunnel.lock().unwrap_or_else(|e| e.into_inner()) {
                    TunnelState::Off => {}
                    TunnelState::Starting => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(tr("Opening the Cloudflare tunnel… (fetched the first time)", "Открывается туннель Cloudflare… (в первый раз скачивается)"));
                        });
                    }
                    t @ TunnelState::Up(_) => match t.url() {
                        Some(u) => copy_row(ui, &u, tr("internet", "интернет")),
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr("Waiting for Cloudflare's address…", "Ожидание адреса от Cloudflare…"));
                            });
                        }
                    },
                    TunnelState::Failed => {
                        ui.colored_label(pal().warn, tr("The Cloudflare tunnel could not be opened (no cloudflared, or no internet). The LAN addresses still work.", "Не удалось открыть туннель Cloudflare (нет cloudflared или интернета). Адреса в локальной сети работают."));
                    }
                }
            }
            None => {
                ui.label(if l.linked() { tr("You joined this map. It is kept on your computer too: when you leave you can go on with it alone.", "You joined this map. It is kept on your computer too: when you leave you can go on with it alone.") } else { tr("You joined this map. The host saves it.", "Вы подключены к этой карте. Сохраняет её хост.") });
            }
        }
        ui.label(RichText::new(if settled { tr("Everything of yours is with the others", "Все ваши правки у остальных") } else { tr("Sending your edits…", "Отправка ваших правок…") }).small().color(pal().text_dim));
        if let Some(s) = &l.share {
            again = files(ui, &s.status, c.mods, l.map.mods || l.hosting.is_some());
        }
        ui.separator();
        ui.label(format!("{} ({})", tr("In the session", "В сессии"), l.peers.len()));
        for p in &l.peers {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 30.0), egui::Sense::hover());
                presence::badge(ui.painter(), r.center(), 12.0, p);
                let seen = l.seen.get(&p.id).map(|s| &s.0);
                ui.vertical(|ui| {
                    // (names and chat are shown as plain text)
                    ui.label(RichText::new(&p.name).strong().size(14.0));
                    let what = if p.id == l.you.id { tr("You", "You").to_string() } else { seen.map(presence::doing).unwrap_or_else(|| tr("Away for now", "Away for now").into()) };
                    ui.label(RichText::new(what).small().color(pal().text_dim));
                });
                if p.id == l.you.id { return }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut on = follow == Some(p.id);
                    if ui.toggle_value(&mut on, tr("Follow", "Follow")).on_hover_text(tr("Your view goes where theirs goes, until you move it", "Your view goes where theirs goes, until you move it")).changed() { follow = on.then_some(p.id) }
                    if ui.add_enabled(seen.is_some(), egui::Button::new(tr("Go to them", "Go to them"))).clicked() { go = Some(p.id) }
                });
            });
        }
        ui.separator();
        egui::ScrollArea::vertical().max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
            for (who, text) in &l.chat {
                let p = l.peers.iter().find(|p| p.id == *who);
                let color = p.map(|p| Color32::from_rgb(p.color[0], p.color[1], p.color[2])).unwrap_or(pal().text_dim);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(p.map(|p| p.name.as_str()).unwrap_or("?")).color(color).strong());
                    ui.label(text);
                });
            }
        });
    }
    c.follow = follow;
    if go.is_some() { c.look_at = go }
    if let (true, Some(r)) = (again, roots) { c.files_again(r) }
    let r = ui.add(egui::TextEdit::singleline(&mut c.say).char_limit(500).hint_text(tr("Say something…", "Написать…")).desired_width(f32::INFINITY));
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        c.say();
        r.request_focus();
    }
    ui.separator();
    if c.is_leaving() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr("Saving the map here before leaving…", "Saving the map here before leaving…"));
        });
        return;
    }
    if ui.button(icons::labelled(Icon::Logout, tr("Leave", "Выйти"))).clicked() {
        leave = true;
    }
    if leave {
        c.leave(ed);
    }
}

/// How the streets, buildings and pictures the map uses stand (`here`, `there`: the mods' objects
/// are passed on by this editor and by the host). Whether all of it is to be asked for anew.
fn files(ui: &mut egui::Ui, s: &crate::collab::share::Status, here: bool, there: bool) -> bool {
    let mut again = false;
    if s.left > 0 || s.asking > 0 {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr("Bringing the streets, buildings and pictures of the map: {n} files to go", "Bringing the streets, buildings and pictures of the map: {n} files to go").replace("{n}", &s.left.to_string()));
        });
        ui.add(egui::ProgressBar::new(s.came as f32 / (s.came + s.left).max(1) as f32).desired_height(6.0));
        ui.label(RichText::new(tr("You can work meanwhile: what comes shows up by itself.", "You can work meanwhile: what comes shows up by itself.")).small().color(pal().text_dim));
    } else {
        ui.label(RichText::new(tr("The streets, buildings and stops made here are the same for everybody ({in} files came, {out} went)", "The streets, buildings and stops made here are the same for everybody ({in} files came, {out} went)").replace("{in}", &s.came.to_string()).replace("{out}", &s.went.to_string())).small().color(pal().text_dim));
    }
    if s.mods_left > 0 {
        ui.label(RichText::new(tr("Bringing objects of mods you have not installed, a little at a time: {n} to go", "Bringing objects of mods you have not installed, a little at a time: {n} to go").replace("{n}", &s.mods_left.to_string())).small().color(pal().text_dim));
    }
    if s.mods_came + s.mods_went > 0 {
        ui.label(RichText::new(tr("Objects of mods: {in} came, {out} went", "Objects of mods: {in} came, {out} went").replace("{in}", &s.mods_came.to_string()).replace("{out}", &s.mods_went.to_string())).small().color(pal().text_dim));
    }
    if let Some((n, dir)) = &s.aside {
        ui.label(RichText::new(tr("{n} of your files had the name of one of the host's and were different: yours are kept in", "{n} of your files had the name of one of the host's and were different: yours are kept in").replace("{n}", &n.to_string())).small().color(pal().text_dim));
        ui.label(RichText::new(dir.display().to_string()).small().color(pal().text_dim));
    }
    if !s.missing.is_empty() && s.mods_left + s.left + s.asking == 0 {
        // (what the program makes, and what comes with mods: each lacks for another reason)
        let own = s.missing.iter().filter(|m| openmapper_collab::files::allowed(m)).count();
        let mods = s.missing.len() - own;
        if own > 0 {
            ui.colored_label(pal().warn, tr("Junctions, streets or buildings made here whose files nobody has: {n}. Junctions are made again by the host for their streets, in a moment", "Junctions, streets or buildings made here whose files nobody has: {n}. Junctions are made again by the host for their streets, in a moment").replace("{n}", &own.to_string()));
        }
        if mods > 0 {
            let why = if !here {
                tr("You have passing on the mods' objects turned off: leave, tick it and come back", "You have passing on the mods' objects turned off: leave, tick it and come back")
            } else if !there {
                tr("The host has passing on the mods' objects turned off: they have to tick it and host again", "The host has passing on the mods' objects turned off: they have to tick it and host again")
            } else {
                tr("Nobody in the session has them: they are of a mod to be installed, or of OMSI 2 itself", "Nobody in the session has them: they are of a mod to be installed, or of OMSI 2 itself")
            };
            ui.colored_label(pal().warn, format!("{} {why}", tr("Objects of mods that are not on this computer: {n}.", "Objects of mods that are not on this computer: {n}.").replace("{n}", &mods.to_string())));
        }
        egui::CollapsingHeader::new(tr("Which ones", "Which ones")).id_salt("collab missing").show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("collab missing list").max_height(140.0).show(ui, |ui| {
                for m in &s.missing {
                    ui.label(RichText::new(m).small());
                }
            });
            if icons::small(ui, Icon::Copy, tr("Copy", "Копировать")).clicked() {
                ui.ctx().copy_text(s.missing.join("\n"));
            }
        });
    }
    if ui.small_button(icons::labelled(Icon::Refresh, tr("Ask again for what is missing", "Ask again for what is missing"))).on_hover_text(tr("Goes through all the files of the map anew. What is here already is not fetched again", "Goes through all the files of the map anew. What is here already is not fetched again")).clicked() { again = true }
    again
}

fn copy_row(ui: &mut egui::Ui, text: &str, what: &str) {
    ui.horizontal(|ui| {
        ui.monospace(text);
        ui.label(RichText::new(what).small().color(pal().text_dim));
        if icons::small(ui, Icon::Copy, tr("Copy", "Копировать")).clicked() {
            ui.ctx().copy_text(text.to_string());
        }
    });
}
