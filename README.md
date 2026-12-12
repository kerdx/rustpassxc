# RustPassXC

Password manager per Linux, scritto in Rust, che apre e riscrive gli **stessi file `.kdbx`
di KeePassXC**. Interfaccia disegnata a mano con egui: due temi, icone a tratto, nessun
asset scaricato a runtime.

![Vault, tema scuro](docs/screenshot-dark.png)

## Stato

MVP funzionante, pensato per il desktop Linux (X11 e Wayland via Xwayland/glow). Il codice
di KeePassXC non viene riusato: si replica il comportamento, non l'implementazione.
L'interfaccia è **in italiano**.

Cosa fa oggi:

- **Apertura** di un `.kdbx` con password principale, con file chiave, o entrambi; il
  percorso si può scrivere, scegliere con il selettore di sistema o ricordare tra un avvio
  e l'altro.
- **Elenco e ricerca**: titolo, utente, URL e gruppo; filtro per gruppo; navigazione da
  tastiera.
- **Inspector**: campi modificabili con copia, occhio e dado; barra di robustezza in bit;
  note multilinea.
- **Codici TOTP**: riga con codice, barra del tempo che resta e copia; il link `otpauth://`
  si può incollare anche come segreto base32 nudo.
- **Generatore**: 24 caratteri con classi garantite, niente caratteri ambigui.
- **Modifiche**: `Ctrl S` scrive in modo atomico (temporaneo, `fsync`, rinomina); le versioni
  precedenti finiscono nella cronologia della voce; un KDBX 3.x viene convertito al primo
  salvataggio lasciando una copia `.bak`.
- **Voci**: nuova, duplicata (`Ctrl D`), eliminata nel cestino, ripristinata nel gruppo di
  partenza (`PreviousParentGroup`, lo stesso campo di KeePassXC), cestino svuotabile.
- **Sicurezza d'uso**: ogni copia sparisce dagli appunti dopo 30 secondi (e solo se è
  ancora la nostra); blocco manuale (`Ctrl L`) e automatico per inattività; i segreti
  vivono in un tipo che azzera il buffer alla caduta.
- **Link**: il globo nel campo URL apre il link nel browser di sistema, solo `http`/`https`.

Fuori da questo MVP, dichiarato: autotype, integrazione con estensioni browser, YubiKey,
import/export, sincronizzazione, creazione e riordino dei gruppi, vista della cronologia,
allegati.

## Requisiti

- Linux con sessione grafica X11 o Wayland
- Rust stable (edizione 2021)
- Librerie di sviluppo per `winit`:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev
```

Il selettore di file usa `rfd` con backend `xdg-portal`: non serve GTK.

## Compilare ed eseguire

```sh
cargo build --release
./target/release/rustpassxc
```

In sviluppo `cargo run` è sufficiente; il profilo `dev` ha `opt-level = 1` per non
trascinarsi.

## Test

```sh
cargo test
```

Coprono il giro completo sul file: round-trip, conversione KDBX 3.1 → 4, cronologia,
cestino e ripristino, duplicazione, TOTP (vettore RFC 6238), file chiave, scrittura
atomica fallita, generatore e impostazioni. Il fixture in `tests/fixtures/` è un database
generato con `keepassxc-cli` che contiene **solo dati finti** (password `vibe-demo`).

## Variabili d'ambiente (solo sviluppo)

Servono agli script di cattura, non all'uso normale:

| Variabile | Effetto |
|---|---|
| `RP_DB`, `RP_KEYFILE`, `RP_PW` | database, file chiave e password con cui partire |
| `RP_THEME` | `light` per il tema chiaro |
| `RP_QUERY`, `RP_GROUP`, `RP_REVEAL` | ricerca iniziale, filtro, password in chiaro |
| `RP_CONFIRM`, `RP_EMPTY`, `RP_OTP_EDIT`, `RP_IDLE` | stati particolari per le prove |

## Sicurezza: cosa è dichiarato

- Nessuna richiesta di rete: l'app non parla con niente.
- Il file si scrive su temporaneo, si forza su disco e solo allora sostituisce l'originale.
- I segreti sono in un tipo `Secret` che si azzera alla caduta e non si stampa mai nei log.
- Limiti noti e scritti in `DESIGN.md`: una `String` può riallocare lasciando il buffer
  vecchio nella memoria liberata; egui tiene il testo dei campi per l'annullamento durante
  la sessione; il testo dato agli appunti appartiene al gestore di sistema, per questo si
  svuota dopo 30 secondi.

## Documenti

- [PRODUCT.md](PRODUCT.md) — a chi serve, cosa promette, cosa non fa.
- [DESIGN.md](DESIGN.md) — scelte visive e di comportamento, con i limiti dichiarati.
- [assets/fonts/NOTICE.md](assets/fonts/NOTICE.md) — font inclusi e loro licenza.

## Licenza

Codice sotto **MIT** (vedi [`LICENSE`](LICENSE)). I tre font inclusi sono sotto SIL Open
Font License 1.1: dettagli e copyright in [`assets/fonts/NOTICE.md`](assets/fonts/NOTICE.md).
