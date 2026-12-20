# Larnax interface text: English, the reference for every other language.
#
# Translators: keep the CAPITALS where the English has them (the look is a
# terminal), keep { $placeholders } as they are, and keep labels short:
# function-key labels and queue states have little room. Lines shown on the
# connect screen are put in capitals by the app.

## Function-key bar

key-pane = Pane
key-rename = Rename
key-copy = Copy
key-mkdir = MkDir
key-delete = Delete
key-search = Search
key-filter = Filter
key-log = Log
key-setup = Setup
key-quit = Quit

## Connect screen (shown in capitals)

connect-motto = Open the chest. Embrace the madness.
connect-reaching = reaching EFnet for an Xbins login
connect-dialing = dialing { $server }
connect-answered = { $server } answered ({ $seconds }s)
connect-registered = registered on { $server } as { $nick }
connect-joined = joined #xbins on { $server }
connect-asked = asked the bot for a login on { $server }
connect-logged-in = logged in as { $user }
connect-failed = connect failed: { $error }
connect-listing-failed = listing failed: { $error }
connect-open = the chest is open
connect-retrying = retrying
connect-hint = Esc or click to skip · the connection carries on
connect-hint-failed = R retry · Esc or click to skip

## Header

status-online = XBINS ONLINE
status-connecting = CONNECTING
status-error = XBINS ERROR
status-off = XBINS OFF
status-paused = PAUSED

## Panes

pane-local = LOCAL
pane-this-pc = THIS PC
pane-add-server = + ADD FTP SERVER
pane-manage-servers = MANAGE SERVERS
pane-choose-folder = Choose a folder
pane-filter = filter
pane-col-name = NAME
pane-col-size = SIZE
pane-col-date = DATE
pane-listing = LISTING { $path }
pane-items =
    { $n ->
        [one] 1 item
       *[other] { $n } items
    }
pane-marked = { $n } marked
pane-shown = { $n } shown
pane-read-only = read-only
pane-listed-now = listed just now
pane-listed-ago = listed { $minutes }m ago
pane-listed-hours = listed { $hours }h ago
pane-listed-days = listed { $days }d ago
pane-title-id = { $title } · title ID { $id }
pane-fatx-becomes = { $why }: becomes { $name } on { $target }

## Hints and refusals (shown in the log)

hint-copy-file = F5 copies it to the other pane
hint-open-file = files open from your file manager for now
why-xbins-read-only = Xbins is read-only
why-pick-folder = pick a folder first
why-local-to-local = copying between local folders isn't in Larnax yet
why-open-folders = open a folder in both panes first
queued-items =
    { $n ->
        [one] queued 1 item → { $target }
       *[other] queued { $n } items → { $target }
    }
password-not-saved = password not saved: { $error }

## Queue

queue-title = QUEUE
queue-summary = { $active } active · { $waiting } waiting · { $retrying } retrying · { $failed } failed · { $done } done
queue-log = LOG
queue-clear-done = CLEAR DONE
queue-retry-failed = RETRY FAILED
queue-pause-all = PAUSE ALL
queue-resume-all = RESUME ALL
queue-empty = nothing queued · select something on Xbins and press F5
queue-cancel = Cancel

# Queue states: one short word each, in capitals.
job-active = ACTIVE
job-check = CHECK
job-unpack = UNPACK
job-wait = WAIT
job-retry = RETRY
job-failed = FAILED
job-done = DONE
job-cancelled = CANCEL

job-listing = listing folder
job-checking = checking checksum
job-unpacking = unpacking
job-unpacking-size = unpacking { $size }
job-eta = ETA { $time }
job-queued = queued
job-attempt = attempt { $attempt }/{ $max } in { $seconds }s
job-folder-queued = folder queued
job-done-size = done { $size }
job-cancelled-info = cancelled
job-renamed = ⚠ FATX: saved as { $name }
job-checked = Checked: { $how }
job-checksum-failed = Checksum: { $why }

## Dialogs

dialog-mkdir = MAKE FOLDER
dialog-make = MAKE
dialog-rename = RENAME
dialog-delete = DELETE
dialog-delete-items =
    { $n ->
        [one] 1 item
       *[other] { $n } items
    }
dialog-delete-confirm = Delete { $what }? Folders go with everything in them.
dialog-delete-system = This is an Xbox system drive. Deleting the wrong file here can stop the Xbox from starting.
dialog-overwrite = OVERWRITE
dialog-overwrite-confirm = { $what } is already there. Copy over it? Files of the same name are replaced; folders are merged.
dialog-cancel = CANCEL
dialog-close = CLOSE
dialog-save = SAVE

## Setup

setup-title = SETUP
setup-language = LANGUAGE
setup-language-system = SYSTEM
setup-language-note = Translations are new: corrections are welcome on GitHub.
setup-theme = THEME
theme-dark = DARK
theme-paper = PAPER
theme-lcd = LCD
theme-system = SYSTEM
setup-motion = MOTION
motion-full = FULL
motion-subtle = SUBTLE
motion-off = OFF
setup-reduce-motion = The system has animations turned off, so the rain stays still.
setup-sound = Dial-in sound on the connect screen
setup-test = TEST
setup-archives = ARCHIVES
setup-extract = Unpack zip, 7z and rar files after downloading
setup-delete-archives = Then delete the archive (downloads to this computer)
setup-checksums = CHECKSUMS
setup-verify = Check downloads against .sfv, .md5 and .sha files next to them
setup-rar-tool = RAR files open with { $tool }
setup-rar-missing = RAR files need 7-Zip or WinRAR installed
setup-raw-irc = Show raw IRC lines in the log
setup-index = XBINS INDEX
setup-index-crawl = Build the search index in the background while Xbins is idle
setup-index-clear = CLEAR
setup-index-note = Uses the open Xbins connection only when nothing else needs it, and never asks the bot for a login.

## FTP servers

servers-title = FTP SERVERS
servers-none = No servers saved yet.
servers-edit = EDIT
servers-delete = DELETE
servers-add = + ADD
server-add-title = ADD FTP SERVER
server-edit-title = EDIT FTP SERVER
server-name = NAME
server-address = ADDRESS
server-port = PORT
server-user = USER
server-password = PASSWORD
server-default-name = My Xbox
server-fatx = Xbox (FATX): names copied here fit 42 characters
server-help = A softmodded Xbox usually takes user xbox, password xbox. The password is kept in your system keychain.
server-error-address = the address is missing
server-error-port = the port should be a number from 1 to 65535
scan-button = SCAN LAN
scan-tooltip = Look for FTP servers, such as a softmodded Xbox, on this network
scan-idle = finds Xboxes and other FTP servers on this network
scan-running = scanning…
scan-none = no FTP servers answered
scan-found = { $n } found · pick one to fill in the form

## Search (Alt+F7)

search-title = SEARCH XBINS
search-hint = words from the name or path
search-new = Only new (last { $days } days)
search-stats = Index: { $folders } folders · { $files } files · { $size }
search-unlisted = folders to list: { $n }
search-crawling = indexing…
search-crawl-off = background indexing off
search-loading = Loading the index…
search-empty-index = The index is empty. It fills while Xbins is connected and has nothing else to do, and with every folder you open.
search-type = Type to search.
search-none = Nothing found.
search-more = Showing the first { $n } results.
search-go = GO TO [ENTER]
search-copy = COPY [F5]
search-new-tag = NEW
search-no-target = first open a local folder or a server in a pane that isn't showing Xbins

# go to folder

goto-title = GO TO FOLDER · { $server }
goto-searching = Searching…
goto-none = No game or app folders found.
goto-open = OPEN [ENTER]
goto-refresh = SEARCH AGAIN [^R]
goto-kind-games = GAMES
goto-kind-apps = APPS
goto-kind-other = OTHER
goto-new = NEW
goto-free = { $size } free
goto-why-xbox = go to folder (Ctrl+G) is for a pane showing an Xbox

# saves

key-saves = Saves
saves-title = SAVED GAMES
saves-pc = PC LIBRARY
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = looking for saves…
saves-reading = reading { $done }/{ $total }
saves-failed = couldn't read the saves
saves-count =
    { $games ->
        [one] 1 game
       *[other] { $games } games
    } · { $saves ->
        [one] 1 save
       *[other] { $saves } saves
    } · { $size }
saves-selected = { $n } selected
saves-no-xbox = No Xbox is open. Show one in a pane, then press REFRESH.
saves-none-yet = No saved games on this Xbox yet.
saves-empty-pc = No saves in the library yet. Copy some from the Xbox, or use ADD FROM FOLDER.
saves-no-library = Larnax can't find its settings folder to keep the library in.
saves-no-copy = NO COPY
saves-copy-to-xbox = COPY TO XBOX →
saves-copy-to-pc = ← COPY TO PC
saves-delete = DELETE
saves-add = ADD FROM FOLDER
saves-refresh = REFRESH [^R]
saves-help = Click picks a save · Ctrl+click adds · Shift+click picks a run · a game's line picks all its saves
saves-copy-title = COPY SAVES
saves-replace-title = REPLACE?
saves-copy-confirm =
    { $n ->
        [one] Copy 1 save to { $target }?
       *[other] Copy { $n } saves to { $target }?
    }
saves-replace = Already there, and will be replaced:
saves-replace-button = REPLACE
saves-copy = COPY
saves-no-copy-warn =
    { $n ->
        [one] 1 save is marked NO COPY by its game: the console may refuse it.
       *[other] { $n } saves are marked NO COPY by their games: the console may refuse them.
    }
saves-delete-title = DELETE SAVES
saves-delete-confirm =
    { $n ->
        [one] Delete 1 save from { $place }?
       *[other] Delete { $n } saves from { $place }?
    }
saves-delete-xbox-warn = This deletes them on the Xbox itself. It cannot be undone.
saves-import-title = ADD SAVES
saves-import-found =
    { $n ->
        [one] Found 1 save in { $path }:
       *[other] Found { $n } saves in { $path }:
    }
saves-import-game-why =
    { $n ->
        [one] 1 of them doesn't say which game it belongs to. Type the game's ID (on the Xbox, the folder above the save):
       *[other] { $n } of them don't say which game they belong to. Type the game's ID (on the Xbox, the folder above the save):
    }
saves-import-game = GAME ID
saves-import-game-hint = 8 hex digits, e.g. 4D530004
saves-import = ADD
saves-and-more = …and { $n } more
saves-queued =
    { $n ->
        [one] queued 1 save — see the queue
       *[other] queued { $n } saves — see the queue
    }
saves-deleted = deleted saves: { $n }
saves-imported = added saves to the library: { $n }
saves-import-none = no saved games found in { $path }

# updates

update-badge = update { $version }
update-badge-tip = A newer Larnax is out: click for details
update-title = LARNAX UPDATE
update-available = Larnax { $version } is out (you have { $current })
update-no-notes = No release notes.
update-trust = Checked against the release's SHA-256 before it is installed. Releases are not code-signed.
update-no-install = Larnax can't install updates by itself on this system: download it from the release page.
update-no-file = This release has no download with a checksum for this system: download it from the release page.
update-transfers =
    { $n ->
        [one] 1 transfer is in progress. It is saved and carries on after the restart.
       *[other] { $n } transfers are in progress. They are saved and carry on after the restart.
    }
update-install = INSTALL AND RESTART
update-downloading = downloading { $got } of { $size }
update-installing = checking and installing…
update-restarting = restarting…
update-open-page = OPEN RELEASE PAGE
update-skip = SKIP THIS VERSION
update-later = LATER
update-no-folder = Larnax can't find its settings folder to download the update into.
update-newest = You have the newest version.
setup-updates = UPDATES
setup-updates-check = Check for updates at start
setup-updates-now = CHECK NOW
setup-updates-checking = CHECKING…
setup-updates-note = Asks github.com for the newest release and sends nothing else: the request names only this version of Larnax.

# store

key-store = Store
store-title = HOMEBREW STORE
store-search-hint = search names, authors, descriptions
store-all = ALL
store-count = { $shown } of { $total }
store-loading = loading the store…
store-failed = Couldn't reach the store: { $error }
store-retry = RETRY
store-none = Nothing matches.
store-pick = Pick a program on the left.
store-by = by { $author }
store-no-description = No description.
store-versions-loading = loading versions…
store-versions-failed = Couldn't read the versions: { $error }
store-no-versions = The store lists no versions of this program.
store-version = VERSION
store-size = SIZE
store-date = DATE
store-title-id = TITLE ID
store-changelog = CHANGES
store-install = INSTALL TO XBOX
store-install-to = INSTALL TO { $path }
store-xbox = XBOX · { $name }
store-no-xbox = No Xbox is open: show one in a pane to install. You can still browse.
store-busy = Another install is under way.
store-no-files = This version has nothing to download.
store-by-hand = Dashboards and BIOS files change how your Xbox starts. Larnax doesn't install them: do it by hand.
store-checking = looking on the Xbox for { $name }…
store-downloading = downloading { $name }: { $got } of { $size }
store-downloading-unknown = downloading { $name }: { $got }
store-unpacking = unpacking { $name }…
store-queued = queued { $name } — see the queue
store-not-installed = { $name } not installed: { $error }
store-replace-skipped = { $name } is already on this Xbox: open the store again to replace it.
store-no-folder = Larnax can't find its settings folder to download into.
store-replace-title = ALREADY ON THIS XBOX — REPLACE FILES?
store-replace = { $path } is already there. Files with the same names are replaced; others are kept.
store-replace-button = REPLACE
store-footer = Store service by Team Resurgent. Larnax can't check these files: install only what you trust.
store-refresh = REFRESH [^R]
