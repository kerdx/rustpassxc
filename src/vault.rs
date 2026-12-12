//! Il database aperto: lettura, modifiche in memoria e riscrittura su disco.
//!
//! Sta in una libreria e non nel binario perché è la parte che tocca i file
//! dell'utente: così i test esercitano lo stesso codice che gira nell'app.

use std::fs::File;
use std::io::Write;

use zeroize::Zeroize;

/// Testo che non deve restare in giro: azzera il proprio buffer quando esce di
/// scena e non si stampa mai nei log o nei messaggi d'errore.
///
/// Limite dichiarato: `String` può riallocare mentre cresce, quindi il buffer
/// vecchio può restare nella memoria liberata. Qui si azzera quello attuale.
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Serve a dare il testo a un widget che lo modifica sul posto.
    pub fn expose_mut(&mut self) -> &mut String {
        &mut self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Clone for Secret {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

/// Due segreti si possono confrontare, ma non si possono stampare.
impl PartialEq for Secret {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret([azzerato alla caduta])")
    }
}

/// Calcola il codice a partire dal valore del campo `otp`, senza passare dal
/// database: serve anche all'anteprima mentre l'utente scrive il link.
pub fn otp_from_raw(raw: &str, at: u64) -> Option<OtpView> {
    let totp: keepass::db::TOTP = raw.trim().parse().ok()?;
    let code = totp.value_at(at);
    Some(OtpView {
        code: code.code,
        remaining: code.valid_for.as_secs(),
        period: code.period.as_secs(),
    })
}

/// Secondi dall'epoca, per il codice corrente.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Accetta anche solo il segreto base32 incollato nudo e lo trasforma nel link
/// che il motore sa leggere. Un link già completo viene lasciato com'è.
pub fn normalize_otp_input(input: &str, label: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.contains("://") {
        return trimmed.to_owned();
    }
    let name = if label.trim().is_empty() { "voce" } else { label.trim() };
    let mut encoded: String = trimmed.split_whitespace().collect();
    // base32 vuole il padding a multipli di 8
    while encoded.len() % 8 != 0 {
        encoded.push('=');
    }
    format!("otpauth://totp/{name}?secret={encoded}&period=30&digits=6")
}

/// Codice TOTP da mostrare, con quanto gli resta da vivere.
pub struct OtpView {
    pub code: String,
    pub remaining: u64,
    pub period: u64,
}

/// Esito di un'eliminazione: dove è finita la voce.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeleteOutcome {
    /// Spostata nel cestino, si può ancora recuperare.
    InBin,
    /// Tolta dal database: non c'è più.
    Removed,
}

/// Una voce come la mostra la UI: campi già srotolati dal KDBX.
#[derive(Clone)]
pub struct EntryData {
    pub id: keepass::db::EntryId,
    pub title: String,
    pub user: String,
    pub url: String,
    pub password: Secret,
    pub notes: String,
    /// Valore grezzo del campo `otp`: un link otpauth:// o un segreto base32.
    /// Contiene la chiave condivisa, quindi è un segreto come la password.
    pub otp_url: Secret,
    pub group: String,
}

/// Il database aperto. Teniamo vivo l'originale e la chiave: senza,
/// modificare le voci non servirebbe a nulla perché non potremmo riscriverle.
pub struct Vault {
    pub path: String,
    pub db: keepass::Database,
    key: keepass::DatabaseKey,
    pub entries: Vec<EntryData>,
    pub selected: usize,
    /// Ci sono modifiche che non sono ancora su disco?
    pub dirty: bool,
}

impl EntryData {
    /// Titolo da mostrare: nel KDBX un titolo vuoto è legittimo, in lista no.
    pub fn name(&self) -> &str {
        if self.title.trim().is_empty() { "(senza titolo)" } else { &self.title }
    }

}

impl Vault {
    /// Aggiunge una voce vuota nel gruppo di quella selezionata e la seleziona.
    /// Senza una voce di partenza finisce nella radice.
    pub fn add_entry(&mut self) {
        let group_id = self
            .entries
            .get(self.selected)
            .and_then(|e| self.db.entry(e.id))
            .map(|e| e.parent().id());

        let existing = group_id.and_then(|g| self.db.group_mut(g)).map(|mut g| g.add_entry().id());
        let id = existing.unwrap_or_else(|| self.db.root_mut().add_entry().id());
        let group = self
            .db
            .entry(id)
            .map(|e| e.parent().name.clone())
            .unwrap_or_else(|| "Radice".to_owned());

        self.entries.push(EntryData {
            id,
            title: String::new(),
            user: String::new(),
            url: String::new(),
            password: Secret::new(""),
            notes: String::new(),
            otp_url: Secret::new(""),
            group,
        });
        self.sort();
        self.selected = self.entries.iter().position(|e| e.id == id).unwrap_or(0);
        self.dirty = true;
    }

    /// Duplica una voce nel suo gruppo: stessi campi, titolo con «(copia)».
    /// La copia parte da quello che si vede a schermo, quindi porta con sé le
    /// modifiche non ancora salvate; la voce originale non viene toccata.
    pub fn duplicate(&mut self, id: keepass::db::EntryId) -> Option<keepass::db::EntryId> {
        let source = self.entries.iter().find(|e| e.id == id)?.clone();
        let group = self.db.entry(id)?.parent().id();
        self.apply();

        let new_id = if self.db.root().id() == group {
            self.db.root_mut().add_entry().id()
        } else {
            self.db.group_mut(group)?.add_entry().id()
        };

        let title = match source.title.trim() {
            "" => "copia".to_owned(),
            t => format!("{t} (copia)"),
        };
        if let Some(mut e) = self.db.entry_mut(new_id) {
            e.set_unprotected(keepass::db::fields::TITLE, title.clone());
            e.set_unprotected(keepass::db::fields::USERNAME, source.user.clone());
            e.set_unprotected(keepass::db::fields::URL, source.url.clone());
            e.set_protected(keepass::db::fields::PASSWORD, source.password.expose());
            e.set_unprotected(keepass::db::fields::NOTES, source.notes.clone());
            if !source.otp_url.is_empty() {
                e.set_unprotected(keepass::db::fields::OTP, source.otp_url.expose());
            }
        }

        let mut copy = source;
        copy.id = new_id;
        copy.title = title;
        self.entries.push(copy);
        self.sort();
        self.selected = self.entries.iter().position(|e| e.id == new_id).unwrap_or(0);
        self.dirty = true;
        Some(new_id)
    }

    /// Ordine stabile: gruppo, poi titolo. Le voci vivono in una mappa senza
    /// ordine, quindi senza questo l'elenco cambierebbe a ogni apertura.
    fn sort(&mut self) {
        self.entries.sort_by(|a, b| {
            a.group
                .to_lowercase()
                .cmp(&b.group.to_lowercase())
                .then_with(|| a.name().to_lowercase().cmp(&b.name().to_lowercase()))
        });
    }

    /// Riporta una voce dal cestino al gruppo da cui era stata tolta.
    /// Il gruppo di partenza lo ricorda il database stesso (`PreviousParentGroup`,
    /// lo stesso campo che usa KeePassXC); se non esiste più, si torna nella radice.
    /// Restituisce il nome del gruppo in cui è finita.
    pub fn restore(&mut self, id: keepass::db::EntryId) -> Option<String> {
        let bin = self.bin_id()?;
        if !self.is_in_bin(id) {
            return None;
        }
        let previous = self.db.entry(id)?.previous_parent().map(|g| g.id());
        let target = previous
            .filter(|g| *g != bin && self.db.group(*g).is_some())
            .unwrap_or_else(|| self.db.root().id());
        self.db.entry_mut(id)?.move_to(target).ok()?;

        let name = self.db.group(target).map(|g| g.name.clone()).unwrap_or_default();
        if let Some(data) = self.entries.iter_mut().find(|d| d.id == id) {
            data.group = name.clone();
        }
        self.sort();
        self.selected = self.entries.iter().position(|e| e.id == id).unwrap_or(0);
        self.dirty = true;
        Some(name)
    }

    /// Riporta le modifiche fatte nella UI dentro il database in memoria.
    /// Le modifiche passano da `track_changes`, così la versione precedente
    /// finisce nella cronologia della voce come fa KeePassXC.
    fn apply(&mut self) {
        for data in &self.entries {
            let Some(mut e) = self.db.entry_mut(data.id) else {
                continue;
            };
            // prima si guarda cosa è cambiato: la cronologia va aperta una volta sola
            let title = (e.get_title().unwrap_or("") != data.title).then(|| data.title.clone());
            let user = (e.get_username().unwrap_or("") != data.user).then(|| data.user.clone());
            let url = (e.get_url().unwrap_or("") != data.url).then(|| data.url.clone());
            let password =
                (e.get_password().unwrap_or("") != data.password.expose()).then(|| data.password.expose().to_owned());
            let notes = (e.get(keepass::db::fields::NOTES).unwrap_or("") != data.notes).then(|| data.notes.clone());
            let otp =
                (e.get_raw_otp_value().unwrap_or("") != data.otp_url.expose()).then(|| data.otp_url.expose().to_owned());
            if title.is_none() && user.is_none() && url.is_none() && password.is_none() && notes.is_none() && otp.is_none() {
                continue;
            }

            let mut tracked = e.track_changes();
            if let Some(v) = title {
                tracked.set_unprotected(keepass::db::fields::TITLE, v);
            }
            if let Some(v) = user {
                tracked.set_unprotected(keepass::db::fields::USERNAME, v);
            }
            if let Some(v) = url {
                tracked.set_unprotected(keepass::db::fields::URL, v);
            }
            if let Some(v) = password {
                tracked.set_protected(keepass::db::fields::PASSWORD, v);
            }
            if let Some(v) = notes {
                tracked.set_unprotected(keepass::db::fields::NOTES, v);
            }
            if let Some(v) = otp {
                // se resta vuoto il campo va tolto, non salvato come stringa vuota
                if v.is_empty() {
                    tracked.as_mut().fields.remove(keepass::db::fields::OTP);
                } else {
                    tracked.set_unprotected(keepass::db::fields::OTP, v);
                }
            }
        }
    }

    /// Il cestino configurato nel database, se c'è; altrimenti lo crea nella
    /// radice e lo registra nei metadati, come fa KeePassXC al primo scarto.
    fn recycle_bin(&mut self) -> keepass::db::GroupId {
        if let Some(uuid) = self.db.meta.recyclebin_uuid {
            let id = keepass::db::GroupId::from_uuid(uuid);
            if self.db.group(id).is_some() {
                return id;
            }
        }
        let bin = {
            let mut root = self.db.root_mut();
            let mut g = root.add_group();
            g.name = "Cestino".to_owned();
            g.id()
        };
        self.db.meta.recyclebin_uuid = Some(bin.uuid());
        self.db.meta.recyclebin_enabled = Some(true);
        self.db.meta.recyclebin_changed = Some(keepass::db::Times::now());
        bin
    }

    /// Le voci eliminate finiscono in un cestino, quindi si possono recuperare.
    pub fn has_recycle_bin(&self) -> bool {
        self.db.meta.recyclebin_enabled != Some(false)
    }

    /// Il gruppo usato come cestino, se il database ne dichiara uno che esiste.
    pub fn bin_id(&self) -> Option<keepass::db::GroupId> {
        let uuid = self.db.meta.recyclebin_uuid?;
        let id = keepass::db::GroupId::from_uuid(uuid);
        self.db.group(id).map(|_| id)
    }

    /// La voce è già nel cestino? Allora eliminarla la distrugge davvero.
    pub fn is_in_bin(&self, id: keepass::db::EntryId) -> bool {
        self.bin_id()
            .map(|bin| self.db.entry(id).map(|e| e.parent().id() == bin).unwrap_or(false))
            .unwrap_or(false)
    }

    /// Quante voci giacciono nel cestino.
    pub fn bin_count(&self) -> usize {
        let Some(bin) = self.bin_id() else {
            return 0;
        };
        self.entries.iter().filter(|e| self.belongs_to(e, bin)).count()
    }

    fn belongs_to(&self, data: &EntryData, group: keepass::db::GroupId) -> bool {
        self.db.entry(data.id).map(|e| e.parent().id() == group).unwrap_or(false)
    }

    /// Svuota il cestino: quelle voci spariscono davvero. Restituisce quante erano.
    pub fn empty_bin(&mut self) -> usize {
        let Some(bin) = self.bin_id() else {
            return 0;
        };
        let doomed: Vec<keepass::db::EntryId> = self
            .entries
            .iter()
            .filter(|e| self.belongs_to(e, bin))
            .map(|e| e.id)
            .collect();
        if doomed.is_empty() {
            return 0;
        }
        for id in &doomed {
            if let Some(e) = self.db.entry_mut(*id) {
                e.remove();
            }
            self.db.deleted_objects.insert(id.uuid(), Some(keepass::db::Times::now()));
        }
        self.entries.retain(|e| !doomed.contains(&e.id));
        if self.entries.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.entries.len() {
            self.selected = self.entries.len() - 1;
        }
        self.dirty = true;
        doomed.len()
    }

    /// Elimina una voce: la sposta nel cestino, oppure la toglie davvero se
    /// siamo già nel cestino.
    pub fn delete(&mut self, id: keepass::db::EntryId) -> DeleteOutcome {
        let bin = self.recycle_bin();
        let already_in_bin = self.db.entry(id).map(|e| e.parent().id() == bin).unwrap_or(false);

        if !already_in_bin {
            if let Some(mut e) = self.db.entry_mut(id) {
                if e.move_to(bin).is_ok() {
                    let name = self.db.group(bin).map(|g| g.name.clone()).unwrap_or_default();
                    if let Some(data) = self.entries.iter_mut().find(|d| d.id == id) {
                        data.group = name;
                    }
                    return self.reselect(id, DeleteOutcome::InBin);
                }
            }
        }

        if let Some(e) = self.db.entry_mut(id) {
            e.remove();
        }
        // come KeePassXC: la voce eliminata resta segnata tra gli oggetti cancellati,
        // così una sincronizzazione con un altro dispositivo sa che è sparita
        self.db.deleted_objects.insert(id.uuid(), Some(keepass::db::Times::now()));

        let pos = self.entries.iter().position(|e| e.id == id);
        if let Some(pos) = pos {
            self.entries.remove(pos);
        }
        if self.entries.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.entries.len() {
            self.selected = self.entries.len() - 1;
        } else if pos.is_some_and(|p| p < self.selected) {
            self.selected -= 1;
        }
        self.dirty = true;
        DeleteOutcome::Removed
    }

    /// Dopo uno spostamento cambia l'ordine: ritrova la voce e tienila selezionata.
    fn reselect(&mut self, id: keepass::db::EntryId, outcome: DeleteOutcome) -> DeleteOutcome {
        self.sort();
        self.selected = self.entries.iter().position(|e| e.id == id).unwrap_or(0);
        self.dirty = true;
        outcome
    }

    /// Riporta le modifiche fatte nella UI dentro il database in memoria.
    /// Le modifiche passano da `track_changes`, così la versione precedente
    /// finisce nella cronologia della voce come fa KeePassXC.
    /// Salva solo se c'è qualcosa da salvare. Serve prima di bloccare o chiudere:
    /// riscrivere il file quando non è cambiato niente è rumore inutile.
    /// Restituisce `true` se ha scritto.
    pub fn flush(&mut self) -> Result<bool, String> {
        if !self.dirty {
            return Ok(false);
        }
        self.save().map(|_| true)
    }

    /// Scrittura atomica: file temporaneo, fsync, rinomina sopra l'originale.
    /// Se qualcosa va storto a metà, il database precedente resta intatto.
    /// Restituisce una nota da mostrare quando c'è stato un cambio di formato.
    pub fn save(&mut self) -> Result<Option<String>, String> {
        self.apply();
        let mut buf = Vec::new();
        let mut note = None;

        if let Err(e) = self.db.save(&mut buf, self.key.clone()) {
            match e {
                // Il motore sa riscrivere solo KDBX 4: un database 3.x viene
                // convertito al primo salvataggio, tenendo una copia dell'originale.
                keepass::db::DatabaseSaveError::UnsupportedVersion(_) => {
                    let mut upgraded = self.db.clone();
                    upgraded.config.version = keepass::CURRENT_TARGET_DATABASE_VERSION;
                    buf.clear();
                    upgraded
                        .save(&mut buf, self.key.clone())
                        .map_err(|e| format!("conversione KDBX 4 fallita: {e}"))?;
                    self.db = upgraded;
                    let backup = format!("{}.bak", self.path);
                    std::fs::copy(&self.path, &backup)
                        .map_err(|e| format!("copia di sicurezza in {backup} fallita: {e}"))?;
                    note = Some("convertito in KDBX 4".to_owned());
                }
                other => return Err(format!("il formato non permette la scrittura: {other}")),
            }
        }

        let tmp = format!("{}.tmp", self.path);
        let mut f = File::create(&tmp).map_err(|e| format!("non riesco a scrivere {tmp}: {e}"))?;
        f.write_all(&buf).map_err(|e| format!("scrittura interrotta: {e}"))?;
        f.sync_all().map_err(|e| format!("dati non scaricati su disco: {e}"))?;
        drop(f);
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("sostituzione fallita: {e}"))?;
        self.dirty = false;
        Ok(note)
    }
}

pub fn build_vault(path: &str, password: &str, keyfile: Option<&str>) -> Result<Vault, String> {
    let mut file = File::open(path).map_err(|e| format!("Non riesco ad aprire {path}: {e}"))?;
    let mut key = keepass::DatabaseKey::new();
    if !password.is_empty() {
        key = key.with_password(password);
    }
    if let Some(kf) = keyfile {
        let mut f = File::open(kf).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => format!("File chiave non trovato: {kf}"),
            _ => format!("File chiave illeggibile ({kf}): {e}"),
        })?;
        key = key
            .with_keyfile(&mut f)
            .map_err(|e| format!("File chiave rifiutato: {e}"))?;
    }
    let db = keepass::Database::open(&mut file, key.clone())
        .map_err(|e| format!("Database non aperto: {e}"))?;

    let entries = db
        .iter_all_entries()
        .map(|e| EntryData {
            id: e.id(),
            title: e.get_title().unwrap_or("").to_owned(),
            user: e.get_username().unwrap_or("").to_owned(),
            password: Secret::new(e.get_password().unwrap_or("")),
            url: e.get_url().unwrap_or("").to_owned(),
            notes: e.get(keepass::db::fields::NOTES).unwrap_or("").to_owned(),
            otp_url: Secret::new(e.get_raw_otp_value().unwrap_or("")),
            group: e.parent().name.clone(),
        })
        .collect::<Vec<_>>();
    let mut vault = Vault { path: path.to_owned(), db, key, entries, selected: 0, dirty: false };
    vault.sort();
    Ok(vault)
}

/// Riga di stato: formato del file e derivazione della chiave, letti dal database
/// invece che scritti a mano (un KDBX 3.1 con AES-KDF non è Argon2id).
pub fn vault_format(v: &Vault) -> String {
    let version = match &v.db.config.version {
        keepass::DatabaseVersion::KDB4(_) => "KDBX 4",
        keepass::DatabaseVersion::KDB3(_) => "KDBX 3.1",
        keepass::DatabaseVersion::KDB2(_) => "KDBX 2",
        keepass::DatabaseVersion::KDB(_) => "KDB",
    };
    let kdf = match &v.db.config.kdf_config {
        keepass::config::KdfConfig::Argon2 { .. } => "Argon2",
        keepass::config::KdfConfig::Aes { .. } => "AES-KDF",
        _ => "KDF",
    };
    format!("{version} · {kdf}")
}

pub fn vault_status(v: &Vault) -> String {
    format!("sbloccato · {}", vault_format(v))
}

