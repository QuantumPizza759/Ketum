#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod lang;
mod vault;

use eframe::egui::{self, TextEdit};
use std::{path::PathBuf, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use lang::Lang;
use vault::*;
use zeroize::{Zeroize, Zeroizing};

#[derive(PartialEq)]
enum Filter { All, Fav, Otp }

struct App {
    lang: Lang,
    path: PathBuf, vault: Option<Vault>,
    pw: Zeroizing<String>, pw2: Zeroizing<String>, copied: Zeroizing<String>,
    msg: String, fails: u32, wait: Instant, last: Instant,
    search: String, filter: Filter, selected: Option<usize>,
    edit: Option<(Option<usize>, Entry)>,
    show: bool, settings_open: bool, confirm_del: bool,
}

fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into())).join("SifreKasasi")
}

fn clear_if(text: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        if c.get_text().map_or(false, |x| x == text) { let _ = c.clear(); }
    }
}

fn copy(text: &str, secs: u64) -> Result<(), arboard::Error> {
    let mut c = arboard::Clipboard::new()?;
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        c.set().exclude_from_cloud().exclude_from_history().text(text)?;
    }
    #[cfg(not(windows))]
    c.set_text(text)?;
    if secs > 0 {
        let t = Zeroizing::new(text.to_owned());
        std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(secs)); clear_if(&t); });
    }
    Ok(())
}

fn lang_combo(ui: &mut egui::Ui, lang: &Lang) -> Option<String> {
    let mut code = lang.code.clone();
    egui::ComboBox::from_id_salt("dil")
        .selected_text(lang.list.iter().find(|x| x.0 == code).map_or(code.as_str(), |x| x.1.as_str()).to_owned())
        .show_ui(ui, |ui| {
            for (c, name) in &lang.list { ui.selectable_value(&mut code, c.clone(), name); }
        });
    (code != lang.code).then_some(code)
}

fn copy_btn(ui: &mut egui::Ui, lang: &Lang, text: &str, secs: u64, msg: &mut String, copied: &mut Zeroizing<String>) {
    if ui.button(lang.t("Kopyala")).clicked() {
        match copy(text, secs) {
            Ok(()) => { *copied = Zeroizing::new(text.into()); *msg = "Kopyalandı".into(); }
            Err(e) => *msg = s(e),
        }
    }
}

fn qr_clipboard() -> Res<String> {
    let mut c = arboard::Clipboard::new().map_err(s)?;
    let img = c.get_image().map_err(s)?;
    let url = qr(img.width, img.height, &img.bytes)?;
    let _ = c.clear(); // gizli anahtarı içeren görüntü panoda kalmasın
    Ok(url)
}

fn qr_file(path: PathBuf) -> Res<String> {
    let img = image::open(path).map_err(s)?.to_rgba8();
    qr(img.width() as usize, img.height() as usize, img.as_raw())
}

impl App {
    fn new() -> Self {
        let path = std::fs::read_to_string(dir().join("son_kasa.txt"))
            .map(PathBuf::from).unwrap_or_else(|_| dir().join("vault.db"));
        Self {
            lang: Lang::load(dir()),
            path, vault: None, pw: Default::default(), pw2: Default::default(), copied: Default::default(),
            msg: String::new(), fails: 0, wait: Instant::now(), last: Instant::now(),
            search: String::new(), filter: Filter::All, selected: None, edit: None,
            show: false, settings_open: false, confirm_del: false,
        }
    }

    fn set_path(&mut self, p: PathBuf) {
        let _ = std::fs::create_dir_all(dir());
        let _ = std::fs::write(dir().join("son_kasa.txt"), p.to_string_lossy().as_bytes());
        self.path = p;
        self.msg.clear();
    }

    fn lock(&mut self, ctx: &egui::Context) {
        clear_if(&self.copied);
        self.copied.zeroize();
        self.pw.zeroize();
        self.pw2.zeroize();
        self.vault = None;
        self.edit = None;
        self.selected = None;
        self.search.clear();
        self.show = false;
        self.settings_open = false;
        ctx.memory_mut(|m| *m = Default::default()); // metin kutusu geçmişini de sil
    }

    fn unlock(&mut self, new: bool) {
        if new && (self.pw.chars().count() < 12 || *self.pw != *self.pw2) {
            self.msg = "Parolalar aynı ve en az 12 karakter olmalı".into();
            return;
        }
        let r = if new { Vault::create(self.path.clone(), &self.pw) }
                else { Vault::open(self.path.clone(), &self.pw) };
        match r {
            Ok(v) => { self.vault = Some(v); self.fails = 0; self.msg.clear(); self.last = Instant::now(); }
            Err(e) => {
                self.fails += 1;
                self.wait = Instant::now() + Duration::from_secs(1 << self.fails.min(5));
                self.msg = e;
            }
        }
        self.pw.zeroize();
        self.pw2.zeroize();
    }

    fn lock_ui(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.heading(format!("🔒 {}", self.lang.t("Şifre Kasası")));
            ui.label(self.path.display().to_string());
            let new = !self.path.exists();
            ui.add(TextEdit::singleline(&mut *self.pw).password(true).hint_text(self.lang.t("Ana parola")));
            if new {
                ui.add(TextEdit::singleline(&mut *self.pw2).password(true).hint_text(self.lang.t("Ana parola (tekrar)")));
                ui.label(self.lang.t("Yeni kasa: parola unutulursa veriler kurtarılamaz."));
            }
            let left = self.wait.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u64;
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            let label = self.lang.t(if new { "Kasa oluştur" } else { "Kilidi aç" });
            let clicked = ui.add_enabled(left == 0, egui::Button::new(label)).clicked();
            if left == 0 && (clicked || enter) { self.unlock(new); }
            if left > 0 { ui.label(self.lang.t("{n} sn bekleyin").replace("{n}", &left.to_string())); }
            ui.add_space(12.0);
            if ui.button(self.lang.t("Var olan kasayı seç…")).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter(self.lang.t("Kasa"), &["db"]).pick_file() { self.set_path(p); }
            }
            if ui.button(self.lang.t("Yeni kasa dosyası…")).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter(self.lang.t("Kasa"), &["db"]).set_file_name("kasa.db").save_file() {
                    self.set_path(p);
                }
            }
            if let Some(c) = lang_combo(ui, &self.lang) { self.lang.set(&c); }
            ui.label(self.lang.t(&self.msg));
        });
    }

    fn main_ui(&mut self, ctx: &egui::Context) {
        let Some(v) = &mut self.vault else { return };
        let (mut lock, mut dirty) = (false, false);

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.search).hint_text(self.lang.t("Ara…")).desired_width(160.0));
                ui.selectable_value(&mut self.filter, Filter::All, self.lang.t("Tümü"));
                ui.selectable_value(&mut self.filter, Filter::Fav, self.lang.t("★ Favoriler"));
                ui.selectable_value(&mut self.filter, Filter::Otp, self.lang.t("2FA"));
                if ui.button(self.lang.t("+ Yeni")).clicked() {
                    self.edit = Some((None, Entry::default()));
                    self.settings_open = false;
                    self.show = false;
                }
                if ui.button(self.lang.t("Ayarlar")).clicked() { self.settings_open = !self.settings_open; }
                if ui.button(self.lang.t("Kilitle")).clicked() { lock = true; }
                ui.label(self.lang.t(&self.msg));
            });
        });

        egui::SidePanel::left("list").default_width(220.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let q = self.search.to_lowercase();
                for (i, e) in v.data.entries.iter().enumerate() {
                    let hit = format!("{} {} {}", e.title, e.user, e.url).to_lowercase().contains(&q);
                    let pass = match self.filter { Filter::All => true, Filter::Fav => e.fav, Filter::Otp => !e.otp.is_empty() };
                    if !hit || !pass { continue; }
                    let text = format!("{}{}{}\n{}", if e.fav { "★ " } else { "" }, e.title,
                        if e.otp.is_empty() { "" } else { "  [2FA]" }, e.user);
                    if ui.selectable_label(self.selected == Some(i), text).clicked() {
                        self.selected = Some(i);
                        self.edit = None;
                        self.show = false;
                        self.confirm_del = false;
                        self.settings_open = false;
                    }
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if self.settings_open {
                    let st = &mut v.data.settings;
                    ui.heading(self.lang.t("Ayarlar"));
                    ui.horizontal(|ui| {
                        ui.label("Dil / Language");
                        if let Some(c) = lang_combo(ui, &self.lang) { self.lang.set(&c); }
                    });
                    dirty |= ui.add(egui::Slider::new(&mut st.lock_secs, 30..=900).text(self.lang.t("Otomatik kilit (sn)"))).changed();
                    dirty |= ui.checkbox(&mut st.lock_on_min, self.lang.t("Küçültünce kilitle")).changed();
                    dirty |= ui.add(egui::Slider::new(&mut st.clip_secs, 0..=120).text(self.lang.t("Pano temizleme (sn, 0: kapalı)"))).changed();
                    dirty |= ui.checkbox(&mut st.dark, self.lang.t("Koyu tema")).changed();
                    ui.separator();
                    dirty |= ui.add(egui::Slider::new(&mut st.len, 8..=64).text(self.lang.t("Parola uzunluğu"))).changed();
                    dirty |= ui.checkbox(&mut st.upper, self.lang.t("Büyük harf")).changed();
                    dirty |= ui.checkbox(&mut st.digits, self.lang.t("Rakam")).changed();
                    dirty |= ui.checkbox(&mut st.symbols, self.lang.t("Özel karakter")).changed();
                    ui.separator();
                    ui.label(v.path.display().to_string());
                    ui.label(self.lang.t("Başka kasa için önce kilitleyin."));
                    if ui.button(self.lang.t("Şifreli yedek al…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_file_name("kasa-yedek.db").save_file() {
                            self.msg = v.backup(&p).map_or_else(|e| e, |_| "Yedek alındı".into());
                        }
                    }
                    if ui.button(self.lang.t("Yedekten geri yükle…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(self.lang.t("Kasa"), &["db"]).pick_file() {
                            match v.restore(&p) {
                                Ok(()) => { lock = true; self.msg = "Yüklendi; yedeğin parolasıyla açın".into(); }
                                Err(e) => self.msg = e,
                            }
                        }
                    }
                } else if let Some((idx, e)) = &mut self.edit {
                    let (mut save, mut cancel) = (false, false);
                    let hide = !self.show;
                    ui.heading(self.lang.t("Kayıt"));
                    ui.add(TextEdit::singleline(&mut e.title).hint_text(self.lang.t("Başlık")));
                    ui.add(TextEdit::singleline(&mut e.user).hint_text(self.lang.t("Kullanıcı adı")));
                    ui.horizontal(|ui| {
                        ui.add(TextEdit::singleline(&mut e.pass).password(hide).hint_text(self.lang.t("Parola")));
                        if ui.button(self.lang.t("Üret")).clicked() { e.pass = generate(&v.data.settings); }
                    });
                    ui.checkbox(&mut self.show, self.lang.t("Hassas alanları göster"));
                    ui.add(TextEdit::singleline(&mut e.url).hint_text(self.lang.t("URL")));
                    ui.add(TextEdit::multiline(&mut e.note).hint_text(self.lang.t("Not")));
                    ui.separator();
                    ui.add(TextEdit::singleline(&mut e.otp).password(hide).hint_text(self.lang.t("2FA anahtarı veya otpauth://")));
                    ui.horizontal(|ui| {
                        let mut found = None;
                        if ui.button(self.lang.t("Panodan QR oku")).clicked() { found = Some(qr_clipboard()); }
                        if ui.button(self.lang.t("Görselden QR oku")).clicked() {
                            found = rfd::FileDialog::new().add_filter(self.lang.t("Görsel"), &["png", "jpg", "jpeg", "bmp"])
                                .pick_file().map(qr_file);
                        }
                        match found {
                            Some(Ok(url)) => {
                                if let Ok(t) = parse_otp(&url) {
                                    if e.title.is_empty() { e.title = t.issuer.clone().unwrap_or_default(); }
                                    if e.user.is_empty() { e.user = t.account_name.clone(); }
                                }
                                e.otp = url;
                                self.msg = "QR okundu".into();
                            }
                            Some(Err(err)) => self.msg = err,
                            None => {}
                        }
                    });
                    if self.show { ui.add(TextEdit::multiline(&mut e.codes).hint_text(self.lang.t("Yedek (kurtarma) kodları"))); }
                    ui.horizontal(|ui| {
                        save = ui.button(self.lang.t("Kaydet")).clicked();
                        cancel = ui.button(self.lang.t("Vazgeç")).clicked();
                    });
                    let idx = *idx;
                    if save {
                        match (!e.otp.trim().is_empty()).then(|| parse_otp(&e.otp)) {
                            Some(Err(err)) => self.msg = err,
                            _ => {
                                let mut new = e.clone();
                                if new.title.is_empty() { new.title = self.lang.t("(adsız)").into(); }
                                match idx {
                                    Some(i) => { v.data.entries[i] = new; self.selected = Some(i); }
                                    None => { v.data.entries.push(new); self.selected = Some(v.data.entries.len() - 1); }
                                }
                                dirty = true;
                                cancel = true;
                            }
                        }
                    }
                    if cancel { self.edit = None; self.show = false; }
                } else if let Some(i) = self.selected {
                    let secs = v.data.settings.clip_secs;
                    let mut delete = false;
                    let e = &mut v.data.entries[i];
                    ui.heading(&e.title);
                    ui.horizontal(|ui| {
                        ui.label(format!("{}: {}", self.lang.t("Kullanıcı"), e.user));
                        copy_btn(ui, &self.lang, &e.user, secs, &mut self.msg, &mut self.copied);
                    });
                    ui.horizontal(|ui| {
                        ui.label(format!("{}: {}", self.lang.t("Parola"), if self.show { e.pass.as_str() } else { "••••••••" }));
                        ui.toggle_value(&mut self.show, self.lang.t("Göster"));
                        copy_btn(ui, &self.lang, &e.pass, secs, &mut self.msg, &mut self.copied);
                    });
                    ui.label(&e.url);
                    ui.label(&e.note);
                    if !e.otp.is_empty() {
                        match parse_otp(&e.otp) {
                            Ok(t) => {
                                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                                let left = t.step - now % t.step;
                                let code = t.generate(now);
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.heading(&code);
                                    copy_btn(ui, &self.lang, &code, secs, &mut self.msg, &mut self.copied);
                                });
                                ui.add(egui::ProgressBar::new(left as f32 / t.step as f32)
                                    .desired_width(200.0).text(self.lang.t("{n} sn").replace("{n}", &left.to_string())));
                            }
                            Err(err) => { ui.label(self.lang.t(&err)); }
                        }
                    }
                    if self.show && !e.codes.is_empty() { ui.label(format!("{}:\n{}", self.lang.t("Yedek kodlar"), e.codes)); }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(self.lang.t("Düzenle")).clicked() { self.edit = Some((Some(i), e.clone())); self.show = false; }
                        if ui.button(self.lang.t(if e.fav { "Favoriden çıkar" } else { "Favorile" })).clicked() { e.fav = !e.fav; dirty = true; }
                        let label = self.lang.t(if self.confirm_del { "Emin misin? Sil" } else { "Sil" });
                        if ui.button(label).clicked() {
                            delete = self.confirm_del;
                            self.confirm_del = !self.confirm_del;
                        }
                    });
                    if delete {
                        v.data.entries.remove(i);
                        self.selected = None;
                        dirty = true;
                    }
                }
            });
        });

        if dirty {
            if let Err(e) = v.save() { self.msg = format!("{}: {}", self.lang.t("KAYDEDİLEMEDİ"), self.lang.t(&e)); }
        }
        if lock { self.lock(ctx); }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let expired = self.vault.as_ref().map(|v| {
            let st = &v.data.settings;
            ctx.set_visuals(if st.dark { egui::Visuals::dark() } else { egui::Visuals::light() });
            let minimized = st.lock_on_min && ctx.input(|i| i.viewport().minimized == Some(true));
            minimized || self.last.elapsed().as_secs() >= st.lock_secs
        });
        if expired == Some(true) { self.lock(ctx); }
        if ctx.input(|i| !i.events.is_empty()) { self.last = Instant::now(); }

        if self.vault.is_some() {
            self.main_ui(ctx);
        } else {
            egui::CentralPanel::default().show(ctx, |ui| self.lock_ui(ui));
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        clear_if(&self.copied);
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([780.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("Şifre Kasası", options, Box::new(|_| Ok(Box::new(App::new()))))
}
