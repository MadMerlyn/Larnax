# Larnax: Polski. Draft translation; corrections welcome.

## Function-key bar

key-pane = Panel
key-rename = Zmień nazwę
key-copy = Kopiuj
key-mkdir = MkDir
key-delete = Usuń
key-search = Szukaj
key-filter = Filtr
key-log = Dziennik
key-setup = Ustawienia
key-quit = Wyjdź

## Connect screen (shown in capitals)

connect-motto = Otwórz skrzynię. Przyjmij szaleństwo.
connect-reaching = proszę EFnet o dostęp do Xbins
connect-dialing = łączę z { $server }
connect-answered = { $server } odpowiedział ({ $seconds }s)
connect-registered = zarejestrowano na { $server } jako { $nick }
connect-joined = dołączono do #xbins na { $server }
connect-asked = poproszono bota o dostęp na { $server }
connect-logged-in = zalogowano jako { $user }
connect-failed = nie udało się połączyć: { $error }
connect-listing-failed = nie udało się wylistować: { $error }
connect-open = skrzynia jest otwarta
connect-retrying = ponawiam
connect-hint = Esc lub klik, aby pominąć · połączenie trwa dalej
connect-hint-failed = R ponów · Esc lub klik, aby pominąć

## Header

status-online = XBINS ONLINE
status-connecting = ŁĄCZENIE
status-error = BŁĄD XBINS
status-off = XBINS WYŁ.
status-paused = WSTRZYMANE

## Panes

pane-local = LOKALNIE
pane-this-pc = TEN KOMPUTER
pane-add-server = + DODAJ SERWER FTP
pane-manage-servers = ZARZĄDZAJ SERWERAMI
pane-choose-folder = Wybierz folder
pane-filter = filtr
pane-col-name = NAZWA
pane-col-size = ROZMIAR
pane-col-date = DATA
pane-listing = LISTOWANIE { $path }
pane-items =
    { $n ->
        [one] { $n } element
        [few] { $n } elementy
       *[other] { $n } elementów
    }
pane-marked =
    { $n ->
        [one] { $n } zaznaczony
       *[other] { $n } zaznaczonych
    }
pane-shown =
    { $n ->
        [one] { $n } widoczny
       *[other] { $n } widocznych
    }
pane-read-only = tylko do odczytu
pane-listed-now = wylistowano przed chwilą
pane-listed-ago = wylistowano { $minutes } min temu
pane-listed-hours = wylistowano { $hours } godz. temu
pane-listed-days = wylistowano { $days } dni temu
pane-title-id = { $title } · ID tytułu { $id }
pane-fatx-becomes = { $why }: na { $target } stanie się { $name }

## Hints and refusals (shown in the log)

hint-copy-file = F5 kopiuje go do drugiego panelu
hint-open-file = na razie pliki otwiera się z menedżera plików
why-xbins-read-only = Xbins jest tylko do odczytu
why-pick-folder = najpierw wybierz folder
why-local-to-local = Larnax nie kopiuje jeszcze między folderami lokalnymi
why-open-folders = najpierw otwórz folder w obu panelach
queued-items =
    { $n ->
        [one] dodano { $n } element do kolejki → { $target }
        [few] dodano { $n } elementy do kolejki → { $target }
       *[other] dodano { $n } elementów do kolejki → { $target }
    }
password-not-saved = nie zapisano hasła: { $error }

## Queue

queue-title = KOLEJKA
queue-summary = aktywne { $active } · czeka { $waiting } · ponawiane { $retrying } · błędy { $failed } · gotowe { $done }
queue-log = DZIENNIK
queue-clear-done = USUŃ GOTOWE
queue-retry-failed = PONÓW BŁĘDNE
queue-pause-all = WSTRZYMAJ
queue-resume-all = WZNÓW
queue-empty = kolejka pusta · wybierz coś na Xbins i naciśnij F5
queue-cancel = Anuluj

job-active = AKTYWNE
job-check = SPRAWDZA
job-unpack = ROZPAKUJE
job-wait = CZEKA
job-retry = PONÓW
job-failed = BŁĄD
job-done = GOTOWE
job-cancelled = ANULOWANE

job-listing = listowanie folderu
job-checking = sprawdzanie sumy
job-unpacking = rozpakowywanie
job-unpacking-size = rozpakowywanie { $size }
job-eta = zostało { $time }
job-queued = w kolejce
job-attempt = próba { $attempt }/{ $max } za { $seconds }s
job-folder-queued = folder w kolejce
job-done-size = gotowe { $size }
job-cancelled-info = anulowano
job-renamed = ⚠ FATX: zapisano jako { $name }
job-checked = Sprawdzono: { $how }
job-checksum-failed = Suma kontrolna: { $why }

## Dialogs

dialog-mkdir = NOWY FOLDER
dialog-make = UTWÓRZ
dialog-rename = ZMIEŃ NAZWĘ
dialog-delete = USUŃ
dialog-delete-items =
    { $n ->
        [one] { $n } element
        [few] { $n } elementy
       *[other] { $n } elementów
    }
dialog-delete-confirm = Usunąć { $what }? Foldery znikną razem z całą zawartością.
dialog-delete-system = To dysk systemowy Xboksa. Usunięcie tu niewłaściwego pliku może sprawić, że Xbox przestanie się uruchamiać.
dialog-overwrite = ZASTĄP
dialog-overwrite-confirm = { $what } już tam jest. Skopiować mimo to? Pliki o tej samej nazwie zostaną zastąpione, a foldery scalone.
dialog-cancel = ANULUJ
dialog-close = ZAMKNIJ
dialog-save = ZAPISZ

## Setup

setup-title = USTAWIENIA
setup-language = JĘZYK
setup-language-system = SYSTEMOWY
setup-language-note = Tłumaczenia są nowe: poprawki mile widziane na GitHubie.
setup-theme = MOTYW
theme-dark = CIEMNY
theme-paper = PAPIER
theme-lcd = LCD
theme-system = SYSTEMOWY
setup-motion = RUCH
motion-full = PEŁNY
motion-subtle = SUBTELNY
motion-off = WYŁ.
setup-reduce-motion = System ma wyłączone animacje, więc deszcz stoi w miejscu.
setup-sound = Dźwięk modemu na ekranie łączenia
setup-test = TEST
setup-archives = ARCHIWA
setup-extract = Rozpakowuj pliki zip, 7z i rar po pobraniu
setup-delete-archives = Potem usuń archiwum (pobrane na ten komputer)
setup-checksums = SUMY KONTROLNE
setup-verify = Sprawdzaj pobrane pliki z plikami .sfv, .md5 i .sha obok nich
setup-rar-tool = Pliki RAR otwiera { $tool }
setup-rar-missing = Pliki RAR wymagają zainstalowanego 7-Zip lub WinRAR
setup-raw-irc = Pokazuj surowe linie IRC w dzienniku
setup-index = INDEKS XBINS
setup-index-crawl = Buduj indeks wyszukiwania w tle, gdy Xbins jest bezczynny
setup-index-clear = WYCZYŚĆ
setup-index-note = Używa otwartego połączenia z Xbins tylko wtedy, gdy nic innego go nie potrzebuje, i nigdy nie prosi bota o login.

## FTP servers

servers-title = SERWERY FTP
servers-none = Nie zapisano jeszcze żadnych serwerów.
servers-edit = EDYTUJ
servers-delete = USUŃ
servers-add = + DODAJ
server-add-title = DODAJ SERWER FTP
server-edit-title = EDYTUJ SERWER FTP
server-name = NAZWA
server-address = ADRES
server-port = PORT
server-user = UŻYTKOWNIK
server-password = HASŁO
server-default-name = Mój Xbox
server-fatx = Xbox (FATX): kopiowane tu nazwy mieszczą się w 42 znakach
server-help = Xbox z softmodem zwykle przyjmuje użytkownika xbox i hasło xbox. Hasło jest trzymane w pęku kluczy systemu.
server-error-address = brak adresu
server-error-port = port musi być liczbą od 1 do 65535
scan-button = SKANUJ SIEĆ
scan-tooltip = Szukaj serwerów FTP, takich jak Xbox z softmodem, w tej sieci
scan-idle = znajduje Xboksy i inne serwery FTP w tej sieci
scan-running = skanowanie…
scan-none = żaden serwer FTP nie odpowiedział
scan-found = znaleziono: { $n } · wybierz jeden, aby wypełnić formularz

## Search (Alt+F7)

search-title = SZUKAJ W XBINS
search-hint = słowa z nazwy lub ścieżki
search-new = Tylko nowe (ostatnie { $days } dni)
search-stats = Indeks: folderów { $folders } · plików { $files } · { $size }
search-unlisted = folderów do wylistowania: { $n }
search-crawling = indeksowanie…
search-crawl-off = indeksowanie w tle wyłączone
search-loading = Wczytywanie indeksu…
search-empty-index = Indeks jest pusty. Wypełnia się, gdy Xbins jest połączony i nie ma nic innego do roboty, oraz z każdym otwartym folderem.
search-type = Pisz, aby szukać.
search-none = Nic nie znaleziono.
search-more = Pokazano pierwsze wyniki: { $n }.
search-go = IDŹ [ENTER]
search-copy = KOPIUJ [F5]
search-new-tag = NOWE
search-no-target = najpierw otwórz folder lokalny lub serwer w panelu, który nie pokazuje Xbins

# go to folder

goto-title = PRZEJDŹ DO FOLDERU · { $server }
goto-searching = Szukanie…
goto-none = Nie znaleziono folderów z grami ani aplikacjami.
goto-open = OTWÓRZ [ENTER]
goto-refresh = SZUKAJ PONOWNIE [^R]
goto-kind-games = GRY
goto-kind-apps = APLIKACJE
goto-kind-other = INNE
goto-new = NOWY
goto-free = { $size } wolne
goto-why-xbox = przejście do folderu (Ctrl+G) działa w panelu, który pokazuje Xboksa

# saves

key-saves = Zapisy
saves-title = ZAPISY GIER
saves-pc = BIBLIOTEKA NA PC
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = szukam zapisów…
saves-reading = czytam { $done }/{ $total }
saves-failed = nie udało się odczytać zapisów
saves-count = gry: { $games } · zapisy: { $saves } · { $size }
saves-selected = wybrane: { $n }
saves-no-xbox = Żaden Xbox nie jest otwarty. Pokaż go w panelu, potem naciśnij ODŚWIEŻ.
saves-none-yet = Na tym Xboksie nie ma jeszcze zapisów gier.
saves-empty-pc = W bibliotece nie ma jeszcze zapisów. Skopiuj jakieś z Xboksa albo użyj DODAJ Z FOLDERU.
saves-no-library = Larnax nie może znaleźć swojego folderu ustawień, w którym trzyma bibliotekę.
saves-no-copy = BEZ KOPII
saves-copy-to-xbox = KOPIUJ NA XBOX →
saves-copy-to-pc = ← KOPIUJ NA PC
saves-delete = USUŃ
saves-add = DODAJ Z FOLDERU
saves-refresh = ODŚWIEŻ [^R]
saves-help = Kliknięcie wybiera · Ctrl+klik dodaje · Shift+klik wybiera zakres · wiersz gry wybiera wszystkie jej zapisy
saves-copy-title = KOPIOWANIE ZAPISÓW
saves-replace-title = ZASTĄPIĆ?
saves-copy-confirm =
    { $n ->
        [one] Skopiować { $n } zapis? Cel: { $target }
        [few] Skopiować { $n } zapisy? Cel: { $target }
       *[other] Skopiować { $n } zapisów? Cel: { $target }
    }
saves-replace = Już tam są i zostaną zastąpione:
saves-replace-button = ZASTĄP
saves-copy = KOPIUJ
saves-no-copy-warn = Zapisy oznaczone przez grę jako BEZ KOPII: { $n }. Konsola może ich nie przyjąć.
saves-delete-title = USUWANIE ZAPISÓW
saves-delete-confirm =
    { $n ->
        [one] Usunąć { $n } zapis? Miejsce: { $place }
        [few] Usunąć { $n } zapisy? Miejsce: { $place }
       *[other] Usunąć { $n } zapisów? Miejsce: { $place }
    }
saves-delete-xbox-warn = To usuwa je na samym Xboksie. Tego nie da się cofnąć.
saves-import-title = DODAWANIE ZAPISÓW
saves-import-found = Zapisy znalezione w { $path }: { $n }
saves-import-game-why = Zapisy bez informacji, do jakiej gry należą: { $n }. Wpisz ID gry (na Xboksie to folder nad zapisem):
saves-import-game = ID GRY
saves-import-game-hint = 8 cyfr szesnastkowych, np. 4D530004
saves-import = DODAJ
saves-and-more = …i jeszcze { $n }
saves-queued = zapisy dodane do kolejki: { $n } — zobacz kolejkę
saves-deleted = usunięte zapisy: { $n }
saves-imported = zapisy dodane do biblioteki: { $n }
saves-import-none = nie znaleziono zapisów gier w { $path }

# updates

update-badge = aktualizacja { $version }
update-badge-tip = Jest nowsza wersja Larnax: kliknij, aby zobaczyć szczegóły
update-title = AKTUALIZACJA LARNAX
update-available = Wyszedł Larnax { $version } (masz { $current })
update-no-notes = Brak informacji o wydaniu.
update-trust = Przed instalacją sprawdzany sumą SHA-256 z wydania. Wydania nie są podpisane cyfrowo.
update-no-install = Na tym systemie Larnax nie zainstaluje aktualizacji sam: pobierz ją ze strony wydania.
update-no-file = To wydanie nie ma pliku z sumą kontrolną dla tego systemu: pobierz je ze strony wydania.
update-transfers = Trwające transfery: { $n }. Są zapisane i będą kontynuowane po ponownym uruchomieniu.
update-install = ZAINSTALUJ I URUCHOM PONOWNIE
update-downloading = pobieranie { $got } z { $size }
update-installing = sprawdzanie i instalowanie…
update-restarting = ponowne uruchamianie…
update-open-page = OTWÓRZ STRONĘ WYDANIA
update-skip = POMIŃ TĘ WERSJĘ
update-later = PÓŹNIEJ
update-no-folder = Larnax nie może znaleźć swojego folderu ustawień, do którego pobrałby aktualizację.
update-newest = Masz najnowszą wersję.
setup-updates = AKTUALIZACJE
setup-updates-check = Sprawdzaj aktualizacje przy starcie
setup-updates-now = SPRAWDŹ TERAZ
setup-updates-checking = SPRAWDZANIE…
setup-updates-note = Pyta github.com o najnowsze wydanie i nie wysyła nic więcej: zapytanie podaje tylko tę wersję Larnax.

# store

key-store = Sklep
store-title = SKLEP HOMEBREW
store-search-hint = szukaj w nazwach, autorach, opisach
store-all = WSZYSTKO
store-count = { $shown } z { $total }
store-loading = wczytywanie sklepu…
store-failed = Nie można połączyć się ze sklepem: { $error }
store-retry = PONÓW
store-none = Nic nie pasuje.
store-pick = Wybierz program po lewej.
store-by = autor: { $author }
store-no-description = Brak opisu.
store-versions-loading = wczytywanie wersji…
store-versions-failed = Nie można odczytać wersji: { $error }
store-no-versions = Sklep nie ma żadnej wersji tego programu.
store-version = WERSJA
store-size = ROZMIAR
store-date = DATA
store-title-id = ID TYTUŁU
store-changelog = ZMIANY
store-install = ZAINSTALUJ NA XBOX
store-install-to = INSTALUJ DO { $path }
store-xbox = XBOX · { $name }
store-no-xbox = Żaden Xbox nie jest otwarty: pokaż go w panelu, aby instalować. Przeglądać można dalej.
store-busy = Trwa inna instalacja.
store-no-files = Ta wersja nie ma nic do pobrania.
store-by-hand = Dashboardy i pliki BIOS zmieniają sposób uruchamiania Xboksa. Larnax ich nie instaluje: zrób to ręcznie.
store-checking = szukam { $name } na Xboksie…
store-downloading = pobieranie { $name }: { $got } z { $size }
store-downloading-unknown = pobieranie { $name }: { $got }
store-unpacking = rozpakowywanie { $name }…
store-queued = { $name } w kolejce — zobacz kolejkę
store-not-installed = { $name } nie zainstalowano: { $error }
store-replace-skipped = { $name } jest już na tym Xboksie: otwórz sklep ponownie, aby go zastąpić.
store-no-folder = Larnax nie może znaleźć swojego folderu ustawień, aby pobrać do niego.
store-replace-title = JUŻ JEST NA TYM XBOKSIE — ZASTĄPIĆ PLIKI?
store-replace = { $path } już istnieje. Pliki o tych samych nazwach zostaną zastąpione; pozostałe zostają.
store-replace-button = ZASTĄP
store-footer = Usługa sklepu od Team Resurgent. Larnax nie może sprawdzić tych plików: instaluj tylko to, czemu ufasz.
store-refresh = ODŚWIEŻ [^R]
