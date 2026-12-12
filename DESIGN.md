# Design

<!-- impeccable:design-schema 1 -->

## World — "Cassaforte di precisione"

Un password manager è uno strumento: l'ambizione si esprime come precisione, non come decorazione. Il registro è quello di uno strumento svizzero o di un foglio di banca privata: superfici calde, un solo accento (ottone sul scuro, inchiostro sul chiaro), tipografia editoriale per i titoli e monospazio per tutto ciò che è un segreto, un numero o un percorso. Niente vetri sfuocati, niente gradienti arcobaleno, niente icone colorate: il contrasto viene dalla scala dei toni e dalle linee da 1px.

L'anti-riferimento è KeePassXC 2.8.0: toolbar di 14 icone mute, sette colonne che troncano tutto, un grigio unico, nessuna gerarchia di superfici.

## Temi: scuro e chiaro

Il tema è una proprietà del prodotto, non un extra: entrambi sono di prima classe, si scelgono in `Visualizza → Tema` con `Sistema · Chiaro · Scuro` (default: sistema) e si applicano senza riavvio. Nessun colore è cablato in un widget: ogni widget legge i token del tema attivo.

### Scuro (default notturno)

| Token | Valore | Uso |
|---|---|---|
| `bg` | `#0F1012` | fondo, area elenco |
| `surface-1` | `#16181B` | rail, inspector, barre |
| `surface-2` | `#1C1F23` | campi, chip, riga in hover |
| `surface-3` | `#23272C` | voce selezionata nel rail |
| `line` | `rgba(255,255,255,.07)` | separatori |
| `line-strong` | `rgba(255,255,255,.12)` | bordi dei controlli |
| `text-1` | `#E9EAEC` | titoli e valori |
| `text-2` | `#AEB4BC` | testo secondario |
| `text-3` | `#8A9199` | etichette e metadati (≥4.5:1 su `surface-1`) |
| `accent` (ottone) | `#C6A972` | accento: primaria, stato attivo, focus |
| `accent-dim` | `rgba(198,169,114,.12)` | fondo della riga selezionata |
| `danger` | `#E06A5F` | sole azioni distruttive |
| `ok` | `#7FB08A` | solo stato "sbloccato" |

### Chiaro

| Token | Valore | Uso |
|---|---|---|
| `bg` | `#FFFFFF` | area elenco (la superficie più chiara, è il contenuto) |
| `surface-1` | `#F7F3EC` | rail, inspector, status bar (carta calda) |
| `surface-2` | `#F6F2EA` | campi, chip |
| `surface-3` | `#EFEAE2` | voce selezionata nel rail |
| `line` | `rgba(28,24,18,.09)` | separatori |
| `line-strong` | `rgba(28,24,18,.17)` | bordi dei controlli |
| `text-1` | `#17181A` | titoli e valori |
| `text-2` | `#4C5054` | testo secondario |
| `text-3` | `#6E7276` | etichette e metadati (≥4.5:1 su `surface-1`) |
| `accent` (inchiostro) | `#23262B` | bottoni, barra di selezione, focus; testo sul bottone `#FBF9F5` |
| `accent-dim` | `rgba(35,38,43,.07)` | fondo della riga selezionata |
| `danger` | `#B23B32` | azioni distruttive |
| `ok` | `#2F7A52` | stato "sbloccato" |

Il tema chiaro **non usa l'ottone**: su carta diventa senape. L'accento del chiaro è inchiostro `#23262B`, con testo panna `#FBF9F5` sul bottone. L'ottone resta l'accento del solo tema scuro, dove è luce su fondo e non pigmento su carta.

Regole che valgono in entrambi i temi: un solo accento per schermata; se un elemento non è cliccabile o non è selezionato non porta l'accento; rosso e verde restano liberi di significare pericolo e sicurezza, quindi nessun accento può essere rosso o verde.

## Tipografia

| Ruolo | Font | Dettagli |
|---|---|---|
| Titoli di schermata, titolo voce | Instrument Serif 400 | 21–33px, interlinea 1.12–1.15, tracking 0.005em |
| Interfaccia (etichette, righe, azioni) | Inter 400/500/600 | 13px corpo; 9.5–10.5px maiuscoletto con tracking .09–.12em per le etichette |
| Segreti, URL, date, scorciatoie | JetBrains Mono | 11–13.5px, numeri tabulari, `.22em` di tracking sulle password mascherate |

Il serif compare solo dove c'è un titolo da leggere: mai in una cella di tabella, mai in un'etichetta. Il mono compare solo per dati, mai per prosa.

## Icone

Tre regole, e nessuna eccezione:

1. **A tratto, mai piene.** Spessore 1.1–1.4px, coordinate normalizzate 0..1, disegnate con `Shape` in `src/icons.rs`. Nessun font di icone, nessun SVG da convertire, nessun asset da scaricare. Colore: `text-3` a riposo, `text-2` in hover, `accent` quando l'elemento è attivo.
2. **Un'icona dove toglie ambiguità**, non dove decora: campi (`User`, `Key`, `Link`), copia, ricerca, cartella dei gruppi, più su "Nuova voce". Niente icone davanti a ogni titolo o a ogni voce di menu.
3. **I servizi non usano favicon scaricate.** Chiedere `github.com/favicon.ico` direbbe a GitHub che hai un account lì: la tile è un **monogramma locale** su `surface-2`, ricavato dal dominio (`github.com` → `GT`), con testo in mono 10.5. Stesso servizio, stessa tile, sempre, anche offline. Le icone personalizzate del KDBX, se presenti, avranno la precedenza quando implementeremo la lettura dei binari dell'entry.

## Spazio, forma, profondità

- Scala 4 / 8 / 12 / 16 / 24 / 32. Righe 54px, controlli 30–40px, barra superiore 52px, status bar 40px.
- Raggi: 14px card di sblocco, 10px pannelli, 7–8px controlli, 5px chip.
- Separatori a 1px, non zebra striping.
- Ombra: solo sulla card di sblocco e sulla riga selezionata (che si solleva di 6px di ombra). Nessun alone colorato a offset zero.
- Nessuna card dentro una card: l'inspector è una colonna con una linea a sinistra.

## Layout (≥1280px)

Tre colonne: rail 236px (database, gruppi, primaria in basso), elenco flessibile, inspector 344px.

- Rail: sezioni con etichette maiuscole (`DATABASE`, `GRUPPI`), conteggi in mono, voce attiva con barra ottone da 2px.
- Elenco: titolo forte con utente/URL in sottotitolo, categoria come chip, data in mono. La riga selezionata si solleva (fondo `brass-dim`, barra sinistra 2px, ombra morbida) — prestito dalla direzione B.
- Inspector: etichetta di gruppo, titolo serif, URL mono, campi copiabili, TOTP con anello di countdown, note, azioni in fondo.
- Sblocco: card 468px centrata, un solo punto di luce ottone, titolo serif, percorso mono, campo password con focus ottone, file chiave come riga tratteggiata.

## Palette comandi (⌘K)

Prestito dalla direzione B, obbligatorio nell'MVP: si apre con `Ctrl/⌘ K` da qualsiasi schermata, cerca voci e comandi nella stessa lista con gruppi `Voci` e `Azioni`, evidenzia il match in ottone, e in fondo mostra le scorciatoie attive. Sfondo: `surface-1` con velo sull'app dietro; nessun blur (egui non lo ha), solo un velo a tinta piena al 55%.

## Stati

Hover: `surface-2`. Focus: bordo ottone + anello `brass-dim` 3px. Selezionato: `brass-dim` + barra 2px + ombra. Disabilitato: `text-3` al 60%. Errore: bordo `danger` e messaggio che dice cosa fare. Vuoto: una frase e l'azione primaria, nessuna illustrazione.

## Movimento

Un solo momento autoriale: l'apertura del pannello dettaglio (12px di scivolamento + dissolvenza, 140ms, ease-out esponenziale). Tutto il resto è istantaneo.

## Implementazione (egui)

- Font in `assets/fonts/`: `Inter[opsz,wght].ttf`, `InstrumentSerif-Regular.ttf`, `JetBrainsMono[wght].ttf`, embebbed con `include_bytes!` e registrati in `ctx.set_fonts`.
- `theme.rs` espone `struct Theme` con i campi token (`accent`, `accent_dim`, `on_accent`, …) e due costanti `DARK`/`LIGHT`; `Theme::from_system(prefers_dark)` sceglie all'avvio, l'utente può forzare. Nessun colore letterale fuori da questo modulo.
- Le regole CSS diventano funzioni: `hairline()`, `row_height()`, `focus_ring()`, `lifted_selection()`.
- `Ctrl K` porta il fuoco sul campo di ricerca della barra alta (stato in `App::focus_search`), non apre una palette modale.

## Sicurezza visibile

- **Copia**: ogni copia programma lo svuotamento dopo **30 secondi**, e lo fa solo se gli appunti contengono ancora il nostro valore (letto e confrontato con `arboard`): se nel frattempo hai copiato altro, non tocchiamo niente. La riga di stato in fondo all'inspector dice cosa è successo e per quanto tempo.
- **Salvataggio**: le modifiche restano in memoria finché non premi `Ctrl S` o «Salva»; la barra alta dice sempre se ci sono modifiche non salvate. Il file si scrive su temporaneo, si forza su disco con `fsync` e solo allora si rinomina sopra l'originale, quindi un errore a metà lascia il database precedente intatto.
- **Filtro per gruppo**: cliccare un gruppo nella rail filtra la lista su quel gruppo; ricliccarlo, cliccare il riquadro del database o premere `Esc` toglie il filtro. Con il filtro attivo la heading è il nome del gruppo e il sottotitolo conta solo le voci del gruppo. Se il gruppo si svuota (per esempio dopo aver svuotato il cestino) il filtro si azzera da solo.
- **Svuotare il cestino**: la rail mostra «svuota cestino» solo se il cestino contiene qualcosa, e chiede conferma con una pillola rossa e il conteggio («svuotare 2 voci?»). Svuotare è l'unica azione che distrugge davvero, e solo al salvataggio tocca il file.
- **Codice a scadenza**: se la voce ha un campo `otp`, l'inspector mostra una riga CODICE con il codice in ottone diviso in due gruppi (`081 806`), una barra che si svuota col tempo che resta, il conto alla rovescia in secondi e il tasto copia. La schermata si ridisegna ogni mezzo secondo solo quando quella riga esiste.
- **Impostare il codice**: la riga CODICE si apre con «aggiungi codice a scadenza» o «modifica codice» e diventa un campo scrivibile; mentre scrivi l'anteprima mostra già il codice calcolato, e una riga sotto dice se il link è riconosciuto (`link riconosciuto`) o no. Si chiude con «fine» o `Esc`, e a quel punto un segreto base32 incollato nudo viene trasformato nel link `otpauth://` che il motore sa leggere.
- **Aprire il link**: il globo a sinistra del campo URL è un tasto: un click apre il link nel browser di sistema (`xdg-open`, senza passare dalla shell). Il controllo dello schema è rigido — solo `http` e `https`, quindi `file:` o `javascript:` non diventano comandi eseguiti — e un errore (link vuoto, schema rifiutato, browser assente) finisce nella barra di stato invece che in un dialogo.
- **Note**: blocco multilinea sotto i campi, con etichetta NOTE e bordo in ottone quando ha il fuoco. Anche le note passano dalla stessa strada delle altre modifiche: prima in memoria, sul disco solo al salvataggio.
- **File chiave**: la riga «file chiave» sulla card di sblocco non è un'etichetta: «sfoglia» apre il selettore di sistema (`rfd`, nessun filtro — una chiave può chiamarsi in qualsiasi modo) e «×» la toglie, così si torna alla sola password principale. Il percorso intero non entra nella riga, quindi si mostra il nome del file e la cartella solo quando ci sta: un percorso tagliato a metà non aiuta nessuno. La scelta viene ricordata e riproposta al riavvio; se il file è sparito, lo dice l'errore di apertura («File chiave illeggibile»), non un blocco silenzioso.
- **Configurazione**: `$XDG_CONFIG_HOME/rustpassxc/settings`, un file `chiave = valore` leggibile e correggibile a mano (`ultimo_database`, `ultimo_file_chiave`, `blocco_secondi`). Solo percorsi: il contenuto di una chiave non viene copiato da nessuna parte. Le variabili `RP_DB` e `RP_IDLE` hanno la precedenza, così gli script di prova non cambiano comportamento. Il file si scrive in modo atomico e un file mancante o storto vale come "niente impostazioni".
- **Scegliere il database**: il percorso sulla card di sblocco è un campo modificabile; scriverne un altro e premere `Invio` apre quell'altro database. Accanto c'è «sfoglia», che apre il selettore di file di sistema (`rfd`, backend `xdg-portal`: niente GTK da compilare) **in un thread separato**, così la finestra continua a ridisegnarsi mentre il dialogo è aperto; il file scelto torna indietro da un canale e riempie il campo. All'apertura il percorso viene ricordato. Senza nessuna indicazione il campo parte vuoto, con l'avviso «serve il percorso di un database .kdbx» se provi a sbloccare lo stesso.
- **Duplicare**: `Ctrl D` o «duplica voce» creano una copia **nel gruppo di partenza**, con il titolo che diventa «… (copia)» e il cursore già nel titolo, pronto per essere corretto. La copia parte da quello che si vede — quindi porta con sé le modifiche non ancora salvate — e nasce **senza cronologia**: non è una modifica della stessa voce, e far comparire una versione precedente vuota sarebbe rumore. La voce originale non si sposta e non cambia.
- **Ripristinare dal cestino**: quando la voce selezionata è nel cestino la riga in fondo cambia: «ripristina» e «elimina per sempre», in quest'ordine, perché il gesto che conserva viene prima di quello che distrugge. Il gruppo di partenza non lo inventiamo: `move_to` del motore scrive `PreviousParentGroup`, lo stesso campo che usa KeePassXC, quindi anche l'altro programma sa dove rimettere la voce. Se quel gruppo non esiste più si torna nella radice, e il filtro per gruppo si azzera, così la voce ripristinata resta a vista invece di sparire dall'elenco.
- **Copia da tastiera**: `Invio` copia la password, `Ctrl B` l'utente, `Ctrl U` l'URL, `Ctrl T` il codice a scadenza (senza spazi: è quello che serve incollare). Tutte passano dalla stessa strada: 30 secondi, poi gli appunti si svuotano solo se contengono ancora il nostro valore. Ogni bottone copia porta la sua scorciatoia nel suggerimento, così la tastiera si scopre senza un pannello di aiuto. Mentre un campo ha il fuoco queste scorciatoie tacciono: lì la tastiera appartiene al testo.
- **Blocco**: il lucchetto in alto o `Ctrl L` bloccano subito; dopo 5 minuti di inattività il blocco arriva da solo, e il tempo che resta si vede in alto (`blocco 04:55`), in rosso negli ultimi dieci secondi. Qualunque evento — tasto, click, movimento del mouse — rimette il contatore a zero.
- **Bloccare non perde niente**: se ci sono modifiche non salvate, il blocco salva prima e lo dice; se il salvataggio fallisce non blocca e lascia l'errore a vista. Al blocco si svuotano gli appunti (solo se contengono ancora roba nostra) e la password principale sparisce dalla memoria dell'interfaccia.
- **Formato ricordato**: sulla schermata di sblocco il piè della card mostra `KDBX 4 · AES-KDF` dell'ultimo database aperto, oppure `KDBX cifrato` quando non lo sa ancora. Prima c'era un Argon2id inventato.
- **Cronologia**: modificare una voce non cancella la versione precedente: al salvataggio la vecchia copia finisce nella cronologia della voce, come fa KeePassXC.
- **Eliminazione con cestino**: `Canc` o «elimina voce» chiedono conferma nella riga in fondo all'inspector (`Invio` conferma, `Esc` annulla). Se il database ha un cestino, la voce ci viene spostata e la conferma dice «Spostare … nel cestino?»; se non ce l'ha, RustPassXC crea il gruppo `Cestino`, lo registra nei metadati e da lì in poi si comporta come KeePassXC. Solo eliminando una voce che è già nel cestino si distrugge davvero, e solo allora il disco cambia.
- **Tastiera vs testo**: finché un campo ha il fuoco, frecce, `Invio` e `Canc` appartengono al testo. Le scorciatoie della lista valgono solo fuori dai campi — prima `Invio` mentre scrivevi copiava la password.
- **Conversione dichiarata**: il motore riscrive solo KDBX 4. Se il database è 3.x, il primo salvataggio lo converte e prima lascia `<nome>.kdbx.bak` con l'originale; la riga di stato lo dice invece di cambiare formato in silenzio.
- **Formato e KDF veri**: la riga in basso nella rail mostra versione del file e derivazione della chiave lette dal database (`KDBX 3.1 · AES-KDF`, `KDBX 4 · Argon2`), non una dicitura fissa.
- **Segreti in memoria**: password delle voci, chiave TOTP e password principale vivono in un tipo `Secret` che azzera il proprio buffer quando esce di scena (`zeroize`) e non si lascia stampare (`Debug` scrive solo `Secret([azzerato alla caduta])`, così non finiscono per caso nei log o nei messaggi d'errore). Le copie date ad arboard per gli appunti sono `Secret` anche loro.
- **Limiti dichiarati**: `String` può riallocare mentre cresce, quindi un buffer vecchio può restare nella memoria liberata — si azzera quello attuale. `egui` tiene il testo dei campi per l'annullamento: al blocco quello stato viene buttato via, ma durante la sessione vive nella memoria dell'interfaccia. Il testo passato ad `arboard` diventa proprietà del gestore degli appunti di X11/Wayland, fuori dal nostro controllo: per questo si svuota dopo 30 s. Il crate `keepass` protegge già i valori riservati con `SecretBox`.
- **Niente rete**: l'interfaccia non fa richieste di rete, e le icone dei servizi sono monogrammi locali. Il primo fetch esterno dovrà essere opt-in e dichiarato.

## Generare e misurare

- **Generatore** (`src/generator.rs`): ricetta di default 24 caratteri con maiuscole, minuscole, cifre e simboli, senza caratteri ambigui (`Il1O0`). Ogni classe compare almeno una volta, poi Fisher-Yates mescola con entropia dal sistema (`getrandom`); la funzione che estrae i numeri è iniettabile, così i test sono deterministici. La stima di entropia (`strength_bits`) è dichiarata come stima: non conosce i dizionari, quindi non promette nulla su una password dettata da un pattern.
- **Dado nel campo**: il tasto dado vive dentro il campo PASSWORD, a destra dell'occhio e del copia. Un click sostituisce il contenuto, lascia il campo rivelato e la barra di stato dice `password generata · N bit · Ctrl S salva`. La password resta in memoria finché non salvi: nessun salvataggio implicito.
- **Barra di robustezza**: 2 px sul bordo inferiore del campo PASSWORD, su una pista invisibile altrimenti: rosso sotto i 60 bit, grigio fra 60 e 90, verde sopra. Il riempimento è proporzionale a 128 bit. Il suggerimento dice `circa N bit di entropia (stima)`, e per questo la barra non è l'unica informazione: il numero è lì.
- **Un riquadro disegnato a mano costa un cursore**: il campo è un `TextEdit` trasparente messo dentro un riquadro con `ui.put`, e `ui.put` sposta il cursore della colonna. Senza `advance_cursor_after_rect` i campi si accavallano di 5 px e il campo dopo copre il bordo inferiore di quello prima — che è esattamente dove vive la barra. Per questo la barra viene disegnata dentro `field_edit`, subito dopo lo sfondo, e non da fuori.

## Comps

`.impeccable/mocks/`, resi a 1280×800 @2x:

| File | Tema |
|---|---|
| `unlock.html` / `unlock.png` | scuro |
| `vault.html` / `vault.png` | scuro |
| `unlock-light.html` / `unlock-light.png` | chiaro |
| `vault-light.html` / `vault-light.png` | chiaro |
| `vault-glass.html`, `palette.html` | direzione B — riferimento per la palette comandi |
