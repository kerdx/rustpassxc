mod icons;
mod theme;

use eframe::egui;
use rustpassxc::generator::{self, Recipe, Strength};
use rustpassxc::settings::{self, Settings};
use rustpassxc::vault::{self, build_vault, vault_format, vault_status, DeleteOutcome, OtpView, Secret, Vault};
use theme::Theme;

const INTER: &[u8] = include_bytes!("../assets/fonts/Inter[opsz,wght].ttf");
const SERIF: &[u8] = include_bytes!("../assets/fonts/InstrumentSerif-Regular.ttf");
const MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono[wght].ttf");

/// Cosa abbiamo messo negli appunti, e quando va tolto.
struct Clip {
    value: Secret,
    deadline: f64,
}

/// Quale campo della voce selezionata finisce negli appunti.
#[derive(Clone, Copy)]
enum CopyField {
    User,
    Password,
    Url,
    Otp,
}

enum Screen {
    Locked {
        path: String,
        password: Secret,
        error: Option<String>,
    },
    Open(Vault),
}

struct App {
    dark: bool,
    screen: Screen,
    keyfile: Option<String>,
    clip: Option<Clip>,
    flash: Option<(String, f64)>,
    query: String,
    focus_search: bool,
    /// Campo che deve prendere il fuoco al prossimo frame (dopo "Nuova voce").
    focus_field: Option<&'static str>,
    /// La password è in chiaro nell'inspector?
    reveal: bool,
    /// Stiamo chiedendo conferma prima di cancellare la voce selezionata?
    confirm_delete: bool,
    /// Conferma prima di svuotare il cestino.
    confirm_empty: bool,
    /// Gruppo su cui è filtrata la lista; `None` vuol dire tutti.
    group_filter: Option<String>,
    /// Stiamo modificando il link del codice a scadenza?
    otp_edit: bool,
    /// Secondi di inattività prima del blocco: 0 lo disattiva.
    idle_secs: f64,
    /// Ultimo istante in cui è arrivato un evento (tasto, click, movimento).
    last_activity: f64,
    /// Il timer dell'inattività va ripartito al prossimo frame (dopo uno sblocco).
    reset_idle: bool,
    /// In attesa del file scelto dal selettore di sistema.
    picker: Option<std::sync::mpsc::Receiver<String>>,
    /// Lo stesso, per il file chiave: sono due dialoghi diversi.
    key_picker: Option<std::sync::mpsc::Receiver<String>>,
    /// Quello che l'app ricorda tra un avvio e l'altro.
    settings: Settings,
    config_path: std::path::PathBuf,
    /// Formato e KDF dell'ultimo database aperto: sulla schermata di sblocco
    /// non si può leggere l'intestazione senza la password, ma se lo sappiamo lo diciamo.
    known_format: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let dark = std::env::var("RP_THEME").map(|v| v != "light").unwrap_or(true);
        let config_path = settings::config_path();
        let loaded = Settings::load(&config_path);
        // le variabili d'ambiente vincono sul file: gli script di prova non cambiano
        // senza nessuna indicazione si parte da un campo vuoto, non da un nome
        // di file inventato che poi non esiste
        let path = std::env::var("RP_DB")
            .ok()
            .or_else(|| loaded.last_database.clone())
            .unwrap_or_default();
        let keyfile = std::env::var("RP_KEYFILE").ok().or_else(|| loaded.last_keyfile.clone());
        let password = std::env::var("RP_PW").unwrap_or_default();

        let mut app = App {
            dark,
            keyfile,
            clip: None,
            flash: None,
            query: std::env::var("RP_QUERY").unwrap_or_default(),
            focus_search: false,
            focus_field: None,
            reveal: std::env::var("RP_REVEAL").is_ok(),
            confirm_delete: std::env::var("RP_CONFIRM").is_ok(),
            confirm_empty: std::env::var("RP_EMPTY").is_ok(),
            group_filter: std::env::var("RP_GROUP").ok().filter(|g| !g.is_empty()),
            otp_edit: std::env::var("RP_OTP_EDIT").is_ok(),
            idle_secs: std::env::var("RP_IDLE")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .or_else(|| loaded.lock_seconds.map(|s| s as f64))
                .unwrap_or(300.0),
            picker: None,
            key_picker: None,
            settings: loaded,
            config_path,
            last_activity: 0.0,
            reset_idle: false,
            known_format: None,
            screen: Screen::Locked { path: path.clone(), password: Secret::new(password), error: None },
        };
        // Comodità di sviluppo: se RP_PW è impostata, prova ad aprire subito.
        if std::env::var("RP_PW").is_ok() {
            app.try_unlock(&cc.egui_ctx);
        }
        app
    }

    /// Copia negli appunti e programma la rimozione dopo 30 secondi.
    /// Alla scadenza svuota solo se il contenuto è ancora il nostro.
    fn copy(&mut self, ctx: &egui::Context, what: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        let ok = arboard::Clipboard::new()
            .and_then(|mut c| c.set_text(value.to_owned()))
            .is_ok();
        if ok {
            let now = ctx.input(|i| i.time);
            self.clip = Some(Clip { value: Secret::new(value), deadline: now + 30.0 });
            self.flash = Some((format!("{what} negli appunti · sparisce tra 30s"), now + 2.5));
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        } else {
            let now = ctx.input(|i| i.time);
            self.flash = Some(("appunti non disponibili".to_owned(), now + 3.0));
        }
    }

    fn tick_clipboard(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if let Some(c) = &self.clip {
            if now >= c.deadline {
                clear_clipboard_if_ours(c.value.expose());
                self.clip = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        if let Some((_, until)) = &self.flash {
            if now >= *until {
                self.flash = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
    }

    /// Indici delle voci che corrispondono alla ricerca, nell'ordine del database.
    fn visible(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        match &self.screen {
            Screen::Open(v) => v
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    self.group_filter.as_ref().map_or(true, |g| &e.group == g)
                        && (q.is_empty()
                        || e.title.to_lowercase().contains(&q)
                        || e.user.to_lowercase().contains(&q)
                        || e.url.to_lowercase().contains(&q)
                        || e.group.to_lowercase().contains(&q))
                })
                .map(|(i, _)| i)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let visible = self.visible();
        if visible.is_empty() {
            return;
        }
        let mut moved = false;
        if let Screen::Open(v) = &mut self.screen {
            let pos = visible.iter().position(|i| *i == v.selected).unwrap_or(0) as isize;
            let next = (pos + delta).clamp(0, visible.len() as isize - 1) as usize;
            if v.selected != visible[next] {
                v.selected = visible[next];
                moved = true;
            }
        }
        if moved {
            self.reveal = false;
            self.confirm_delete = false;
            self.otp_edit = false;
        }
    }

    /// Copia un campo della voce selezionata, con la stessa scadenza di 30 s
    /// di ogni altra copia. Il codice a scadenza viene copiato senza spazi.
    fn copy_selected(&mut self, ctx: &egui::Context, what: CopyField) {
        let now = vault::now_secs();
        let value = match &self.screen {
            Screen::Open(v) => v.entries.get(v.selected).map(|e| {
                let (label, value) = match what {
                    CopyField::User => ("Utente", e.user.clone()),
                    CopyField::Password => ("Password", e.password.expose().to_owned()),
                    CopyField::Url => ("Url", e.url.clone()),
                    CopyField::Otp => (
                        "Codice",
                        vault::otp_from_raw(e.otp_url.expose(), now).map(|o| o.code).unwrap_or_default(),
                    ),
                };
                (format!("{label} di {}", e.name()), value)
            }),
            _ => None,
        };
        if let Some((label, value)) = value {
            self.copy(ctx, &label, &value);
        }
    }

    /// Duplica la voce selezionata e mette il fuoco sul titolo della copia.
    fn duplicate_selected(&mut self) {
        let mut made = false;
        if let Screen::Open(v) = &mut self.screen {
            if let Some(id) = v.entries.get(v.selected).map(|e| e.id) {
                made = v.duplicate(id).is_some();
            }
        }
        if made {
            self.reveal = false;
            self.confirm_delete = false;
            self.otp_edit = false;
            self.focus_field = Some("TITLE");
        }
    }

    /// Toglie la voce selezionata dal cestino e dice in che gruppo è tornata.
    fn restore_selected(&mut self, ctx: &egui::Context) {
        let mut group = None;
        if let Screen::Open(v) = &mut self.screen {
            if let Some(id) = v.entries.get(v.selected).map(|e| e.id) {
                group = v.restore(id);
            }
        }
        let now = ctx.input(|i| i.time);
        if let Some(name) = group {
            // il filtro potrebbe essere proprio il cestino: la voce non sparirebbe
            self.group_filter = None;
            self.confirm_delete = false;
            let where_to = if name.trim().is_empty() { "radice" } else { name.as_str() };
            self.flash = Some((format!("voce ripristinata in {where_to}"), now + 4.0));
            ctx.request_repaint();
        }
    }

    /// Quanto manca al blocco automatico, e se è ora di allarmarsi.
    fn idle_label(&self, now: f64) -> (String, bool) {
        if self.idle_secs <= 0.0 {
            return (String::new(), false);
        }
        let left = (self.idle_secs - (now - self.last_activity)).max(0.0) as u64;
        (format!("blocco {:02}:{:02}", left / 60, left % 60), left <= 10)
    }

    /// Apre il selettore di file di sistema in un thread separato: il dialogo è
    /// una finestra sua, e l'interfaccia continua a ridisegnarsi mentre è aperto.
    fn pick_database(&mut self, ctx: &egui::Context) {
        if self.picker.is_some() {
            return;
        }
        let start = match &self.screen {
            Screen::Locked { path, .. } => {
                let p = std::path::Path::new(path.trim());
                p.parent().filter(|d| !d.as_os_str().is_empty()).map(|d| d.to_path_buf())
            }
            _ => None,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new().add_filter("KeePass", &["kdbx", "kdb"]);
            if let Some(dir) = start {
                dialog = dialog.set_directory(dir);
            }
            if let Some(scelto) = dialog.pick_file() {
                let _ = tx.send(scelto.to_string_lossy().to_string());
            }
            // la finestra deve ridisegnarsi anche se l'utente ha annullato
            thread_ctx.request_repaint();
        });
        self.picker = Some(rx);
    }

    /// Sceglie il file chiave: nessun filtro, perché una chiave può avere
    /// qualsiasi nome. Il dialogo vive in un thread suo, come per il database.
    fn pick_keyfile(&mut self, ctx: &egui::Context) {
        if self.key_picker.is_some() {
            return;
        }
        let start = self
            .keyfile
            .as_deref()
            .map(std::path::Path::new)
            .and_then(|p| p.parent())
            .filter(|d| !d.as_os_str().is_empty())
            .map(|d| d.to_path_buf());
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new();
            if let Some(dir) = start {
                dialog = dialog.set_directory(dir);
            }
            if let Some(scelto) = dialog.pick_file() {
                let _ = tx.send(scelto.to_string_lossy().to_string());
            }
            thread_ctx.request_repaint();
        });
        self.key_picker = Some(rx);
    }

    /// Raccoglie il file scelto, quando arriva.
    fn poll_picker(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.picker.take() {
            match rx.try_recv() {
                Ok(path) => {
                    if let Screen::Locked { path: campo, .. } = &mut self.screen {
                        *campo = path;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.picker = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        if let Some(rx) = self.key_picker.take() {
            match rx.try_recv() {
                Ok(path) => self.keyfile = Some(path),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.key_picker = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
    }

    /// Blocca il database. Prima salva se ci sono modifiche: perdere lavoro
    /// perché è scaduto un timer sarebbe inaccettabile.
    fn lock(&mut self, ctx: &egui::Context) {
        let flushed = match &mut self.screen {
            Screen::Open(v) => v.flush(),
            _ => Ok(false),
        };
        match flushed {
            Ok(true) => {
                let now = ctx.input(|i| i.time);
                self.flash = Some(("salvato prima di bloccare".to_owned(), now + 3.0));
            }
            Ok(false) => {}
            Err(e) => {
                // se non si riesce a salvare non si blocca: perderebbe le modifiche
                let now = ctx.input(|i| i.time);
                self.flash = Some((format!("non blocco: {e}"), now + 6.0));
                return;
            }
        }
        let path = match &self.screen {
            Screen::Open(v) => v.path.clone(),
            _ => return,
        };
        if let Some(c) = self.clip.take() {
            clear_clipboard_if_ours(c.value.expose());
        }
        self.screen = Screen::Locked { path, password: Secret::new(""), error: None };
        self.query.clear();
        self.group_filter = None;
        self.reveal = false;
        self.confirm_delete = false;
        self.confirm_empty = false;
        self.otp_edit = false;
        self.focus_field = None;
        self.flash = None;
        // egui conserva il testo dei campi per l'annullamento: qui sparisce,
        // altrimenti la password digitata resterebbe in memoria dopo il blocco
        ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
    }

    /// Chiude la modifica del codice e normalizza quello che è stato incollato:
    /// un segreto base32 nudo diventa il link otpauth che il motore sa leggere.
    fn close_otp_edit(&mut self) {
        self.otp_edit = false;
        if let Screen::Open(v) = &mut self.screen {
            if let Some(e) = v.entries.get_mut(v.selected) {
                let label = e.name().to_owned();
                let normalized = vault::normalize_otp_input(e.otp_url.expose(), &label);
                if normalized != e.otp_url.expose() {
                    e.otp_url = Secret::new(normalized);
                    v.dirty = true;
                }
            }
        }
    }

    fn delete_selected(&mut self, ctx: &egui::Context) {
        let target = match &self.screen {
            Screen::Open(v) => v.entries.get(v.selected).map(|e| (e.id, e.name().to_owned())),
            _ => None,
        };
        let Some((id, name)) = target else {
            return;
        };
        let outcome = match &mut self.screen {
            Screen::Open(v) => v.delete(id),
            _ => return,
        };
        let now = ctx.input(|i| i.time);
        let msg = match outcome {
            DeleteOutcome::InBin => format!("«{name}» nel cestino · Ctrl S salva"),
            DeleteOutcome::Removed => format!("«{name}» eliminata dal database · Ctrl S salva"),
        };
        self.flash = Some((msg, now + 4.0));
        self.confirm_delete = false;
        self.reveal = false;
        ctx.request_repaint();
    }

    /// Scrive su disco e riporta l'esito nella barra di stato.
    fn save(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let outcome = match &mut self.screen {
            Screen::Open(v) => {
                let name = std::path::Path::new(&v.path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "database".to_owned());
                v.save().map(|note| match note {
                    Some(note) => format!("salvato in {name} · {note} · copia in {name}.kdbx.bak"),
                    None => format!("salvato in {name}"),
                })
            }
            _ => Ok(String::new()),
        };
        match outcome {
            Ok(msg) if !msg.is_empty() => self.flash = Some((msg, now + 4.0)),
            Ok(_) => {}
            Err(e) => self.flash = Some((e, now + 6.0)),
        }
        ctx.request_repaint();
    }

    /// Aggiunge una voce vuota e porta il cursore sul titolo.
    fn new_entry(&mut self) {
        let added = match &mut self.screen {
            Screen::Open(v) => {
                v.add_entry();
                true
            }
            _ => false,
        };
        if added {
            self.query.clear();
            self.reveal = false;
            self.focus_field = Some("TITLE");
        }
    }

    fn try_unlock(&mut self, ctx: &egui::Context) {
        let (path, password) = match &self.screen {
            Screen::Locked { path, password, .. } => (path.clone(), password.clone()),
            Screen::Open(_) => return,
        };
        if path.trim().is_empty() {
            self.screen = Screen::Locked {
                path,
                password,
                error: Some("serve il percorso di un database .kdbx".to_owned()),
            };
            return;
        }
        match build_vault(&path, password.expose(), self.keyfile.as_deref()) {
            Ok(vault) => {
                self.known_format = Some(vault_format(&vault));
                let keyfile_changed = self.settings.last_keyfile != self.keyfile;
                if self.settings.last_database.as_deref() != Some(vault.path.as_str()) || keyfile_changed {
                    self.settings.last_database = Some(vault.path.clone());
                    self.settings.last_keyfile = self.keyfile.clone();
                    if self.settings.save(&self.config_path).is_err() {
                        // il database è aperto comunque: lo dico e vado avanti
                        let now = ctx.input(|i| i.time);
                        self.flash = Some(("impostazioni non salvate".to_owned(), now + 5.0));
                    }
                }
                self.screen = Screen::Open(vault);
                self.reset_idle = true;
                // se all'avvio c'è già una ricerca, parti dalla prima voce che corrisponde
                self.move_selection(0);
            }
            Err(e) => {
                self.screen = Screen::Locked { path, password, error: Some(e) };
            }
        }
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("inter".to_owned(), egui::FontData::from_static(INTER).into());
    fonts.font_data.insert("serif".to_owned(), egui::FontData::from_static(SERIF).into());
    fonts.font_data.insert("mono".to_owned(), egui::FontData::from_static(MONO).into());
    fonts.families.insert(egui::FontFamily::Proportional, vec!["inter".to_owned()]);
    fonts.families.insert(egui::FontFamily::Monospace, vec!["mono".to_owned()]);
    fonts.families.insert(egui::FontFamily::Name("serif".into()), vec!["serif".to_owned()]);
    ctx.set_fonts(fonts);
}

fn serif(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("serif".into()))
}

fn mono(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}

fn sans(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Proportional)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let t = Theme::for_dark(self.dark);
        let ctx = ui.ctx().clone();
        ctx.set_visuals(if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() });

        self.tick_clipboard(&ctx);
        self.poll_picker(&ctx);

        // Qualunque evento (tasto, click, movimento del mouse) vale come presenza.
        let now = ui.input(|i| i.time);
        if self.reset_idle {
            self.last_activity = now;
            self.reset_idle = false;
        }
        if ui.input(|i| !i.events.is_empty()) {
            self.last_activity = now;
        }
        if self.idle_secs > 0.0 && matches!(&self.screen, Screen::Open(_)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if self.idle_secs > 0.0
            && matches!(&self.screen, Screen::Open(_))
            && now - self.last_activity > self.idle_secs
        {
            self.lock(&ctx);
        }

        // Chi sta scrivendo in un campo ha la precedenza: frecce, Invio e Canc
        // appartengono al testo, non alla lista.
        let typing = ctx.memory(|m| m.focused()).is_some();
        let (k_up, k_down, k_enter, k_esc, k_search) = ui.input_mut(|i| {
            (
                !typing && i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                !typing && i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                !typing && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::K),
            )
        });
        let k_delete = !typing && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
        let (k_user, k_url, k_otp, k_dup) = ui.input_mut(|i| {
            (
                !typing && i.consume_key(egui::Modifiers::COMMAND, egui::Key::B),
                !typing && i.consume_key(egui::Modifiers::COMMAND, egui::Key::U),
                !typing && i.consume_key(egui::Modifiers::COMMAND, egui::Key::T),
                !typing && i.consume_key(egui::Modifiers::COMMAND, egui::Key::D),
            )
        });
        let k_save = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
        let k_lock = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::L));
        if k_search {
            self.focus_search = true;
        }
        if !matches!(self.screen, Screen::Open(_)) {
            // a database chiuso la tastiera serve solo a sbloccare
        } else if k_up {
            self.move_selection(-1);
        } else if k_down {
            self.move_selection(1);
        } else if k_delete {
            self.confirm_delete = true;
        } else if k_enter {
            if self.confirm_delete {
                self.delete_selected(&ctx);
            } else {
                self.copy_selected(&ctx, CopyField::Password);
            }
        } else if k_esc {
            if self.otp_edit {
                self.close_otp_edit();
            } else if self.confirm_delete || self.confirm_empty {
                self.confirm_delete = false;
                self.confirm_empty = false;
            } else if !self.query.is_empty() {
                self.query.clear();
            } else if self.group_filter.is_some() {
                self.group_filter = None;
            } else {
                self.focus_search = false;
            }
        }
        if matches!(self.screen, Screen::Open(_)) {
            if k_dup {
                self.duplicate_selected();
            }
            if k_user {
                self.copy_selected(&ctx, CopyField::User);
            }
            if k_url {
                self.copy_selected(&ctx, CopyField::Url);
            }
            if k_otp {
                self.copy_selected(&ctx, CopyField::Otp);
            }
        }
        if k_save {
            self.save(&ctx);
        }
        if k_lock {
            self.lock(&ctx);
        }
        let locked = matches!(self.screen, Screen::Locked { .. });

        egui::containers::Panel::top("top")
            .exact_size(52.0)
            .resizable(false)
            .frame(egui::Frame::default().fill(t.surface_1))
            .show(ui, |ui| self.top_bar(ui, &t, locked));

        if locked {
            egui::containers::CentralPanel::default()
                .frame(egui::Frame::default().fill(t.bg))
                .show(ui, |ui| self.unlock_screen(ui, &t));
        } else {
            egui::containers::Panel::left("rail")
                .exact_size(236.0)
                .resizable(false)
                .frame(egui::Frame::default().fill(t.surface_1))
                .show(ui, |ui| self.rail(ui, &t));

            egui::containers::Panel::right("inspector")
                .exact_size(344.0)
                .resizable(false)
                .frame(egui::Frame::default().fill(t.surface_1))
                .show(ui, |ui| self.inspector(ui, &t));

            egui::containers::CentralPanel::default()
                .frame(egui::Frame::default().fill(t.bg))
                .show(ui, |ui| self.list(ui, &t));
        }
    }
}

impl App {
    fn top_bar(&mut self, ui: &mut egui::Ui, t: &Theme, locked: bool) {
        let dirty = matches!(&self.screen, Screen::Open(v) if v.dirty);
        let mut want_save = false;
        let mut want_lock = false;
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 1.5, t.accent);
            ui.add_space(9.0);
            ui.label(egui::RichText::new("RustPassXC").font(serif(17.0)).color(t.text_1));
            ui.add_space(24.0);
            if !locked {
                self.search_field(ui, t);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(16.0);
                if ui
                    .add(egui::Button::new(egui::RichText::new("Tema").font(sans(11.5)).color(t.text_2)).frame(false))
                    .on_hover_text(if self.dark { "Passa al tema chiaro" } else { "Passa al tema scuro" })
                    .clicked()
                {
                    self.dark = !self.dark;
                }
                if !locked {
                    ui.add_space(14.0);
                    if quiet_action_sized(ui, t, "blocca", icons::Icon::Lock, 64.0) {
                        want_lock = true;
                    }
                    let now = ui.input(|i| i.time);
                    let (left, urgent) = self.idle_label(now);
                    if !left.is_empty() {
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(left)
                                .font(mono(11.0))
                                .color(if urgent { t.danger } else { t.text_3 }),
                        );
                    }
                    ui.add_space(12.0);
                    if dirty {
                        let resp = ui.add(
                            egui::Button::new(egui::RichText::new("Salva").font(sans(11.5)).color(t.accent_text()))
                                .frame(false),
                        );
                        if resp.on_hover_text("Ctrl S").clicked() {
                            want_save = true;
                        }
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("non salvato").font(mono(11.0)).color(t.text_3));
                    } else {
                        ui.label(egui::RichText::new("tutto salvato").font(mono(11.0)).color(t.text_3));
                    }
                }
            });
        });
        if want_save {
            let ctx = ui.ctx().clone();
            self.save(&ctx);
        }
        if want_lock {
            let ctx = ui.ctx().clone();
            self.lock(&ctx);
        }
    }

    fn unlock_screen(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let mut unlock_now = false;
        let mut want_pick = false;
        let mut want_key_pick = false;
        let width: f32 = 468.0;
        let top_gap = ((ui.available_height() - 392.0) * 0.42).max(24.0);
        ui.add_space(top_gap);

        let card_w = width.min(ui.available_width() - 48.0);
        let left = (ui.available_width() - card_w) * 0.5;
        ui.horizontal(|ui| {
            ui.add_space(left);
            ui.vertical(|ui| {
                ui.set_width(card_w);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(card_w, 392.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 14.0, t.surface_1);
                ui.painter().rect_stroke(rect, 14.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);

                let inner = rect.shrink(30.0);
                let mut cursor = inner.min;
                let p = ui.painter();

                // marchio
                p.rect_filled(
                    egui::Rect::from_min_size(cursor + egui::vec2(0.0, 2.0), egui::vec2(7.0, 7.0)),
                    1.5,
                    t.accent,
                );
                p.text(
                    cursor + egui::vec2(15.0, 10.0),
                    egui::Align2::LEFT_CENTER,
                    "RustPassXC",
                    serif(15.0),
                    t.text_2,
                );
                cursor.y += 34.0;

                p.text(cursor + egui::vec2(0.0, 16.0), egui::Align2::LEFT_CENTER, "Sblocca il tuo database", serif(31.0), t.text_1);
                cursor.y += 42.0;

                // Il percorso è modificabile: cambiarlo e premere Invio apre un altro
                // database. È il modo per passare da una cassaforte all'altra.
                let path_rect = egui::Rect::from_min_max(
                    egui::pos2(inner.left(), cursor.y - 3.0),
                    egui::pos2(inner.right() - 74.0, cursor.y + 17.0),
                );
                if let Screen::Locked { path, .. } = &mut self.screen {
                    let resp = ui.put(
                        path_rect,
                        egui::TextEdit::singleline(path)
                            .frame(egui::Frame::default())
                            .desired_width(f32::INFINITY)
                            .font(mono(11.0))
                            .text_color(t.text_3)
                            .hint_text(egui::RichText::new("percorso del database .kdbx").color(t.text_3)),
                    );
                    if resp.has_focus() {
                        ui.painter()
                            .rect_stroke(path_rect, 4.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        unlock_now = true;
                    }
                }
                // selettore di sistema: più comodo che scrivere un percorso a mano
                let browse = egui::Rect::from_min_max(
                    egui::pos2(inner.right() - 66.0, cursor.y - 3.0),
                    egui::pos2(inner.right(), cursor.y + 17.0),
                );
                let browse_hit = ui.interact(browse, ui.scope_id().with("browse"), egui::Sense::click());
                let browse_color = if browse_hit.hovered() { t.accent_text() } else { t.text_3 };
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(browse.left_center() + egui::vec2(7.0, 0.0), egui::vec2(11.0, 11.0)),
                    icons::Icon::Folder,
                    browse_color,
                    1.1,
                );
                ui.painter().text(
                    browse.left_center() + egui::vec2(20.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    "sfoglia",
                    sans(11.0),
                    browse_color,
                );
                if browse_hit.clicked() {
                    want_pick = true;
                }
                cursor.y += 34.0;

                ui.painter().text(cursor + egui::vec2(0.0, 6.0), egui::Align2::LEFT_CENTER, "PASSWORD PRINCIPALE", sans(9.5), t.text_3);
                cursor.y += 18.0;

                // campo password (interattivo)
                let field = egui::Rect::from_min_size(cursor, egui::vec2(inner.width(), 40.0));
                ui.painter().rect_filled(field, 8.0, t.surface_2);
                ui.painter().rect_stroke(
                    field,
                    8.0,
                    egui::Stroke::new(1.0, t.accent),
                    egui::StrokeKind::Inside,
                );
                if let Screen::Locked { password, .. } = &mut self.screen {
                    let resp = ui.put(
                        field.shrink2(egui::vec2(12.0, 8.0)),
                        egui::TextEdit::singleline(password.expose_mut())
                            .password(true)
                            .frame(egui::Frame::default())
                            .font(sans(13.5))
                            .text_color(t.text_1)
                            .hint_text(egui::RichText::new("password").color(t.text_3)),
                    );
                    resp.request_focus();
                }
                cursor.y += 52.0;

                // file chiave: la riga è un comando, non un'etichetta
                let key_row = egui::Rect::from_min_size(cursor, egui::vec2(inner.width(), 34.0));
                ui.painter().rect_filled(key_row, 8.0, t.surface_1);
                ui.painter().rect_stroke(key_row, 8.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
                ui.painter().text(key_row.left_center() + egui::vec2(12.0, 0.0), egui::Align2::LEFT_CENTER, "file chiave", sans(10.5), t.text_3);

                let has_key = self.keyfile.is_some();
                let browse = egui::Rect::from_min_max(
                    egui::pos2(key_row.right() - if has_key { 108.0 } else { 80.0 }, key_row.top() + 6.0),
                    egui::pos2(key_row.right() - if has_key { 34.0 } else { 6.0 }, key_row.bottom() - 6.0),
                );
                // il percorso intero non ci sta: nome del file, cartella solo se corta
                let value_rect = egui::Rect::from_min_max(
                    egui::pos2(key_row.left() + 84.0, key_row.top()),
                    egui::pos2(browse.left() - 8.0, key_row.bottom()),
                );
                let shown_key = match &self.keyfile {
                    Some(p) => short_keyfile(p),
                    None => "nessuno".to_owned(),
                };
                ui.painter().with_clip_rect(value_rect).text(
                    value_rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    shown_key,
                    mono(11.0),
                    if has_key { t.text_2 } else { t.text_3 },
                );

                let browse_hit = ui.interact(browse, ui.scope_id().with("key_browse"), egui::Sense::click());
                let browse_color = if browse_hit.hovered() { t.accent_text() } else { t.text_3 };
                icons::paint(
                    ui.painter(),
                    egui::Rect::from_center_size(browse.left_center() + egui::vec2(6.0, 0.0), egui::vec2(11.0, 11.0)),
                    icons::Icon::Folder,
                    browse_color,
                    1.1,
                );
                ui.painter().text(
                    browse.left_center() + egui::vec2(19.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    if has_key { "cambia" } else { "sfoglia" },
                    sans(11.0),
                    browse_color,
                );
                if browse_hit.on_hover_text("un file chiave qualsiasi, non solo .key").clicked() {
                    want_key_pick = true;
                }

                if has_key {
                    let drop = egui::Rect::from_min_max(
                        egui::pos2(key_row.right() - 28.0, key_row.top() + 7.0),
                        egui::pos2(key_row.right() - 8.0, key_row.bottom() - 7.0),
                    );
                    let drop_hit = ui.interact(drop, ui.scope_id().with("key_drop"), egui::Sense::click());
                    let drop_color = if drop_hit.hovered() { t.text_1 } else { t.text_3 };
                    ui.painter().text(drop.center(), egui::Align2::CENTER_CENTER, "×", sans(13.0), drop_color);
                    if drop_hit.on_hover_text("togli il file chiave").clicked() {
                        self.keyfile = None;
                    }
                }
                cursor.y += 46.0;

                // primaria
                let primary = egui::Rect::from_min_size(cursor, egui::vec2(inner.width(), 40.0));
                let hit = ui.interact(primary, ui.scope_id().with("unlock"), egui::Sense::click());
                let fill = if hit.hovered() { t.text_1 } else { t.accent };
                ui.painter().rect_filled(primary, 8.0, fill);
                ui.painter().text(primary.center(), egui::Align2::CENTER_CENTER, "Sblocca", sans(13.5), t.on_accent);
                if hit.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    unlock_now = true;
                }
                cursor.y += 46.0;

                let err = match &self.screen {
                    Screen::Locked { error, .. } => error.clone(),
                    Screen::Open { .. } => None,
                };
                if let Some(msg) = err {
                    let galley = ui.painter().layout(msg, sans(11.0), t.danger, inner.width());
                    ui.painter().galley(cursor, galley, t.danger);
                } else {
                    ui.painter().text(
                        egui::pos2(inner.left(), inner.bottom()),
                        egui::Align2::LEFT_BOTTOM,
                        self.known_format.clone().unwrap_or_else(|| "KDBX cifrato".to_owned()),
                        mono(10.5),
                        t.text_3,
                    );
                    ui.painter().text(
                        egui::pos2(inner.right(), inner.bottom()),
                        egui::Align2::RIGHT_BOTTOM,
                        "invio per sbloccare",
                        mono(10.5),
                        t.text_3,
                    );
                }
            });
        });
        if want_pick {
            let ctx = ui.ctx().clone();
            self.pick_database(&ctx);
        }
        if want_key_pick {
            let ctx = ui.ctx().clone();
            self.pick_keyfile(&ctx);
        }
        if unlock_now {
            let ctx = ui.ctx().clone();
            self.try_unlock(&ctx);
        }
    }

    fn search_field(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(360.0, 30.0), egui::Sense::click());
        ui.painter().rect_filled(rect, 7.0, t.surface_2);

        let lens = egui::Rect::from_center_size(rect.left_center() + egui::vec2(17.0, 0.0), egui::vec2(12.0, 12.0));
        icons::paint(ui.painter(), lens, icons::Icon::Search, t.text_3, 1.2);

        let inner = egui::Rect::from_min_max(
            rect.left_top() + egui::vec2(30.0, 5.0),
            rect.right_bottom() + egui::vec2(-64.0, -5.0),
        );
        let resp = ui.put(
            inner,
            egui::TextEdit::singleline(&mut self.query)
                .frame(egui::Frame::default())
                .desired_width(f32::INFINITY)
                .font(sans(12.0))
                .text_color(t.text_1)
                .hint_text(egui::RichText::new("Cerca in tutte le voci").color(t.text_3)),
        );
        if self.focus_search {
            resp.request_focus();
            self.focus_search = false;
        }

        let border = if resp.has_focus() { t.accent } else { t.line_strong };
        ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
        ui.painter().text(
            rect.right_center() - egui::vec2(10.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            "Ctrl K",
            mono(10.5),
            t.text_3,
        );
    }

    fn rail(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let (path, count) = match &self.screen {
            Screen::Open(v) => (v.path.clone(), v.entries.len()),
            _ => (String::new(), 0),
        };
        let name = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "database".to_owned());

        ui.add_space(16.0);
        section_label(ui, "DATABASE", t);
        let card_clicked = card_row(ui, t, self.group_filter.is_none(), &name, &count.to_string());
        ui.add_space(20.0);
        section_label(ui, "GRUPPI", t);

        let mut groups: Vec<(String, usize)> = Vec::new();
        if let Screen::Open(v) = &self.screen {
            for e in &v.entries {
                match groups.iter_mut().find(|(g, _)| g == &e.group) {
                    Some((_, n)) => *n += 1,
                    None => groups.push((e.group.clone(), 1)),
                }
            }
        }
        if let Some(f) = &self.group_filter {
            if !groups.iter().any(|(g, _)| g == f) {
                self.group_filter = None;
            }
        }

        let mut clicked_group: Option<String> = None;
        for (g, n) in &groups {
            let active = self.group_filter.as_deref() == Some(g.as_str());
            if group_row(ui, t, g, &n.to_string(), active) {
                clicked_group = Some(g.clone());
            }
        }
        if let Some(g) = clicked_group {
            self.group_filter = if self.group_filter.as_deref() == Some(g.as_str()) {
                None
            } else {
                Some(g)
            };
            // il filtro può nascondere la voce selezionata: riparti dalla prima visibile
            if let Some(first) = self.visible().first().copied() {
                if let Screen::Open(v) = &mut self.screen {
                    v.selected = first;
                }
            }
            self.confirm_delete = false;
        }
        if card_clicked {
            self.group_filter = None;
        }

        // il cestino si può svuotare, ma solo chiedendolo due volte
        let bin_count = match &self.screen {
            Screen::Open(v) => v.bin_count(),
            _ => 0,
        };
        let mut do_empty = false;
        if bin_count > 0 {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                if self.confirm_empty {
                    ui.label(
                        egui::RichText::new(format!("svuotare {}?", plural(bin_count, "voce", "voci")))
                            .font(sans(11.0))
                            .color(t.text_2),
                    );
                    ui.add_space(6.0);
                    let (yes, yes_hit) = ui.allocate_exact_size(egui::vec2(52.0, 18.0), egui::Sense::click());
                    ui.painter().rect_filled(yes, 4.0, t.danger);
                    ui.painter().text(yes.center(), egui::Align2::CENTER_CENTER, "svuota", sans(10.5), t.on_accent);
                    if yes_hit.on_hover_text("Invio").clicked() {
                        do_empty = true;
                    }
                    ui.add_space(6.0);
                    let (no, no_hit) = ui.allocate_exact_size(egui::vec2(44.0, 18.0), egui::Sense::click());
                    let color = if no_hit.hovered() { t.text_1 } else { t.text_3 };
                    ui.painter().text(no.center(), egui::Align2::CENTER_CENTER, "annulla", sans(10.5), color);
                } else {
                    let (rect, hit) = ui.allocate_exact_size(egui::vec2(120.0, 18.0), egui::Sense::click());
                    let color = if hit.hovered() { t.danger } else { t.text_3 };
                    icons::paint(
                        ui.painter(),
                        egui::Rect::from_center_size(rect.left_center() + egui::vec2(5.0, 0.0), egui::vec2(10.0, 10.0)),
                        icons::Icon::Trash,
                        color,
                        1.0,
                    );
                    ui.painter().text(
                        rect.left_center() + egui::vec2(18.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        "svuota cestino",
                        sans(11.0),
                        color,
                    );
                    if hit.clicked() {
                        self.confirm_empty = true;
                    }
                }
            });
        }
        if do_empty {
            let emptied = match &mut self.screen {
                Screen::Open(v) => v.empty_bin(),
                _ => 0,
            };
            self.confirm_empty = false;
            if emptied > 0 {
                let now = ui.ctx().input(|i| i.time);
                self.flash = Some((format!("cestino svuotato · {emptied} voci · Ctrl S salva"), now + 4.0));
            }
        }

        let status = match &self.screen {
            Screen::Open(v) => vault_status(v),
            _ => String::new(),
        };
        let mut want_new = false;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, t.ok);
                ui.add_space(4.0);
                ui.label(egui::RichText::new(status).font(mono(10.5)).color(t.text_3));
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                let w = ui.available_width() - 10.0;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 32.0), egui::Sense::click());
                let fill = if resp.hovered() { t.text_1 } else { t.accent };
                ui.painter().rect_filled(rect, 7.0, fill);
                let plus = egui::Rect::from_center_size(rect.center() - egui::vec2(42.0, 0.0), egui::vec2(11.0, 11.0));
                icons::paint(ui.painter(), plus, icons::Icon::Plus, t.on_accent, 1.4);
                ui.painter().text(rect.center() + egui::vec2(6.0, 0.0), egui::Align2::CENTER_CENTER, "Nuova voce", sans(12.5), t.on_accent);
                if resp.clicked() {
                    want_new = true;
                }
            });
        });
        if want_new {
            self.new_entry();
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, t: &Theme) {
        let path = match &self.screen {
            Screen::Open(v) => v.path.clone(),
            _ => String::new(),
        };
        let db_name = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "database".to_owned());
        let visible = self.visible();
        let groups_len = {
            let mut g: Vec<&str> = visible
                .iter()
                .filter_map(|i| match &self.screen {
                    Screen::Open(v) => v.entries.get(*i).map(|e| e.group.as_str()),
                    _ => None,
                })
                .collect();
            g.sort_unstable();
            g.dedup();
            g.len()
        };
        let searching = !self.query.trim().is_empty();
        let heading = match (&self.group_filter, searching) {
            (Some(g), _) => g.as_str(),
            (None, true) => "Risultati",
            (None, false) => "Tutte le voci",
        };

        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(egui::RichText::new(heading).font(serif(25.0)).color(t.text_1));
            ui.add_space(8.0);
            let subtitle = match (&self.group_filter, searching) {
                (Some(_), true) => format!(
                    "«{}» nel gruppo · {}",
                    self.query.trim(),
                    plural(visible.len(), "voce", "voci")
                ),
                (Some(_), false) => format!("{db_name} · {} nel gruppo", plural(visible.len(), "voce", "voci")),
                (None, true) => format!("«{}» · {} in {}", self.query.trim(), plural(visible.len(), "voce", "voci"), db_name),
                (None, false) => format!("{db_name} · {} · {}", plural(visible.len(), "voce", "voci"), plural(groups_len, "gruppo", "gruppi")),
            };
            ui.label(egui::RichText::new(subtitle).font(sans(11.5)).color(t.text_3));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(20.0);
                let hint = if searching {
                    "Esc per azzerare"
                } else if self.group_filter.is_some() {
                    "Esc toglie il filtro"
                } else {
                    "↑↓ poi Invio copia"
                };
                ui.label(egui::RichText::new(hint).font(mono(11.0)).color(t.text_3));
            });
        });
        ui.add_space(12.0);

        if visible.is_empty() {
            ui.add_space(28.0);
            let (title, hint) = if !self.query.trim().is_empty() {
                (
                    format!("Nessuna voce per «{}»", self.query.trim()),
                    "titolo, utente, URL e gruppo vengono cercati tutti".to_owned(),
                )
            } else if let Some(g) = &self.group_filter {
                (format!("Il gruppo «{g}» è vuoto"), "Esc toglie il filtro".to_owned())
            } else {
                ("Nessuna voce nel database".to_owned(), "crea la prima con «Nuova voce»".to_owned())
            };
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(title).font(sans(13.0)).color(t.text_2));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(hint).font(sans(11.5)).color(t.text_3));
                });
            });
            return;
        }

        let mut clicked: Option<usize> = None;
        for idx in visible {
            let (title, user, url, group, is_sel) = match &self.screen {
                Screen::Open(v) => {
                    let e = &v.entries[idx];
                    (e.name().to_owned(), e.user.clone(), e.url.clone(), e.group.clone(), v.selected == idx)
                }
                _ => continue,
            };
            let fill = if is_sel { t.accent_dim } else { t.bg };
            let resp = egui::Frame::default().fill(fill).show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(if is_sel { 18.0 } else { 20.0 });
                    let (tile, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    let label = service_label(&title, &url);
                    icons::service_tile(
                        ui.painter(),
                        tile,
                        &label,
                        &label,
                        if is_sel { t.surface_1 } else { t.surface_2 },
                        if is_sel { t.accent_text() } else { t.text_2 },
                        mono(10.5),
                    );
                    ui.add_space(11.0);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(&title).font(sans(13.5)).color(t.text_1));
                        ui.add_space(2.0);
                        let sub = match (user.is_empty(), url.is_empty()) {
                            (false, false) => format!("{user} · {url}"),
                            (false, true) => user.clone(),
                            (true, false) => url.clone(),
                            (true, true) => group.clone(),
                        };
                        ui.label(egui::RichText::new(sub).font(sans(11.5)).color(t.text_3));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(20.0);
                        ui.label(egui::RichText::new(&group).font(mono(11.0)).color(t.text_3));
                    });
                });
                ui.add_space(8.0);
            });
            let r = resp.response.rect;
            if is_sel {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(r.min + egui::vec2(0.0, 8.0), egui::vec2(2.5, r.height() - 16.0)),
                    1.0,
                    t.accent,
                );
            }
            if resp.response.interact(egui::Sense::click()).clicked() {
                clicked = Some(idx);
            }
            hairline_across(ui, t.line, ui.available_width());
        }
        if let Some(i) = clicked {
            if let Screen::Open(v) = &mut self.screen {
                if v.selected != i {
                    v.selected = i;
                    self.reveal = false;
                    self.confirm_delete = false;
                    self.otp_edit = false;
                }
            }
        }
    }

    fn inspector(&mut self, ui: &mut egui::Ui, t: &Theme) {
        // La voce si modifica su una copia: il database in memoria si aggiorna
        // solo con i campi che sono davvero cambiati.
        let shown = match &self.screen {
            Screen::Open(v) => v.entries.get(v.selected).cloned(),
            _ => None,
        };
        let Some(mut shown) = shown else {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.label(egui::RichText::new("Nessuna voce selezionata").font(sans(12.0)).color(t.text_3));
            });
            return;
        };
        let entry_id = shown.id;
        let entry_name = shown.name().to_owned();
        let group = shown.group.clone();
        let focus_title = self.focus_field == Some("TITLE");
        let mut requested: Option<(&'static str, Secret)> = None;
        let mut reveal = self.reveal;
        let editing_otp = self.otp_edit;
        let mut want_otp_edit = false;
        let mut finish_otp = false;
        let mut generated: Option<f64> = None;
        let mut opened: Option<String> = None;
        let mut generate_error: Option<String> = None;

        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(format!("Gruppo {group}")).font(sans(9.5)).color(t.accent_text()));
                ui.add_space(7.0);
                let w = ui.available_width() - 18.0;
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut shown.title)
                        .frame(egui::Frame::default())
                        .desired_width(w)
                        .font(serif(24.0))
                        .text_color(t.text_1)
                        .hint_text(egui::RichText::new("Titolo").font(serif(24.0)).color(t.text_3)),
                );
                if focus_title {
                    resp.request_focus();
                    self.focus_field = None;
                }
                if resp.has_focus() {
                    let r = resp.rect;
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(r.left(), r.bottom() + 3.0),
                            egui::pos2(r.right(), r.bottom() + 4.5),
                        ),
                        1.0,
                        t.accent,
                    );
                }
            });
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.vertical(|ui| {
                let w = ui.available_width() - 18.0;
                if field_edit(ui, t, icons::Icon::User, "UTENTE", &mut shown.user, w, "user", false, &mut reveal, false, false).copy {
                    requested = Some(("Utente", Secret::new(shown.user.clone())));
                }
                ui.add_space(1.0);
                let pass = field_edit(ui, t, icons::Icon::Key, "PASSWORD", shown.password.expose_mut(), w, "pass", true, &mut reveal, false, true);
                if pass.copy {
                    requested = Some(("Password", shown.password.clone()));
                }
                if pass.generate {
                    match generator::generate(&Recipe::default()) {
                        Ok(pw) => {
                            generated = Some(generator::strength_bits(&pw));
                            shown.password = Secret::new(pw);
                        }
                        Err(e) => generate_error = Some(e.to_string()),
                    }
                }
                ui.add_space(1.0);
                let url_field = field_edit(ui, t, icons::Icon::Link, "URL", &mut shown.url, w, "url", false, &mut reveal, false, false);
                if url_field.copy {
                    requested = Some(("URL", Secret::new(shown.url.clone())));
                }
                if url_field.open {
                    opened = Some(match open_in_browser(&shown.url) {
                        Ok(()) => "url aperto nel browser".to_owned(),
                        Err(e) => e,
                    });
                }
                ui.add_space(1.0);

                // codice a scadenza: l'anteprima parte dal valore grezzo, così
                // segue quello che scrivi prima ancora di salvare
                let preview = vault::otp_from_raw(shown.otp_url.expose(), vault::now_secs());
                if editing_otp {
                    let focus_here = self.focus_field == Some("OTP");
                    if focus_here {
                        self.focus_field = None;
                    }
                    let out = field_edit(
                        ui,
                        t,
                        icons::Icon::Clock,
                        "CODICE",
                        shown.otp_url.expose_mut(),
                        w,
                        "otp",
                        false,
                        &mut reveal,
                        focus_here,
                        false,
                    );
                    if out.copy {
                        requested = Some(("Codice", shown.otp_url.clone()));
                    }
                    ui.add_space(4.0);
                    let (msg, color) = if preview.is_some() {
                        ("link riconosciuto".to_owned(), t.ok)
                    } else if shown.otp_url.expose().trim().is_empty() {
                        ("link otpauth:// oppure solo il segreto base32".to_owned(), t.text_3)
                    } else {
                        ("non riesco a leggerlo: controlla il segreto".to_owned(), t.danger)
                    };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(msg).font(sans(10.5)).color(color));
                        if let Some(p) = &preview {
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(spaced_code(&p.code)).font(mono(11.5)).color(t.accent_text()));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if quiet_action(ui, t, "fine", icons::Icon::Check) {
                                finish_otp = true;
                            }
                        });
                    });
                    if preview.is_some() {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    }
                } else if let Some(otp) = preview {
                    if otp_row(ui, t, &otp, w) {
                        requested = Some(("Codice", Secret::new(otp.code.clone())));
                    }
                    // il codice cambia da solo: la schermata deve ridisegnarsi
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                    ui.add_space(2.0);
                    if quiet_action(ui, t, "modifica codice", icons::Icon::Clock) {
                        want_otp_edit = true;
                    }
                } else {
                    // c'è qualcosa nel campo ma non si legge: ditelo, non nascondetelo
                    let label = if shown.otp_url.expose().trim().is_empty() {
                        "aggiungi codice a scadenza"
                    } else {
                        "codice non leggibile · rivedi il link"
                    };
                    if quiet_action(ui, t, label, icons::Icon::Clock) {
                        want_otp_edit = true;
                    }
                }

                ui.add_space(10.0);
                notes_block(ui, t, &mut shown.notes, w);
            });
        });
        self.reveal = reveal;
        let now = ui.ctx().input(|i| i.time);
        if let Some(message) = opened {
            self.flash = Some((message, now + 4.0));
        }
        if let Some(bits) = generated {
            self.flash = Some((format!("password generata · {bits:.0} bit · Ctrl S salva"), now + 4.0));
        }
        if let Some(e) = generate_error {
            self.flash = Some((format!("non riesco a generare: {e}"), now + 6.0));
        }
        if want_otp_edit {
            self.otp_edit = true;
            self.focus_field = Some("OTP");
        }
        if finish_otp {
            self.close_otp_edit();
        }

        // le modifiche tornano nel database in memoria: il disco si tocca solo al salvataggio
        let mut changed = false;
        if let Screen::Open(v) = &mut self.screen {
            if let Some(e) = v.entries.get_mut(v.selected) {
                if e.title != shown.title {
                    e.title = shown.title.clone();
                    changed = true;
                }
                if e.user != shown.user {
                    e.user = shown.user.clone();
                    changed = true;
                }
                if e.url != shown.url {
                    e.url = shown.url.clone();
                    changed = true;
                }
                if e.password != shown.password {
                    e.password = shown.password.clone();
                    changed = true;
                }
                if e.notes != shown.notes {
                    e.notes = shown.notes.clone();
                    changed = true;
                }
            }
            if changed {
                v.dirty = true;
            }
        }

        let confirming = self.confirm_delete;
        // La domanda deve dire cosa succede davvero: spostare o distruggere.
        let (bin, in_bin) = match &self.screen {
            Screen::Open(v) => (v.has_recycle_bin(), v.is_in_bin(entry_id)),
            _ => (false, false),
        };
        let (question, yes_label) = if bin && !in_bin {
            (format!("Spostare «{entry_name}» nel cestino?"), "sposta")
        } else {
            (format!("Eliminare «{entry_name}» definitivamente?"), "elimina")
        };
        let mut ask_delete = false;
        let mut do_delete = false;
        let mut do_duplicate = false;
        let mut do_restore = false;
        let mut cancel_delete = false;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let msg = match &self.flash {
                    Some((m, _)) => (m.clone(), t.accent_text()),
                    None => ("modifiche in memoria · Ctrl S salva".to_owned(), t.text_3),
                };
                ui.label(egui::RichText::new(msg.0).font(mono(10.5)).color(msg.1));
            });
            ui.add_space(10.0);
            hairline_across(ui, t.line, ui.available_width());
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                if confirming {
                    ui.label(egui::RichText::new(question).font(sans(11.0)).color(t.text_2));
                    ui.add_space(6.0);
                    // azione distruttiva: pillola piena, non un altro link quieto
                    let label = yes_label;
                    let (yes, yes_hit) = ui.allocate_exact_size(egui::vec2(58.0, 20.0), egui::Sense::click());
                    ui.painter().rect_filled(yes, 4.0, t.danger);
                    ui.painter().text(yes.center(), egui::Align2::CENTER_CENTER, label, sans(11.0), t.on_accent);
                    if yes_hit.on_hover_text("Invio").clicked() {
                        do_delete = true;
                    }
                    ui.add_space(8.0);
                    let (no, no_hit) = ui.allocate_exact_size(egui::vec2(48.0, 20.0), egui::Sense::click());
                    let color = if no_hit.hovered() { t.text_1 } else { t.text_3 };
                    ui.painter().text(no.center(), egui::Align2::CENTER_CENTER, "annulla", sans(11.0), color);
                    if no_hit.on_hover_text("Esc").clicked() {
                        cancel_delete = true;
                    }
                } else if in_bin {
                    // nel cestino l'ordine si può ancora disfare: ripristinare
                    // viene prima, distruggere resta l'ultima cosa della riga
                    if action_row(ui, t, "ripristina", icons::Icon::Restore, 88.0, false, "torna al gruppo di prima") {
                        do_restore = true;
                    }
                    ui.add_space(14.0);
                    if action_row(ui, t, "elimina per sempre", icons::Icon::Trash, 140.0, true, "Canc") {
                        ask_delete = true;
                    }
                } else {
                    if action_row(ui, t, "duplica voce", icons::Icon::Duplicate, 108.0, false, "Ctrl D") {
                        do_duplicate = true;
                    }
                    ui.add_space(14.0);
                    if action_row(ui, t, "elimina voce", icons::Icon::Trash, 104.0, true, "Canc") {
                        ask_delete = true;
                    }
                }
            });
            ui.add_space(2.0);
        });
        if ask_delete {
            self.confirm_delete = true;
        }
        if cancel_delete {
            self.confirm_delete = false;
        }
        if do_delete {
            let ctx = ui.ctx().clone();
            self.delete_selected(&ctx);
        }
        if do_duplicate {
            self.duplicate_selected();
        }
        if do_restore {
            let ctx = ui.ctx().clone();
            self.restore_selected(&ctx);
        }

        if let Some((what, value)) = requested {
            if !value.is_empty() {
                let ctx = ui.ctx().clone();
                self.copy(&ctx, what, value.expose());
            }
        }
    }
}

/// Esito di un campo dell'inspector: cosa è stato chiesto.
struct FieldOut {
    copy: bool,
    generate: bool,
    open: bool,
}

/// Campo modificabile: rect disegnato + TextEdit trasparente dentro + tasto copia.
/// Per i campi segreti aggiunge l'occhio che alterna chiaro e puntini.
fn field_edit(
    ui: &mut egui::Ui,
    t: &Theme,
    icon: icons::Icon,
    label: &str,
    value: &mut String,
    width: f32,
    key: &'static str,
    secret: bool,
    reveal: &mut bool,
    focus: bool,
    dice: bool,
) -> FieldOut {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 38.0), egui::Sense::hover());

    // Sfondo e bordo per primi: tutto il resto viene disegnato sopra.
    ui.painter().rect_filled(rect, 7.0, t.surface_2);
    ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);

    // Robustezza: disegnata qui, subito dopo lo sfondo, perché il campo che
    // segue riempie il proprio rettangolo e coprirebbe una barra dipinta dopo.
    if secret {
        let bits = generator::strength_bits(value);
        let ratio = (bits / 128.0).clamp(0.0, 1.0) as f32;
        let track = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 8.0, rect.bottom() - 5.0),
            egui::pos2(rect.right() - 8.0, rect.bottom() - 3.0),
        );
        ui.painter().rect_filled(track, 0.0, t.surface_3);
        if !value.is_empty() {
            let color = match Strength::of(value) {
                Strength::Weak => t.danger,
                Strength::Fair => t.text_2,
                Strength::Strong => t.ok,
            };
            ui.painter().rect_filled(
                egui::Rect::from_min_max(track.min, egui::pos2(track.left() + track.width() * ratio, track.max.y)),
                0.0,
                color,
            );
        }
        let hit = ui.interact(
            egui::Rect::from_min_max(track.left_top() - egui::vec2(0.0, 6.0), track.max),
            ui.scope_id().with((key, "strength")),
            egui::Sense::hover(),
        );
        hit.on_hover_text(format!("circa {bits:.0} bit di entropia (stima)"));
    }

    let glyph = egui::Rect::from_center_size(rect.left_center() + egui::vec2(20.0, 0.0), egui::vec2(13.0, 13.0));
    // Nel campo URL il glifo è anche il tasto che apre il link nel browser.
    let mut open = false;
    if icon == icons::Icon::Link {
        let hit = ui.interact(
            egui::Rect::from_center_size(glyph.center(), egui::vec2(24.0, 24.0)),
            ui.scope_id().with((key, "open")),
            egui::Sense::click(),
        );
        icons::paint(
            ui.painter(),
            glyph,
            icon,
            if hit.hovered() { t.accent_text() } else { t.text_3 },
            1.2,
        );
        open = hit.on_hover_text("apri nel browser").clicked();
    } else {
        icons::paint(ui.painter(), glyph, icon, t.text_3, 1.2);
    }
    ui.painter().text(rect.left_center() + egui::vec2(36.0, 0.0), egui::Align2::LEFT_CENTER, label, sans(9.5), t.text_3);

    let buttons = if secret { 74.0 } else { 44.0 } + if dice { 26.0 } else { 0.0 };
    let left = rect.left() + 112.0;
    let right = rect.right() - buttons;
    let edit_rect = egui::Rect::from_min_max(
        egui::pos2(left, rect.center().y - 10.0),
        egui::pos2(right, rect.center().y + 10.0),
    );
    let resp = ui.put(
        edit_rect,
        egui::TextEdit::singleline(value)
            .frame(egui::Frame::default())
            .desired_width(f32::INFINITY)
            .font(mono(12.0))
            .text_color(t.text_1)
            .password(secret && !*reveal)
            .hint_text(egui::RichText::new("—").color(t.text_3)),
    );
    if focus {
        resp.request_focus();
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    }

    let mut cursor = rect.right_center() - egui::vec2(17.0, 0.0);
    let mut generate = false;
    if dice {
        let die = egui::Rect::from_center_size(cursor, egui::vec2(22.0, 22.0));
        let hit = ui.interact(die, ui.scope_id().with((key, "dice")), egui::Sense::click());
        icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(die.center(), egui::vec2(12.0, 12.0)),
            icons::Icon::Dice,
            if hit.hovered() { t.accent_text() } else { t.text_2 },
            1.1,
        );
        if hit.on_hover_text("genera una password").clicked() {
            generate = true;
        }
        cursor -= egui::vec2(24.0, 0.0);
    }
    if secret {
        let eye = egui::Rect::from_center_size(cursor, egui::vec2(22.0, 22.0));
        let hit = ui.interact(eye, ui.scope_id().with((key, "eye")), egui::Sense::click());
        icons::paint(
            ui.painter(),
            egui::Rect::from_center_size(eye.center(), egui::vec2(13.0, 13.0)),
            icons::Icon::Eye,
            if *reveal || hit.hovered() { t.accent_text() } else { t.text_2 },
            1.1,
        );
        if hit.clicked() {
            *reveal = !*reveal;
        }
        cursor -= egui::vec2(26.0, 0.0);
    }

    let copy = egui::Rect::from_center_size(cursor, egui::vec2(26.0, 22.0));
    let copy_hit = ui.interact(copy, ui.scope_id().with((key, "copy")), egui::Sense::click());
    ui.painter().rect_filled(copy, 5.0, t.surface_1);
    ui.painter().rect_stroke(
        copy,
        5.0,
        egui::Stroke::new(1.0, if copy_hit.hovered() { t.accent } else { t.line_strong }),
        egui::StrokeKind::Inside,
    );
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(copy.center(), egui::vec2(12.0, 12.0)),
        icons::Icon::Copy,
        if copy_hit.hovered() { t.accent_text() } else { t.text_2 },
        1.1,
    );

    // `ui.put` e i riquadri cliccabili spostano il cursore della colonna:
    // senza questo, il campo successivo coprirebbe il bordo inferiore.
    ui.advance_cursor_after_rect(rect);

    let shortcut = match key {
        "user" => "copia utente · Ctrl B",
        "url" => "copia url · Ctrl U",
        "otp" => "copia codice · Ctrl T",
        "pass" => "copia password",
        _ => "copia",
    };
    let copy = copy_hit.on_hover_text(shortcut).clicked();

    FieldOut { copy, generate, open }
}

/// Nome del file chiave, con la cartella solo se sta nella riga: un percorso
/// intero verrebbe tagliato dove non si vede.
fn short_keyfile(path: &str) -> String {
    let p = std::path::Path::new(path);
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_owned());
    match p.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            let dir = dir.to_string_lossy();
            if dir.chars().count() + name.chars().count() <= 26 {
                format!("{dir}/{name}")
            } else {
                name
            }
        }
        _ => name,
    }
}

/// Apre il link di una voce nel browser di sistema. Passa solo `http` e `https`:
/// uno schema come `file:` o `javascript:` non deve diventare un comando.
fn open_in_browser(url: &str) -> Result<(), String> {
    let target = openable_url(url)?;
    std::process::Command::new("xdg-open")
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("non trovo un browser da aprire: {e}"))
}

fn openable_url(url: &str) -> Result<&str, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("questa voce non ha un url".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("solo i link http e https si aprono nel browser".to_owned());
    }
    Ok(trimmed)
}

/// Svuota gli appunti solo se contengono ancora quello che ci abbiamo messo noi.
fn clear_clipboard_if_ours(value: &str) {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if cb.get_text().map(|t| t == value).unwrap_or(false) {
            let _ = cb.set_text(String::new());
        }
    }
}

/// Codice a gruppi di tre cifre: si legge e si ricopia a colpo d'occhio.
fn spaced_code(code: &str) -> String {
    if code.len() == 6 {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code.to_owned()
    }
}

/// Azione secondaria sotto un campo: icona tenue e testo, si accende al passaggio.
/// Azione secondaria della riga in fondo all'inspector: icona, etichetta,
/// suggerimento. `danger` la fa diventare rossa al passaggio del mouse.
fn action_row(
    ui: &mut egui::Ui,
    t: &Theme,
    label: &str,
    icon: icons::Icon,
    width: f32,
    danger: bool,
    hint: &str,
) -> bool {
    let (rect, hit) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::click());
    let color = if hit.hovered() {
        if danger { t.danger } else { t.accent_text() }
    } else {
        t.text_3
    };
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.left_center() + egui::vec2(6.0, 0.0), egui::vec2(11.0, 11.0)),
        icon,
        color,
        1.1,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(20.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        sans(11.0),
        color,
    );
    hit.on_hover_text(hint).clicked()
}

fn quiet_action(ui: &mut egui::Ui, t: &Theme, label: &str, icon: icons::Icon) -> bool {
    quiet_action_sized(ui, t, label, icon, ui.available_width())
}

fn quiet_action_sized(ui: &mut egui::Ui, t: &Theme, label: &str, icon: icons::Icon, width: f32) -> bool {
    let (rect, hit) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::click());
    let color = if hit.hovered() { t.accent_text() } else { t.text_3 };
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(rect.left_center() + egui::vec2(5.0, 0.0), egui::vec2(10.0, 10.0)),
        icon,
        color,
        1.0,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(18.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        sans(11.0),
        color,
    );
    hit.clicked()
}

/// Riga del codice a scadenza: codice leggibile, barra del tempo che resta, copia.
fn otp_row(ui: &mut egui::Ui, t: &Theme, otp: &OtpView, width: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 38.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 7.0, t.surface_2);
    ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);

    let glyph = egui::Rect::from_center_size(rect.left_center() + egui::vec2(20.0, 0.0), egui::vec2(13.0, 13.0));
    icons::paint(ui.painter(), glyph, icons::Icon::Clock, t.text_3, 1.2);
    ui.painter().text(
        rect.left_center() + egui::vec2(36.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "CODICE",
        sans(9.5),
        t.text_3,
    );

    // 123 456 si legge a colpo d'occhio, 123456 no
    let pretty = spaced_code(&otp.code);
    ui.painter().text(
        rect.left_center() + egui::vec2(112.0, -5.0),
        egui::Align2::LEFT_CENTER,
        pretty,
        mono(13.0),
        t.accent_text(),
    );

    // barra della validità: si svuota mentre il codice invecchia
    let bar_left = rect.left() + 112.0;
    let bar_right = rect.right() - 84.0;
    let bar = egui::Rect::from_min_max(
        egui::pos2(bar_left, rect.bottom() - 12.0),
        egui::pos2(bar_right, rect.bottom() - 10.0),
    );
    ui.painter().rect_filled(bar, 1.0, t.line);
    let ratio = if otp.period == 0 {
        0.0
    } else {
        (otp.remaining as f32 / otp.period as f32).clamp(0.0, 1.0)
    };
    if ratio > 0.0 {
        let filled = egui::Rect::from_min_max(bar.min, egui::pos2(bar_left + bar.width() * ratio, bar.max.y));
        ui.painter().rect_filled(filled, 1.0, t.accent);
    }
    ui.painter().text(
        egui::pos2(bar_right + 6.0, rect.center().y - 5.0),
        egui::Align2::LEFT_CENTER,
        format!("{}s", otp.remaining),
        mono(10.0),
        t.text_3,
    );

    let copy = egui::Rect::from_center_size(rect.right_center() - egui::vec2(17.0, 0.0), egui::vec2(26.0, 22.0));
    let hit = ui.interact(copy, ui.scope_id().with("otp-copy"), egui::Sense::click());
    ui.painter().rect_filled(copy, 5.0, t.surface_1);
    ui.painter().rect_stroke(
        copy,
        5.0,
        egui::Stroke::new(1.0, if hit.hovered() { t.accent } else { t.line_strong }),
        egui::StrokeKind::Inside,
    );
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(copy.center(), egui::vec2(12.0, 12.0)),
        icons::Icon::Copy,
        if hit.hovered() { t.accent_text() } else { t.text_2 },
        1.1,
    );
    hit.clicked()
}

/// Blocco delle note: etichetta sopra, area di testo multilinea dentro il riquadro.
fn notes_block(ui: &mut egui::Ui, t: &Theme, notes: &mut String, width: f32) {
    let (head, _) = ui.allocate_exact_size(egui::vec2(width, 14.0), egui::Sense::hover());
    icons::paint(
        ui.painter(),
        egui::Rect::from_center_size(head.left_center() + egui::vec2(14.0, 0.0), egui::vec2(11.0, 11.0)),
        icons::Icon::Note,
        t.text_3,
        1.1,
    );
    ui.painter().text(
        head.left_center() + egui::vec2(26.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "NOTE",
        sans(9.5),
        t.text_3,
    );
    ui.add_space(5.0);

    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 92.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 7.0, t.surface_2);
    ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);

    let resp = ui.put(
        rect.shrink2(egui::vec2(10.0, 8.0)),
        egui::TextEdit::multiline(notes)
            .frame(egui::Frame::default())
            .desired_width(f32::INFINITY)
            .desired_rows(4)
            .font(sans(12.0))
            .text_color(t.text_1)
            .hint_text(egui::RichText::new("note libere su questa voce").color(t.text_3)),
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    }
}

fn section_label(ui: &mut egui::Ui, text: &str, t: &Theme) {
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label(egui::RichText::new(text).font(sans(9.5)).color(t.text_3));
    });
    ui.add_space(7.0);
}

fn card_row(ui: &mut egui::Ui, t: &Theme, active: bool, name: &str, meta: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let (rect, hit) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 10.0, 32.0), egui::Sense::click());
        clicked = hit.clicked();
        ui.painter().rect_filled(rect, 7.0, if active { t.surface_3 } else { t.surface_1 });
        if active {
            ui.painter().rect_stroke(rect, 7.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
        }
        let folder = egui::Rect::from_center_size(rect.left_center() + egui::vec2(17.0, 0.0), egui::vec2(12.0, 12.0));
        icons::paint(ui.painter(), folder, icons::Icon::Folder, if active { t.accent_text() } else { t.text_3 }, 1.2);
        ui.painter().text(rect.left_center() + egui::vec2(28.0, 0.0), egui::Align2::LEFT_CENTER, name, sans(12.5), if active { t.text_1 } else { t.text_2 });
        ui.painter().text(rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, meta, mono(10.5), t.text_3);
    });
    ui.add_space(2.0);
    clicked
}

fn group_row(ui: &mut egui::Ui, t: &Theme, name: &str, count: &str, active: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let (rect, hit) = ui.allocate_exact_size(egui::vec2(ui.available_width() - 10.0, 28.0), egui::Sense::click());
        clicked = hit.clicked();
        if hit.hovered() && !active {
            ui.painter().rect_filled(rect, 6.0, t.surface_2);
        }
        if active {
            ui.painter().rect_filled(rect, 6.0, t.accent_dim);
            ui.painter().rect_filled(
                egui::Rect::from_min_size(rect.left_top() + egui::vec2(-10.0, 7.0), egui::vec2(2.0, 14.0)),
                1.0,
                t.accent,
            );
        }
        let folder = egui::Rect::from_center_size(rect.left_center() + egui::vec2(17.0, 0.0), egui::vec2(12.0, 12.0));
        icons::paint(ui.painter(), folder, icons::Icon::Folder, if active { t.accent_text() } else { t.text_3 }, 1.2);
        ui.painter().text(rect.left_center() + egui::vec2(28.0, 0.0), egui::Align2::LEFT_CENTER, name, sans(12.5), if active { t.text_1 } else { t.text_2 });
        ui.painter().text(rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, count, mono(10.5), t.text_3);
    });
    clicked
}

fn service_label(title: &str, url: &str) -> String {
    let host = url.split("://").last().unwrap_or(url);
    let host = host.split('/').next().unwrap_or(host);
    let host = host.trim_start_matches("www.");
    if host.is_empty() || host == url {
        title.to_owned()
    } else {
        host.split('.').next().unwrap_or(host).to_owned()
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn hairline_across(ui: &mut egui::Ui, color: egui::Color32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_title("RustPassXC"),
        ..Default::default()
    };
    eframe::run_native("RustPassXC", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(test)]
mod tests {
    use super::{openable_url, short_keyfile};

    #[test]
    fn apre_solo_link_web() {
        assert_eq!(openable_url("https://mail.example"), Ok("https://mail.example"));
        assert_eq!(openable_url("  http://example.com  "), Ok("http://example.com"));
        assert!(openable_url("file:///etc/passwd").is_err());
        assert!(openable_url("javascript:alert(1)").is_err());
        assert!(openable_url("example.com").is_err());
        assert!(openable_url("   ").is_err());
    }

    #[test]
    fn il_file_chiave_si_mostra_col_nome_quando_il_percorso_e_lungo() {
        assert_eq!(short_keyfile("/home/tizio/Chiavi/vault.key"), "vault.key");
        assert_eq!(short_keyfile("/tmp/k.key"), "/tmp/k.key");
        assert_eq!(short_keyfile("chiave"), "chiave");
    }
}
