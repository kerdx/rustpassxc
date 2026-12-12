//! Test di scrittura sul database: quello che l'app fa quando premi Ctrl S.
//!
//! Il fixture `keepassxc-2.8-kdbx31.kdbx` è un database KDBX 3.1 generato da
//! KeePassXC 2.8.0 con `keepassxc-cli db-create`, password `vibe-demo`, tre voci
//! finte: serve a provare la conversione a KDBX 4 che il motore fa al salvataggio.

use rustpassxc::vault::{build_vault, normalize_otp_input, otp_from_raw, DeleteOutcome, Secret};
use std::path::{Path, PathBuf};

const PW: &str = "vibe-demo";

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustpassxc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("cartella temporanea");
    dir
}

/// Un KDBX 4 scritto dal nostro stesso motore, per isolare il giro di
/// andata e ritorno dalla conversione di formato.
fn make_kdbx4(path: &Path) {
    let mut db = keepass::Database::new();
    {
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.set_unprotected(keepass::db::fields::TITLE, "Email");
        e.set_unprotected(keepass::db::fields::USERNAME, "mario@example.com");
        e.set_protected(keepass::db::fields::PASSWORD, "vecchia-password");
    }
    let mut buf = Vec::new();
    db.save(&mut buf, keepass::DatabaseKey::new().with_password(PW))
        .expect("scrittura del fixture");
    std::fs::write(path, buf).expect("fixture su disco");
}

#[test]
fn modifiche_e_nuova_voce_finiscono_nel_file() {
    let dir = temp_dir("kdbx4");
    let path = dir.join("vault.kdbx");
    make_kdbx4(&path);
    let p = path.to_str().unwrap();

    let mut v = build_vault(p, PW, None).expect("apertura");
    assert_eq!(v.entries.len(), 1);
    assert!(!v.dirty, "un database appena aperto non ha modifiche");

    v.entries[0].title = "Email modificata".to_owned();
    v.entries[0].password = Secret::new("password-nuova");
    v.dirty = true;
    v.add_entry();
    v.entries[v.selected].title = "Voce aggiunta".to_owned();
    v.entries[v.selected].password = Secret::new("altra-password");

    let note = v.save().expect("salvataggio");
    assert_eq!(note, None, "un KDBX 4 non ha bisogno di conversioni");
    assert!(!v.dirty, "dopo il salvataggio non restano modifiche pendenti");
    assert!(!Path::new(&format!("{p}.tmp")).exists(), "file temporaneo rimasto in giro");

    let re = build_vault(p, PW, None).expect("riapertura");
    assert_eq!(re.entries.len(), 2);
    let email = re.entries.iter().find(|e| e.title == "Email modificata").expect("titolo non salvato");
    assert_eq!(email.password.expose(), "password-nuova");
    assert_eq!(email.user, "mario@example.com", "un campo non toccato è stato rovinato");
    assert!(re.entries.iter().any(|e| e.title == "Voce aggiunta"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kdbx3_viene_convertito_e_l_originale_resta() {
    let dir = temp_dir("convert");
    let path = dir.join("vault.kdbx");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keepassxc-2.8-kdbx31.kdbx");
    std::fs::copy(&src, &path).expect("copia del fixture");
    let before = std::fs::read(&path).unwrap();
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    assert_eq!(v.entries.len(), 3);
    v.entries[0].title = "Titolo convertito".to_owned();

    let note = v.save().expect("salvataggio con conversione");
    assert_eq!(note.as_deref(), Some("convertito in KDBX 4"));

    let after = std::fs::read(&path).unwrap();
    assert_eq!(&after[8..12], &[0x01, 0x00, 0x04, 0x00], "il file non è KDBX 4.x");

    let bak = std::fs::read(format!("{p}.bak")).expect("manca la copia di sicurezza");
    assert_eq!(bak, before, "la copia di sicurezza non è l'originale");

    let re = build_vault(&p, PW, None).expect("riapertura dopo conversione");
    assert_eq!(re.entries.len(), 3, "la conversione ha perso voci");
    assert!(re.entries.iter().any(|e| e.title == "Titolo convertito"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn salvataggio_fallito_non_tocca_il_database() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("readonly");
    let path = dir.join("vault.kdbx");
    make_kdbx4(&path);
    let p = path.to_str().unwrap().to_owned();
    let before = std::fs::read(&path).unwrap();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    v.entries[0].title = "non deve arrivare su disco".to_owned();
    v.dirty = true;

    // cartella di sola lettura: la scrittura del file temporaneo deve fallire
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let esito = v.save();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(esito.is_err(), "il salvataggio doveva fallire");
    assert_eq!(std::fs::read(&path).unwrap(), before, "il database è stato alterato");
    assert!(v.dirty, "le modifiche pendenti devono restare segnate");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn la_versione_precedente_finisce_nella_cronologia() {
    let dir = temp_dir("history");
    let path = dir.join("vault.kdbx");
    make_kdbx4(&path);
    let p = path.to_str().unwrap();

    let mut v = build_vault(p, PW, None).expect("apertura");
    v.entries[0].title = "Email rinominata".to_owned();
    v.save().expect("salvataggio");

    let re = build_vault(p, PW, None).expect("riapertura");
    let entry = re
        .db
        .iter_all_entries()
        .find(|e| e.get_title() == Some("Email rinominata"))
        .expect("voce rinominata sparita");
    let old = entry.historical(0).expect("manca la versione precedente");
    assert_eq!(old.get_title(), Some("Email"), "la cronologia non tiene il titolo vecchio");
    assert_eq!(old.get_password(), Some("vecchia-password"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn voce_eliminata_finisce_nel_cestino() {
    let dir = temp_dir("bin");
    let path = dir.join("vault.kdbx");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keepassxc-2.8-kdbx31.kdbx"),
        &path,
    )
    .expect("copia del fixture");
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    assert_eq!(v.entries.len(), 3);
    assert!(v.has_recycle_bin());
    let id = v.entries[1].id;
    let name = v.entries[1].name().to_owned();
    v.selected = 1;

    assert_eq!(v.delete(id), DeleteOutcome::InBin, "la voce doveva andare nel cestino");
    assert_eq!(v.entries.len(), 3, "il cestino non deve far sparire la voce dall'elenco");
    let moved = v.entries.iter().find(|e| e.id == id).expect("voce sparita del tutto");
    assert_eq!(moved.group, "Cestino");
    assert!(v.dirty);

    v.save().expect("salvataggio");
    let re = build_vault(&p, PW, None).expect("riapertura");
    let back = re.entries.iter().find(|e| e.name() == name).expect("voce persa con il salvataggio");
    assert_eq!(back.group, "Cestino", "il gruppo cestino non è stato salvato");
    assert!(re.has_recycle_bin());
    assert_eq!(re.entries.len(), 3, "il cestino sposta la voce, non la moltiplica");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dal_cestino_la_voce_sparisce_davvero() {
    let dir = temp_dir("purge");
    let path = dir.join("vault.kdbx");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keepassxc-2.8-kdbx31.kdbx"),
        &path,
    )
    .expect("copia del fixture");
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    let id = v.entries[0].id;
    let name = v.entries[0].name().to_owned();
    v.selected = 0;
    assert_eq!(v.delete(id), DeleteOutcome::InBin);

    // seconda eliminazione: eravamo già nel cestino
    assert_eq!(v.delete(id), DeleteOutcome::Removed);
    assert_eq!(v.entries.len(), 2);
    assert!(v.entries.iter().all(|e| e.name() != name));

    v.save().expect("salvataggio");
    let re = build_vault(&p, PW, None).expect("riapertura");
    assert_eq!(re.entries.len(), 2);
    assert!(re.entries.iter().all(|e| e.name() != name));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn svuotare_il_cestino_cancella_le_voci() {
    let dir = temp_dir("empty");
    let path = dir.join("vault.kdbx");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keepassxc-2.8-kdbx31.kdbx"),
        &path,
    )
    .expect("copia del fixture");
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    let a = v.entries[0].id;
    let b = v.entries[1].id;
    assert_eq!(v.delete(a), DeleteOutcome::InBin);
    assert_eq!(v.delete(b), DeleteOutcome::InBin);
    assert_eq!(v.bin_count(), 2, "il cestino non conta le voci che ci sono dentro");
    assert_eq!(v.entries.len(), 3, "spostare nel cestino non toglie voci dall'elenco");

    assert_eq!(v.empty_bin(), 2);
    assert_eq!(v.entries.len(), 1, "l'elenco in memoria non è stato ripulito");
    assert_eq!(v.bin_count(), 0);
    assert_eq!(v.empty_bin(), 0, "svuotare due volte non deve fare danni");

    v.save().expect("salvataggio");
    let re = build_vault(&p, PW, None).expect("riapertura");
    assert_eq!(re.entries.len(), 1, "il cestino svuotato è tornato dal file");
    assert_eq!(re.bin_count(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn codice_totp_e_note_vanno_e_tornano() {
    let dir = temp_dir("otp");
    let path = dir.join("vault.kdbx");
    make_kdbx4(&path);
    let p = path.to_str().unwrap().to_owned();
    let mut v = build_vault(&p, PW, None).expect("apertura");

    // vettore di prova RFC 6238: segreto di "12345678901234567890", SHA1, 8 cifre
    let url = "otpauth://totp/RFC?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8&period=30";
    // la UI è la fonte di verità: il campo si scrive sulla voce, non nel database
    v.entries[0].otp_url = Secret::new(url);
    v.entries[0].notes = "nota con accenti: perché sì".to_owned();
    v.dirty = true;

    let otp = otp_from_raw(v.entries[0].otp_url.expose(), 59).expect("il codice doveva essere calcolabile");
    assert_eq!(otp.code, "94287082", "codice diverso dal vettore RFC 6238");
    assert_eq!((otp.period, otp.remaining), (30, 1));

    v.save().expect("salvataggio");
    let re = build_vault(&p, PW, None).expect("riapertura");
    assert_eq!(re.entries[0].notes, "nota con accenti: perché sì", "le note non sono state salvate");
    assert_eq!(re.entries[0].otp_url.expose(), url, "il campo otp è andato perso o storpiato");
    assert_eq!(otp_from_raw(re.entries[0].otp_url.expose(), 59).unwrap().code, "94287082");
}

#[test]
fn un_segreto_incollato_nudo_diventa_un_link() {
    // chi incolla solo il segreto base32 deve ritrovarsi un campo che il motore legge
    let link = normalize_otp_input("JBSWY3DPEHPK3PXP", "Email lavoro");
    assert!(link.starts_with("otpauth://totp/"), "link inatteso: {link}");
    assert!(link.contains("secret=JBSWY3DPEHPK3PXP"), "segreto perso: {link}");
    assert!(otp_from_raw(&link, 59).is_some(), "il link costruito non è leggibile");

    // un link già completo non va toccato
    let full = "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&period=60&digits=8";
    assert_eq!(normalize_otp_input(full, "x"), full);
    // spazi e righe vuote spariscono, il padding viene aggiunto
    let padded = normalize_otp_input("JBSWY3DP EHPK3PXP\n", "y");
    assert!(padded.contains("secret=JBSWY3DPEHPK3PXP"), "segreto sporco: {padded}");
    assert_eq!(normalize_otp_input("   ", "y"), "");
}

/// KDBX 4 con un gruppo «Lavoro» e una voce dentro: serve a vedere se un
/// ripristino sa tornare dove la voce stava, e non solo nella radice.
fn make_kdbx4_con_gruppo(path: &Path) {
    let mut db = keepass::Database::new();
    {
        let mut root = db.root_mut();
        let mut g = root.add_group();
        g.name = "Lavoro".to_owned();
        let mut e = g.add_entry();
        e.set_unprotected(keepass::db::fields::TITLE, "Email");
        e.set_unprotected(keepass::db::fields::USERNAME, "mario@example.com");
        e.set_unprotected(keepass::db::fields::URL, "https://mail.example");
        e.set_protected(keepass::db::fields::PASSWORD, "vecchia-password");
        e.set_unprotected(keepass::db::fields::NOTES, "due righe\ndi note");
    }
    let mut buf = Vec::new();
    db.save(&mut buf, keepass::DatabaseKey::new().with_password(PW))
        .expect("scrittura del fixture");
    std::fs::write(path, buf).expect("fixture su disco");
}

#[test]
fn un_database_con_file_chiave_si_apre_solo_con_quella_chiave() {
    let dir = temp_dir("keyfile");
    let db_path = dir.join("vault.kdbx");
    let key_path = dir.join("chiave.key");
    // il formato accetta un file qualsiasi: qui un testo, come farebbe KeePassXC
    std::fs::write(&key_path, "chiave-di-prova\n").expect("chiave su disco");

    let mut db = keepass::Database::new();
    {
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.set_unprotected(keepass::db::fields::TITLE, "Con chiave");
        e.set_protected(keepass::db::fields::PASSWORD, "segreta");
    }
    let mut file = std::fs::File::open(&key_path).expect("lettura chiave");
    let key = keepass::DatabaseKey::new()
        .with_keyfile(&mut file)
        .expect("chiave valida");
    let mut buf = Vec::new();
    db.save(&mut buf, key).expect("scrittura del fixture");
    std::fs::write(&db_path, buf).expect("fixture su disco");

    let p = db_path.to_str().unwrap().to_owned();
    let k = key_path.to_str().unwrap().to_owned();

    let v = build_vault(&p, "", Some(&k)).expect("apertura con la sua chiave");
    assert_eq!(v.entries.len(), 1);
    assert_eq!(v.entries[0].title, "Con chiave");

    assert!(build_vault(&p, "", None).is_err(), "senza chiave il database non si apre");
    assert!(
        build_vault(&p, "", Some("/tmp/chiave-che-non-esiste.key")).is_err(),
        "una chiave che non c'è deve dare errore, non panico"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn una_voce_del_cestino_torna_al_suo_gruppo() {
    let dir = temp_dir("restore");
    let path = dir.join("vault.kdbx");
    make_kdbx4_con_gruppo(&path);
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    assert_eq!(v.entries.len(), 1);
    assert_eq!(v.entries[0].group, "Lavoro");
    let id = v.entries[0].id;

    assert_eq!(v.delete(id), DeleteOutcome::InBin);
    assert_eq!(v.entries[0].group, "Cestino");
    assert_eq!(v.restore(id), Some("Lavoro".to_owned()), "il gruppo di partenza era noto");
    assert_eq!(v.entries[0].group, "Lavoro");
    assert!(!v.is_in_bin(id));
    assert!(v.dirty);

    v.save().expect("salvataggio");
    let mut re = build_vault(&p, PW, None).expect("riapertura");
    assert_eq!(re.entries.len(), 1);
    assert_eq!(re.entries[0].group, "Lavoro", "il ripristino non è stato salvato");
    assert!(!re.is_in_bin(re.entries[0].id));
    assert_eq!(re.restore(re.entries[0].id), None, "una voce fuori dal cestino non si ripristina");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn duplicare_una_voce_copia_i_campi_senza_toccare_l_originale() {
    let dir = temp_dir("dup");
    let path = dir.join("vault.kdbx");
    make_kdbx4_con_gruppo(&path);
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    let original = v.entries[0].id;
    let copy_id = v.duplicate(original).expect("duplicazione");

    assert_ne!(copy_id, original);
    assert_eq!(v.entries.len(), 2);
    let copy = v.entries.iter().find(|e| e.id == copy_id).expect("la copia non c'è");
    assert_eq!(copy.title, "Email (copia)");
    assert_eq!(copy.user, "mario@example.com");
    assert_eq!(copy.url, "https://mail.example");
    assert_eq!(copy.password.expose(), "vecchia-password");
    assert_eq!(copy.notes, "due righe\ndi note");
    assert_eq!(copy.group, "Lavoro");
    assert!(v.dirty);

    // l'originale non si sposta e non si modifica
    let still = v.entries.iter().find(|e| e.id == original).expect("originale sparito");
    assert_eq!(still.title, "Email");
    // una copia nasce senza cronologia: non è una modifica della stessa voce
    assert!(v.db.entry(copy_id).expect("copia nel database").historical(0).is_none());

    v.save().expect("salvataggio");
    let re = build_vault(&p, PW, None).expect("riapertura");
    assert_eq!(re.entries.len(), 2, "la copia non è finita nel file");
    let titles: Vec<&str> = re.entries.iter().map(|e| e.title.as_str()).collect();
    assert!(titles.contains(&"Email") && titles.contains(&"Email (copia)"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn flush_salva_solo_quando_serve() {
    let dir = temp_dir("flush");
    let path = dir.join("vault.kdbx");
    make_kdbx4(&path);
    let p = path.to_str().unwrap().to_owned();

    let mut v = build_vault(&p, PW, None).expect("apertura");
    let before = std::fs::read(&path).unwrap();

    // niente da salvare: non deve nemmeno toccare il file
    assert!(!v.flush().expect("flush a vuoto"), "ha scritto senza modifiche");
    assert_eq!(std::fs::read(&path).unwrap(), before, "il file è cambiato senza motivo");

    // con una modifica invece scrive
    v.entries[0].title = "Titolo prima del blocco".to_owned();
    v.dirty = true;
    assert!(v.flush().expect("flush con modifiche"), "non ha scritto quello che c'era da scrivere");
    assert!(!v.dirty);

    let re = build_vault(&p, PW, None).expect("riapertura");
    assert_eq!(re.entries[0].title, "Titolo prima del blocco");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn un_segreto_non_si_stampa() {
    let s = Secret::new("password-molto-segreta");
    let stampato = format!("{s:?}");
    assert!(!stampato.contains("molto"), "il Debug stampa il segreto: {stampato}");
    assert!(!stampato.contains("password"), "il Debug stampa il segreto: {stampato}");
    // ma si può ancora leggere quando serve
    assert_eq!(s.expose(), "password-molto-segreta");
    assert_eq!(s, Secret::new("password-molto-segreta"));
}
