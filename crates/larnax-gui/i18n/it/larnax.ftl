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
