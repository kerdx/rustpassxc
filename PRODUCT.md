# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

egui (Rust puro), core KDBX in Rust. Primo target: Linux desktop; il layer di sistema sta dietro trait per aggiungere Windows dopo.

## Users

Il primo utente è lo sviluppatore stesso, che oggi usa KeePassXC su Linux; il progetto è pensato per essere pubblicato come open source, quindi il secondo pubblico sono persone che cercano un password manager KeePass-compatibile con un aspetto curato.

## Product Purpose

Un password manager KeePass-compatibile con interfaccia curata: apre gli stessi `.kdbx` di KeePassXC, custodisce i segreti in locale e li restituisce in due gesti (trova, copia). Successo = sostituisce KeePassXC nell'uso quotidiano senza rimpianti, e si distingue per la qualità dell'interfaccia.

## Positioning

Compatibilità reale con l'ecosistema KeePass (stessi file, stesso KDBX4) dentro un'app nuova, con una UI che un utente KeePassXC non ha mai avuto. Il codice di KeePassXC (GPL) non viene riusato: si replica il comportamento, non l'implementazione.

## Operating Context

Uso quotidiano su desktop Linux: aprire il database con password o file chiave, cercare una voce, copiare password o TOTP, incollarla in un browser o in un terminale. Il database vive su disco locale e può essere su cloud personale dell'utente. Il programma viene usato anche con tastiera, senza mouse.

## Capabilities and Constraints

MVP: sbloccare un `.kdbx` (password o file chiave, scelto con «sfoglia» dalla card di sblocco), elencare e cercare voci, vedere il dettaglio, copiare password/username/URL e il codice TOTP, aprire l’URL nel browser di sistema (mostrato con il tempo che resta, impostabile dall'app), scrivere note, modificare i campi e salvare, creare, duplicare ed eliminare voci (con cestino svuotabile e voce ripristinabile nel gruppo di partenza), generare una password con un dado dentro il campo e vederne la robustezza stimata in bit, filtrare per gruppo, blocco manuale e automatico per inattività; apre un database qualsiasi dal selettore di file di sistema o scrivendone il percorso, e ricorda l'ultimo aperto in un file di configurazione leggibile. Fuori dall'MVP: autotype, integrazione browser, YubiKey, import/export, sync, creazione e riordino dei gruppi. Vincoli: il crate `keepass` riscrive solo KDBX 4 con Argon2/AES/ChaCha20, quindi un database 3.x viene convertito al primo salvataggio lasciando una copia `.bak`; nessuna copia di codice o asset GPL da KeePassXC. `.kdbx` reali dell'utente mai toccati durante lo sviluppo: solo database di prova.

## Brand Commitments

Nome di lavoro: RustPassXC. Open source. Registro visivo desiderato dall'utente: premium e professionale, non l'aspetto attuale di KeePassXC. Nessun logo definitivo, nessun colore di brand confermato.

## Evidence on Hand

Screenshot reali di KeePassXC 2.8.0 (stato vuoto, sblocco, database aperto) usati come riferimento durante lo sviluppo, non inclusi nel repository; database di prova `demo.kdbx` (solo file chiave) e `demo2.kdbx` (password `vibe-demo`) con quattro voci finte; font Inter, Instrument Serif e JetBrains Mono in `assets/fonts/`. Nessun dato reale, nessuna testimonianza, nessun benchmark: non inventarne.

## Product Principles

1. Il segreto è sempre a due gesti: trova, copia.
2. La compatibilità è un contratto: se KeePassXC legge il file, deve leggerlo anche l'app.
3. La calma è una feature: nessun elemento che chieda attenzione senza motivo.
4. La tastiera è il percorso principale, il mouse l'alternativa.
5. Nessuna scorciatoia sulla sicurezza per rendere l'interfaccia più comoda.

## Accessibility & Inclusion

Progetto open source: contrasto AA come minimo su testo e controlli, focus visibile su ogni elemento raggiungibile da tastiera, nessuna informazione affidata al solo colore.
