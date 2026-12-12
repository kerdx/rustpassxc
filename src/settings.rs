//! Impostazioni minime, salvate in un file di testo leggibile.
//!
//! Niente formato binario e nessuna dipendenza: un file `chiave = valore` che
//! si può aprire, correggere a mano e cancellare senza rompere niente.
//! Le variabili d'ambiente `RP_DB` e `RP_IDLE` restano più forti del file, così
//! gli script di prova continuano a funzionare.

use std::path::{Path, PathBuf};

/// Quello che l'app ricorda tra un avvio e l'altro.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Ultimo database aperto, per non doverlo riscrivere ogni volta.
    pub last_database: Option<String>,
    /// Ultimo file chiave usato. È un percorso, non un segreto: la chiave resta
    /// sul disco dell'utente e qui non se ne copia il contenuto.
    pub last_keyfile: Option<String>,
    /// Secondi di inattività prima del blocco automatico.
    pub lock_seconds: Option<u64>,
}

impl Settings {
    /// Legge il file; un file mancante o illeggibile vale come "niente impostazioni".
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut out = Settings::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                // il valore può contenere '=', quindi si tiene tutto il resto
                "ultimo_database" if !value.is_empty() => out.last_database = Some(value.to_owned()),
                "ultimo_file_chiave" if !value.is_empty() => out.last_keyfile = Some(value.to_owned()),
                "blocco_secondi" => out.lock_seconds = value.parse().ok(),
                _ => {}
            }
        }
        out
    }

    pub fn render(&self) -> String {
        let mut out = String::from("# RustPassXC\n");
        if let Some(db) = &self.last_database {
            out.push_str(&format!("ultimo_database = {db}\n"));
        }
        if let Some(kf) = &self.last_keyfile {
            out.push_str(&format!("ultimo_file_chiave = {kf}\n"));
        }
        if let Some(secs) = self.lock_seconds {
            out.push_str(&format!("blocco_secondi = {secs}\n"));
        }
        out
    }

    /// Scrive il file creando la cartella se serve. Scrittura atomica, come per
    /// il database: se qualcosa va storto il file vecchio resta.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.render())?;
        std::fs::rename(&tmp, path)
    }
}

/// Dove vivono le impostazioni: `$XDG_CONFIG_HOME/rustpassxc/settings`,
/// altrimenti `~/.config/rustpassxc/settings`.
pub fn config_path() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| Path::new(&h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("rustpassxc").join("settings")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_giro_avanti_e_indietro_tiene_tutto() {
        let s = Settings {
            last_database: Some("/home/tizio/Chiavi/mio.kdbx".to_owned()),
            last_keyfile: Some("/home/tizio/Chiavi/mio.key".to_owned()),
            lock_seconds: Some(120),
        };
        assert_eq!(Settings::parse(&s.render()), s);
    }

    #[test]
    fn righe_storte_non_rovinano_il_resto() {
        let testo = "# commento\n\nspazzatura\n = \nblocco_secondi = 90\nchiave_ignota = 5\n";
        let s = Settings::parse(testo);
        assert_eq!(s.lock_seconds, Some(90));
        assert_eq!(s.last_database, None);
        assert_eq!(s.last_keyfile, None);
    }

    #[test]
    fn un_percorso_con_uguali_non_si_spezza() {
        let s = Settings::parse("ultimo_database = /tmp/a=b/c.kdbx\nultimo_file_chiave = /tmp/a=b/c.key\n");
        assert_eq!(s.last_database.as_deref(), Some("/tmp/a=b/c.kdbx"));
        assert_eq!(s.last_keyfile.as_deref(), Some("/tmp/a=b/c.key"));
    }

    #[test]
    fn il_file_si_scrive_e_si_rilegge() {
        let dir = std::env::temp_dir().join(format!("rustpassxc-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("config").join("settings");
        let s = Settings {
            last_database: Some("/tmp/prova.kdbx".to_owned()),
            last_keyfile: Some("/tmp/prova.key".to_owned()),
            lock_seconds: Some(60),
        };
        s.save(&path).expect("scrittura");
        assert_eq!(Settings::load(&path), s);
        // nessun file temporaneo lasciato in giro
        assert!(!path.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_numero_storto_vale_come_assente() {
        assert_eq!(Settings::parse("blocco_secondi = presto\n").lock_seconds, None);
    }
}
