# Larnax: Deutsch. Draft translation; corrections welcome.

## Function-key bar

key-pane = Wechseln
key-rename = Umbenennen
key-copy = Kopieren
key-mkdir = MkDir
key-delete = Löschen
key-search = Suche
key-filter = Filter
key-log = Protokoll
key-setup = Optionen
key-quit = Beenden

## Connect screen (shown in capitals)

connect-motto = Öffne die Truhe. Umarme den Wahnsinn.
connect-reaching = frage EFnet nach einem Xbins-Login
connect-dialing = wähle { $server }
connect-answered = { $server } antwortet ({ $seconds }s)
connect-registered = angemeldet auf { $server } als { $nick }
connect-joined = #xbins auf { $server } betreten
connect-asked = Bot auf { $server } um einen Login gebeten
connect-logged-in = eingeloggt als { $user }
connect-failed = Verbindung fehlgeschlagen: { $error }
connect-listing-failed = Auflisten fehlgeschlagen: { $error }
connect-open = die Truhe ist offen
connect-retrying = neuer Versuch
connect-hint = Esc oder Klick zum Überspringen · die Verbindung läuft weiter
connect-hint-failed = R neuer Versuch · Esc oder Klick zum Überspringen

## Header

status-online = XBINS ONLINE
status-connecting = VERBINDE
status-error = XBINS FEHLER
status-off = XBINS AUS
status-paused = PAUSIERT

## Panes

pane-local = LOKAL
pane-this-pc = DIESER PC
pane-add-server = + FTP-SERVER HINZUFÜGEN
pane-manage-servers = SERVER VERWALTEN
pane-choose-folder = Ordner wählen
pane-filter = Filter
pane-col-name = NAME
pane-col-size = GRÖSSE
pane-col-date = DATUM
pane-listing = LADE { $path }
pane-items =
    { $n ->
        [one] 1 Eintrag
       *[other] { $n } Einträge
    }
pane-marked = { $n } markiert
pane-shown = { $n } angezeigt
pane-read-only = schreibgeschützt
pane-listed-now = eben aktualisiert
pane-listed-ago = vor { $minutes } Min. aktualisiert
pane-listed-hours = vor { $hours } Std. aktualisiert
pane-listed-days = vor { $days } Tagen aktualisiert
pane-title-id = { $title } · Titel-ID { $id }
pane-fatx-becomes = { $why }: wird auf { $target } zu { $name }

## Hints and refusals (shown in the log)

hint-copy-file = F5 kopiert die Datei in den anderen Bereich
hint-open-file = Dateien vorerst über den Dateimanager öffnen
why-xbins-read-only = Xbins ist schreibgeschützt
why-pick-folder = zuerst einen Ordner wählen
why-local-to-local = Kopieren zwischen lokalen Ordnern kann Larnax noch nicht
why-open-folders = zuerst in beiden Bereichen einen Ordner öffnen
queued-items =
    { $n ->
        [one] 1 Eintrag eingereiht → { $target }
       *[other] { $n } Einträge eingereiht → { $target }
    }
password-not-saved = Passwort nicht gespeichert: { $error }

## Queue

queue-title = WARTESCHLANGE
queue-summary = { $active } aktiv · { $waiting } wartend · { $retrying } erneut · { $failed } fehlgeschlagen · { $done } fertig
queue-log = PROTOKOLL
queue-clear-done = FERTIGE ENTFERNEN
queue-retry-failed = FEHLER WIEDERHOLEN
queue-pause-all = ALLE ANHALTEN
queue-resume-all = ALLE FORTSETZEN
queue-empty = Warteschlange leer · etwas auf Xbins wählen und F5 drücken
queue-cancel = Abbrechen

job-active = AKTIV
job-check = PRÜFEN
job-unpack = ENTPACKEN
job-wait = WARTEN
job-retry = ERNEUT
job-failed = FEHLER
job-done = FERTIG
job-cancelled = ABBRUCH

job-listing = lese Ordner
job-checking = prüfe Prüfsumme
job-unpacking = entpacke
job-unpacking-size = entpacke { $size }
job-eta = noch { $time }
job-queued = eingereiht
job-attempt = Versuch { $attempt }/{ $max } in { $seconds }s
job-folder-queued = Ordner eingereiht
job-done-size = fertig { $size }
job-cancelled-info = abgebrochen
job-renamed = ⚠ FATX: gespeichert als { $name }
job-checked = Geprüft: { $how }
job-checksum-failed = Prüfsumme: { $why }

## Dialogs

dialog-mkdir = ORDNER ANLEGEN
dialog-make = ANLEGEN
dialog-rename = UMBENENNEN
dialog-delete = LÖSCHEN
dialog-delete-items =
    { $n ->
        [one] 1 Eintrag
       *[other] { $n } Einträge
    }
dialog-delete-confirm = { $what } löschen? Ordner werden mit ihrem ganzen Inhalt gelöscht.
dialog-delete-system = Das ist ein Systemlaufwerk der Xbox. Wer hier die falsche Datei löscht, kann die Xbox unstartbar machen.
dialog-overwrite = ÜBERSCHREIBEN
dialog-overwrite-confirm = { $what } ist schon da. Trotzdem kopieren? Gleichnamige Dateien werden ersetzt, Ordner zusammengeführt.
dialog-cancel = ABBRECHEN
dialog-close = SCHLIESSEN
dialog-save = SPEICHERN

## Setup

setup-title = OPTIONEN
setup-language = SPRACHE
setup-language-system = SYSTEM
setup-language-note = Die Übersetzungen sind neu: Korrekturen gern auf GitHub.
setup-theme = DARSTELLUNG
theme-dark = DUNKEL
theme-paper = PAPIER
theme-lcd = LCD
theme-system = SYSTEM
setup-motion = BEWEGUNG
motion-full = VOLL
motion-subtle = DEZENT
motion-off = AUS
setup-reduce-motion = Im System sind Animationen aus, daher steht der Regen still.
setup-sound = Einwahlgeräusch beim Verbinden
setup-test = TEST
setup-archives = ARCHIVE
setup-extract = zip-, 7z- und rar-Dateien nach dem Herunterladen entpacken
setup-delete-archives = Danach das Archiv löschen (Downloads auf diesen Computer)
setup-checksums = PRÜFSUMMEN
setup-verify = Downloads mit .sfv-, .md5- und .sha-Dateien daneben prüfen
setup-rar-tool = RAR-Dateien öffnet { $tool }
setup-rar-missing = Für RAR-Dateien muss 7-Zip oder WinRAR installiert sein
setup-raw-irc = Rohe IRC-Zeilen im Protokoll zeigen
setup-index = XBINS-INDEX
setup-index-crawl = Suchindex im Hintergrund aufbauen, solange Xbins nichts zu tun hat
setup-index-clear = LEEREN
setup-index-note = Nutzt die offene Xbins-Verbindung nur, wenn sie sonst nicht gebraucht wird, und fragt den Bot nie nach einem Login.

## FTP servers

servers-title = FTP-SERVER
servers-none = Noch keine Server gespeichert.
servers-edit = BEARBEITEN
servers-delete = LÖSCHEN
servers-add = + NEU
server-add-title = FTP-SERVER HINZUFÜGEN
server-edit-title = FTP-SERVER BEARBEITEN
server-name = NAME
server-address = ADRESSE
server-port = PORT
server-user = BENUTZER
server-password = PASSWORT
server-default-name = Meine Xbox
server-fatx = Xbox (FATX): hierher kopierte Namen passen in 42 Zeichen
server-help = Eine gemoddete Xbox nimmt meist Benutzer xbox, Passwort xbox. Das Passwort liegt im Schlüsselbund des Systems.
server-error-address = die Adresse fehlt
server-error-port = der Port muss eine Zahl von 1 bis 65535 sein
scan-button = LAN DURCHSUCHEN
scan-tooltip = Nach FTP-Servern wie einer gemoddeten Xbox in diesem Netzwerk suchen
scan-idle = findet Xboxen und andere FTP-Server in diesem Netzwerk
scan-running = suche…
scan-none = kein FTP-Server hat geantwortet
scan-found = { $n } gefunden · einen wählen, um das Formular auszufüllen

## Search (Alt+F7)

search-title = XBINS DURCHSUCHEN
search-hint = Wörter aus Name oder Pfad
search-new = Nur Neues (letzte { $days } Tage)
search-stats = Index: { $folders } Ordner · { $files } Dateien · { $size }
search-unlisted = noch zu lesende Ordner: { $n }
search-crawling = indiziere…
search-crawl-off = Hintergrund-Indizierung aus
search-loading = Index wird geladen…
search-empty-index = Der Index ist leer. Er füllt sich, solange Xbins verbunden ist und nichts anderes zu tun hat, und mit jedem geöffneten Ordner.
search-type = Zum Suchen tippen.
search-none = Nichts gefunden.
search-more = Die ersten { $n } Treffer.
search-go = ÖFFNEN [ENTER]
search-copy = KOPIEREN [F5]
search-new-tag = NEU
search-no-target = zuerst einen lokalen Ordner oder Server in einem Bereich öffnen, der nicht Xbins zeigt

# go to folder

goto-title = GEHE ZU ORDNER · { $server }
goto-searching = Suche…
goto-none = Keine Spiele- oder App-Ordner gefunden.
goto-open = ÖFFNEN [ENTER]
goto-refresh = NEU SUCHEN [^R]
goto-kind-games = SPIELE
goto-kind-apps = APPS
goto-kind-other = ANDERE
goto-new = NEU
goto-free = { $size } frei
goto-why-xbox = Gehe zu Ordner (Strg+G) gibt es nur in einem Bereich, der eine Xbox zeigt

# saves

key-saves = Spielstände
saves-title = SPIELSTÄNDE
saves-pc = PC-BIBLIOTHEK
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = suche Spielstände…
saves-reading = lese { $done }/{ $total }
saves-failed = Spielstände nicht lesbar
saves-count = Spiele: { $games } · Spielstände: { $saves } · { $size }
saves-selected = { $n } ausgewählt
saves-no-xbox = Keine Xbox geöffnet. Eine in einem Bereich zeigen, dann AKTUALISIEREN drücken.
saves-none-yet = Noch keine Spielstände auf dieser Xbox.
saves-empty-pc = Noch keine Spielstände in der Bibliothek. Welche von der Xbox kopieren oder AUS ORDNER HINZUFÜGEN nutzen.
saves-no-library = Larnax findet seinen Einstellungsordner nicht, in dem die Bibliothek liegt.
saves-no-copy = KEINE KOPIE
saves-copy-to-xbox = AUF XBOX KOPIEREN →
saves-copy-to-pc = ← AUF PC KOPIEREN
saves-delete = LÖSCHEN
saves-add = AUS ORDNER HINZUFÜGEN
saves-refresh = AKTUALISIEREN [^R]
saves-help = Klick wählt · Strg+Klick fügt hinzu · Umschalt+Klick wählt einen Bereich · die Zeile eines Spiels wählt alle seine Spielstände
saves-copy-title = SPIELSTÄNDE KOPIEREN
saves-replace-title = ERSETZEN?
saves-copy-confirm =
    { $n ->
        [one] 1 Spielstand nach { $target } kopieren?
       *[other] { $n } Spielstände nach { $target } kopieren?
    }
saves-replace = Schon vorhanden, wird ersetzt:
saves-replace-button = ERSETZEN
saves-copy = KOPIEREN
saves-no-copy-warn = Vom Spiel als KEINE KOPIE markiert: { $n }. Die Konsole lehnt sie womöglich ab.
saves-delete-title = SPIELSTÄNDE LÖSCHEN
saves-delete-confirm =
    { $n ->
        [one] 1 Spielstand von { $place } löschen?
       *[other] { $n } Spielstände von { $place } löschen?
    }
saves-delete-xbox-warn = Das löscht sie auf der Xbox selbst. Es lässt sich nicht rückgängig machen.
saves-import-title = SPIELSTÄNDE HINZUFÜGEN
saves-import-found = Spielstände in { $path } gefunden: { $n }
saves-import-game-why = Ohne Angabe des Spiels: { $n }. Die ID des Spiels eingeben (auf der Xbox der Ordner über dem Spielstand):
saves-import-game = SPIEL-ID
saves-import-game-hint = 8 Hex-Ziffern, z. B. 4D530004
saves-import = HINZUFÜGEN
saves-and-more = …und { $n } weitere
saves-queued =
    { $n ->
        [one] 1 Spielstand eingereiht – siehe Warteschlange
       *[other] { $n } Spielstände eingereiht – siehe Warteschlange
    }
saves-deleted = Spielstände gelöscht: { $n }
saves-imported = Spielstände zur Bibliothek hinzugefügt: { $n }
saves-import-none = keine Spielstände in { $path } gefunden

# updates

update-badge = Update { $version }
update-badge-tip = Eine neuere Larnax-Version ist da: für Details klicken
update-title = LARNAX-UPDATE
update-available = Larnax { $version } ist erschienen (installiert: { $current })
update-no-notes = Keine Versionshinweise.
update-trust = Wird vor dem Installieren mit der SHA-256-Prüfsumme des Release abgeglichen. Releases sind nicht codesigniert.
update-no-install = Auf diesem System kann Larnax Updates nicht selbst installieren: bitte von der Release-Seite herunterladen.
update-no-file = Dieses Release hat für dieses System keinen Download mit Prüfsumme: bitte von der Release-Seite herunterladen.
update-transfers =
    { $n ->
        [one] 1 Übertragung läuft. Sie ist gespeichert und geht nach dem Neustart weiter.
       *[other] { $n } Übertragungen laufen. Sie sind gespeichert und gehen nach dem Neustart weiter.
    }
update-install = INSTALLIEREN UND NEU STARTEN
update-downloading = lade { $got } von { $size }
update-installing = prüfe und installiere…
update-restarting = starte neu…
update-open-page = RELEASE-SEITE ÖFFNEN
update-skip = DIESE VERSION ÜBERSPRINGEN
update-later = SPÄTER
update-no-folder = Larnax findet seinen Einstellungsordner nicht, um das Update dorthin zu laden.
update-newest = Das ist die neueste Version.
setup-updates = UPDATES
setup-updates-check = Beim Start nach Updates suchen
setup-updates-now = JETZT PRÜFEN
setup-updates-checking = PRÜFE…
setup-updates-note = Fragt github.com nach dem neuesten Release und sendet sonst nichts: die Anfrage nennt nur diese Larnax-Version.

# store

key-store = Store
store-title = HOMEBREW-STORE
store-search-hint = Namen, Autoren, Beschreibungen durchsuchen
store-all = ALLE
store-count = { $shown } von { $total }
store-loading = Store wird geladen…
store-failed = Der Store ist nicht erreichbar: { $error }
store-retry = NOCHMAL
store-none = Nichts gefunden.
store-pick = Links ein Programm wählen.
store-by = von { $author }
store-no-description = Keine Beschreibung.
store-versions-loading = Versionen werden geladen…
store-versions-failed = Die Versionen konnten nicht gelesen werden: { $error }
store-no-versions = Der Store führt keine Versionen dieses Programms.
store-version = VERSION
store-size = GRÖSSE
store-date = DATUM
store-title-id = TITEL-ID
store-changelog = ÄNDERUNGEN
store-install = AUF XBOX INSTALLIEREN
store-install-to = INSTALLIEREN NACH { $path }
store-xbox = XBOX · { $name }
store-no-xbox = Keine Xbox offen: zum Installieren eine in einem Fenster anzeigen. Stöbern geht trotzdem.
store-busy = Eine andere Installation läuft gerade.
store-no-files = Diese Version hat nichts zum Herunterladen.
store-by-hand = Dashboards und BIOS-Dateien ändern, wie deine Xbox startet. Larnax installiert sie nicht: mach das von Hand.
store-checking = suche { $name } auf der Xbox…
store-downloading = lade { $name }: { $got } von { $size }
store-downloading-unknown = lade { $name }: { $got }
store-unpacking = entpacke { $name }…
store-queued = { $name } eingereiht — siehe Warteschlange
store-not-installed = { $name } nicht installiert: { $error }
store-replace-skipped = { $name } ist schon auf dieser Xbox: zum Ersetzen den Store erneut öffnen.
store-no-folder = Larnax findet seinen Einstellungsordner nicht, um dorthin herunterzuladen.
store-replace-title = SCHON AUF DIESER XBOX — DATEIEN ERSETZEN?
store-replace = { $path } ist schon da. Dateien mit gleichem Namen werden ersetzt, andere bleiben.
store-replace-button = ERSETZEN
store-footer = Store-Dienst von Team Resurgent. Larnax kann diese Dateien nicht prüfen: installiere nur, was du für vertrauenswürdig hältst.
store-refresh = NEU LADEN [^R]
