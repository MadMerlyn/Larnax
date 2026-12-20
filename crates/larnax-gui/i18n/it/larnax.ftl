# Larnax: Italiano. Draft translation; corrections welcome.

## Function-key bar

key-pane = Pannello
key-rename = Rinomina
key-copy = Copia
key-mkdir = MkDir
key-delete = Elimina
key-search = Cerca
key-filter = Filtro
key-log = Registro
key-setup = Opzioni
key-quit = Esci

## Connect screen (shown in capitals)

connect-motto = Apri lo scrigno. Abbraccia la follia.
connect-reaching = chiedo a EFnet un accesso a Xbins
connect-dialing = chiamo { $server }
connect-answered = { $server } ha risposto ({ $seconds }s)
connect-registered = registrato su { $server } come { $nick }
connect-joined = entrato in #xbins su { $server }
connect-asked = accesso chiesto al bot su { $server }
connect-logged-in = connesso come { $user }
connect-failed = connessione non riuscita: { $error }
connect-listing-failed = elenco non riuscito: { $error }
connect-open = lo scrigno è aperto
connect-retrying = nuovo tentativo
connect-hint = Esc o clic per saltare · la connessione continua
connect-hint-failed = R riprova · Esc o clic per saltare

## Header

status-online = XBINS IN LINEA
status-connecting = CONNESSIONE
status-error = ERRORE XBINS
status-off = XBINS SPENTO
status-paused = IN PAUSA

## Panes

pane-local = LOCALE
pane-this-pc = QUESTO PC
pane-add-server = + AGGIUNGI SERVER FTP
pane-manage-servers = GESTISCI SERVER
pane-choose-folder = Scegli una cartella
pane-filter = filtro
pane-col-name = NOME
pane-col-size = DIMENS.
pane-col-date = DATA
pane-listing = ELENCO { $path }
pane-items =
    { $n ->
        [one] { $n } elemento
       *[other] { $n } elementi
    }
pane-marked =
    { $n ->
        [one] { $n } segnato
       *[other] { $n } segnati
    }
pane-shown =
    { $n ->
        [one] { $n } visibile
       *[other] { $n } visibili
    }
pane-read-only = sola lettura
pane-listed-now = elencato ora
pane-listed-ago = elencato { $minutes } min fa
pane-listed-hours = elencato { $hours } h fa
pane-listed-days = elencato { $days } g fa
pane-title-id = { $title } · ID titolo { $id }
pane-fatx-becomes = { $why }: su { $target } diventa { $name }

## Hints and refusals (shown in the log)

hint-copy-file = F5 lo copia nell'altro pannello
hint-open-file = per ora i file si aprono dal gestore dei file
why-xbins-read-only = Xbins è in sola lettura
why-pick-folder = prima scegli una cartella
why-local-to-local = Larnax non copia ancora tra cartelle locali
why-open-folders = prima apri una cartella in entrambi i pannelli
queued-items =
    { $n ->
        [one] { $n } elemento in coda → { $target }
       *[other] { $n } elementi in coda → { $target }
    }
password-not-saved = password non salvata: { $error }

## Queue

queue-title = CODA
queue-summary = { $active } attivi · { $waiting } in attesa · { $retrying } in ripresa · { $failed } falliti · { $done } fatti
queue-log = REGISTRO
queue-clear-done = TOGLI FATTI
queue-retry-failed = RIPROVA FALLITI
queue-pause-all = PAUSA TUTTO
queue-resume-all = RIPRENDI TUTTO
queue-empty = coda vuota · scegli qualcosa su Xbins e premi F5
queue-cancel = Annulla

job-active = ATTIVO
job-check = VERIFICA
job-unpack = ESTRAE
job-wait = ATTESA
job-retry = RIPROVA
job-failed = FALLITO
job-done = FATTO
job-cancelled = ANNULLATO

job-listing = elenco cartella
job-checking = verifica checksum
job-unpacking = estrazione
job-unpacking-size = estrazione di { $size }
job-eta = mancano { $time }
job-queued = in coda
job-attempt = tentativo { $attempt }/{ $max } tra { $seconds }s
job-folder-queued = cartella in coda
job-done-size = fatto { $size }
job-cancelled-info = annullato
job-renamed = ⚠ FATX: salvato come { $name }
job-checked = Verificato: { $how }
job-checksum-failed = Checksum: { $why }

## Dialogs

dialog-mkdir = NUOVA CARTELLA
dialog-make = CREA
dialog-rename = RINOMINA
dialog-delete = ELIMINA
dialog-delete-items =
    { $n ->
        [one] { $n } elemento
       *[other] { $n } elementi
    }
dialog-delete-confirm = Eliminare { $what }? Le cartelle vanno via con tutto il contenuto.
dialog-delete-system = Questa è un'unità di sistema della Xbox. Eliminare il file sbagliato qui può impedire alla Xbox di avviarsi.
dialog-overwrite = SOVRASCRIVI
dialog-overwrite-confirm = { $what } c'è già. Copiare sopra? I file con lo stesso nome vengono sostituiti, le cartelle unite.
dialog-cancel = ANNULLA
dialog-close = CHIUDI
dialog-save = SALVA

## Setup

setup-title = OPZIONI
setup-language = LINGUA
setup-language-system = SISTEMA
setup-language-note = Le traduzioni sono nuove: le correzioni sono benvenute su GitHub.
setup-theme = TEMA
theme-dark = SCURO
theme-paper = CARTA
theme-lcd = LCD
theme-system = SISTEMA
setup-motion = MOVIMENTO
motion-full = PIENO
motion-subtle = LEGGERO
motion-off = NO
setup-reduce-motion = Il sistema ha le animazioni disattivate, quindi la pioggia resta ferma.
setup-sound = Suono del modem nella schermata di connessione
setup-test = PROVA
setup-archives = ARCHIVI
setup-extract = Estrai i file zip, 7z e rar dopo il download
setup-delete-archives = Poi elimina l'archivio (download su questo computer)
setup-checksums = CHECKSUM
setup-verify = Verifica i download con i file .sfv, .md5 e .sha accanto
setup-rar-tool = I file RAR si aprono con { $tool }
setup-rar-missing = Per i file RAR serve 7-Zip o WinRAR installato
setup-raw-irc = Mostra le righe IRC grezze nel registro
setup-index = INDICE XBINS
setup-index-crawl = Crea l'indice di ricerca in background quando Xbins è inattivo
setup-index-clear = SVUOTA
setup-index-note = Usa la connessione Xbins aperta solo quando non serve ad altro, e non chiede mai un accesso al bot.

## FTP servers

servers-title = SERVER FTP
servers-none = Ancora nessun server salvato.
servers-edit = MODIFICA
servers-delete = ELIMINA
servers-add = + AGGIUNGI
server-add-title = AGGIUNGI SERVER FTP
server-edit-title = MODIFICA SERVER FTP
server-name = NOME
server-address = INDIRIZZO
server-port = PORTA
server-user = UTENTE
server-password = PASSWORD
server-default-name = La mia Xbox
server-fatx = Xbox (FATX): i nomi copiati qui stanno in 42 caratteri
server-help = Una Xbox con softmod di solito usa utente xbox e password xbox. La password resta nel portachiavi di sistema.
server-error-address = manca l'indirizzo
server-error-port = la porta deve essere un numero da 1 a 65535
scan-button = CERCA IN RETE
scan-tooltip = Cerca server FTP, come una Xbox con softmod, in questa rete
scan-idle = trova Xbox e altri server FTP in questa rete
scan-running = ricerca…
scan-none = nessun server FTP ha risposto
scan-found = { $n } trovati · scegline uno per compilare il modulo

## Search (Alt+F7)

search-title = CERCA SU XBINS
search-hint = parole del nome o del percorso
search-new = Solo novità (ultimi { $days } giorni)
search-stats = Indice: { $folders } cartelle · { $files } file · { $size }
search-unlisted = cartelle da elencare: { $n }
search-crawling = indicizzazione…
search-crawl-off = indicizzazione in background disattivata
search-loading = Caricamento dell'indice…
search-empty-index = L'indice è vuoto. Si riempie mentre Xbins è connesso e non ha altro da fare, e con ogni cartella che apri.
search-type = Scrivi per cercare.
search-none = Nessun risultato.
search-more = Mostro i primi { $n } risultati.
search-go = VAI [INVIO]
search-copy = COPIA [F5]
search-new-tag = NUOVO
search-no-target = prima apri una cartella locale o un server in un pannello che non mostra Xbins

# go to folder

goto-title = VAI ALLA CARTELLA · { $server }
goto-searching = Ricerca…
goto-none = Nessuna cartella di giochi o app trovata.
goto-open = APRI [INVIO]
goto-refresh = CERCA DI NUOVO [^R]
goto-kind-games = GIOCHI
goto-kind-apps = APP
goto-kind-other = ALTRE
goto-new = NUOVA
goto-free = { $size } liberi
goto-why-xbox = vai alla cartella (Ctrl+G) è per un pannello che mostra una Xbox

# saves

key-saves = Salvataggi
saves-title = SALVATAGGI
saves-pc = LIBRERIA PC
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = cerco i salvataggi…
saves-reading = lettura { $done }/{ $total }
saves-failed = impossibile leggere i salvataggi
saves-count = giochi: { $games } · salvataggi: { $saves } · { $size }
saves-selected = selezionati: { $n }
saves-no-xbox = Nessuna Xbox aperta. Mostrane una in un pannello, poi premi AGGIORNA.
saves-none-yet = Ancora nessun salvataggio su questa Xbox.
saves-empty-pc = Ancora nessun salvataggio nella libreria. Copiane qualcuno dalla Xbox, o usa AGGIUNGI DA CARTELLA.
saves-no-library = Larnax non trova la sua cartella delle impostazioni in cui tenere la libreria.
saves-no-copy = NON COPIABILE
saves-copy-to-xbox = COPIA SU XBOX →
saves-copy-to-pc = ← COPIA SU PC
saves-delete = ELIMINA
saves-add = AGGIUNGI DA CARTELLA
saves-refresh = AGGIORNA [^R]
saves-help = Clic sceglie · Ctrl+clic aggiunge · Maiusc+clic sceglie un intervallo · la riga di un gioco sceglie tutti i suoi salvataggi
saves-copy-title = COPIA SALVATAGGI
saves-replace-title = SOSTITUIRE?
saves-copy-confirm =
    { $n ->
        [one] Copiare { $n } salvataggio su { $target }?
       *[other] Copiare { $n } salvataggi su { $target }?
    }
saves-replace = Già presenti, verranno sostituiti:
saves-replace-button = SOSTITUISCI
saves-copy = COPIA
saves-no-copy-warn =
    { $n ->
        [one] { $n } salvataggio è segnato NON COPIABILE dal suo gioco: la console potrebbe rifiutarlo.
       *[other] { $n } salvataggi sono segnati NON COPIABILE dai loro giochi: la console potrebbe rifiutarli.
    }
saves-delete-title = ELIMINA SALVATAGGI
saves-delete-confirm =
    { $n ->
        [one] Eliminare { $n } salvataggio da { $place }?
       *[other] Eliminare { $n } salvataggi da { $place }?
    }
saves-delete-xbox-warn = Vengono eliminati sulla Xbox stessa. Non si può annullare.
saves-import-title = AGGIUNGI SALVATAGGI
saves-import-found =
    { $n ->
        [one] Trovato { $n } salvataggio in { $path }:
       *[other] Trovati { $n } salvataggi in { $path }:
    }
saves-import-game-why =
    { $n ->
        [one] { $n } non dice a quale gioco appartiene. Scrivi l'ID del gioco (sulla Xbox, la cartella sopra il salvataggio):
       *[other] { $n } non dicono a quale gioco appartengono. Scrivi l'ID del gioco (sulla Xbox, la cartella sopra il salvataggio):
    }
saves-import-game = ID GIOCO
saves-import-game-hint = 8 cifre esadecimali, es. 4D530004
saves-import = AGGIUNGI
saves-and-more = …e altri { $n }
saves-queued =
    { $n ->
        [one] { $n } salvataggio in coda — vedi la coda
       *[other] { $n } salvataggi in coda — vedi la coda
    }
saves-deleted = salvataggi eliminati: { $n }
saves-imported = salvataggi aggiunti alla libreria: { $n }
saves-import-none = nessun salvataggio trovato in { $path }

# updates

update-badge = aggiornamento { $version }
update-badge-tip = È uscita una versione più nuova di Larnax: fai clic per i dettagli
update-title = AGGIORNAMENTO DI LARNAX
update-available = È uscito Larnax { $version } (hai la { $current })
update-no-notes = Nessuna nota di versione.
update-trust = Controllato con lo SHA-256 della versione prima di installarlo. Le versioni non hanno firma digitale.
update-no-install = Su questo sistema Larnax non può installare gli aggiornamenti da solo: scaricalo dalla pagina della versione.
update-no-file = Questa versione non ha un download con checksum per questo sistema: scaricalo dalla pagina della versione.
update-transfers =
    { $n ->
        [one] 1 trasferimento è in corso. È salvato e riprende dopo il riavvio.
       *[other] { $n } trasferimenti sono in corso. Sono salvati e riprendono dopo il riavvio.
    }
update-install = INSTALLA E RIAVVIA
update-downloading = scaricamento { $got } di { $size }
update-installing = controllo e installazione…
update-restarting = riavvio…
update-open-page = APRI PAGINA DELLA VERSIONE
update-skip = SALTA QUESTA VERSIONE
update-later = PIÙ TARDI
update-no-folder = Larnax non trova la sua cartella delle impostazioni in cui scaricare l'aggiornamento.
update-newest = Hai la versione più recente.
setup-updates = AGGIORNAMENTI
setup-updates-check = Cerca aggiornamenti all'avvio
setup-updates-now = CERCA ORA
setup-updates-checking = RICERCA…
setup-updates-note = Chiede a github.com la versione più recente e non invia nient'altro: la richiesta indica solo questa versione di Larnax.

# store

key-store = Store
store-title = STORE HOMEBREW
store-search-hint = cerca nomi, autori, descrizioni
store-all = TUTTI
store-count = { $shown } di { $total }
store-loading = caricamento dello store…
store-failed = Impossibile raggiungere lo store: { $error }
store-retry = RIPROVA
store-none = Nessun risultato.
store-pick = Scegli un programma a sinistra.
store-by = di { $author }
store-no-description = Nessuna descrizione.
store-versions-loading = caricamento delle versioni…
store-versions-failed = Impossibile leggere le versioni: { $error }
store-no-versions = Lo store non ha versioni di questo programma.
store-version = VERSIONE
store-size = DIMENSIONE
store-date = DATA
store-title-id = ID TITOLO
store-changelog = MODIFICHE
store-install = INSTALLA SULLA XBOX
store-install-to = INSTALLA IN { $path }
store-xbox = XBOX · { $name }
store-no-xbox = Nessuna Xbox aperta: mostrane una in un pannello per installare. Puoi comunque sfogliare.
store-busy = È in corso un'altra installazione.
store-no-files = Questa versione non ha nulla da scaricare.
store-by-hand = Dashboard e file BIOS cambiano il modo in cui la Xbox si avvia. Larnax non li installa: fallo a mano.
store-checking = cerco { $name } sulla Xbox…
store-downloading = scarico { $name }: { $got } di { $size }
store-downloading-unknown = scarico { $name }: { $got }
store-unpacking = estraggo { $name }…
store-queued = { $name } in coda — vedi la coda
store-not-installed = { $name } non installato: { $error }
store-replace-skipped = { $name } è già su questa Xbox: riapri lo store per sostituirlo.
store-no-folder = Larnax non trova la sua cartella delle impostazioni in cui scaricare.
store-replace-title = GIÀ SU QUESTA XBOX — SOSTITUIRE I FILE?
store-replace = { $path } esiste già. I file con lo stesso nome vengono sostituiti; gli altri restano.
store-replace-button = SOSTITUISCI
store-footer = Servizio store di Team Resurgent. Larnax non può controllare questi file: installa solo ciò di cui ti fidi.
store-refresh = AGGIORNA [^R]
