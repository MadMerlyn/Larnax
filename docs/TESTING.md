# Larnax 0.2.1 test checklist

## Before you start

Work through the sections that apply to you and tick each item that works; anything that doesn't gets a report (template at the end). Every item is worth testing at least once, but the Xbox and Xbins sections matter most.

- Download Larnax 0.2.1 (or later) for your system from the [Releases page](https://github.com/MadMerlyn/Larnax/releases).
- Have ready: a modded Xbox on the same network with its FTP server running (XBMC, UnleashX, Evox or similar), its IP address, and its FTP user and password (often `xbox` / `xbox`).
- Optional for the archive tests: 7-Zip installed (needed for .rar files).
- Note your system (Windows / macOS / Linux and version) and your Xbox's dashboard and FTP server; every report needs them.
- When something goes wrong, press Ctrl+L to open the log and screenshot it.

## Install and first run

- [ ] **Windows:** unzip and run `larnax.exe`. SmartScreen may warn about an unknown publisher; More info → Run anyway works.
- [ ] **macOS:** unzip, right-click Larnax.app → Open, and it starts (on both Apple Silicon and Intel if you have them).
- [ ] **Linux:** unpack the tar.gz and run `./larnax`; note your distribution and desktop (X11 or Wayland).
- [ ] The window opens without errors, text is sharp, and nothing is cut off at your screen's scaling.
- [ ] The Larnax icon (green LAR/NAX, or LX when small) shows where your system shows app icons: the file in Explorer/Finder, the title bar, the taskbar or Dock, and Alt+Tab. On Linux, after `./install.sh`, Larnax is in the app menu with its icon, and the running window uses it too.
- [ ] Quit with F10 and start again: the panes reopen where you left them.

## Connecting to Xbins

Each connection costs one login from the Xbins bot on IRC, so don't restart over and over in a short time.

- [ ] The connect screen appears with code rain and handshake lines, and the panes open within about 20–40 seconds. Note how long it took.
- [ ] The dial-in sound plays and stops when the panes open (Setup → TEST plays it on demand). Note your speakers or headphones if it sounds wrong.
- [ ] Esc or a click skips the connect screen; the connection still finishes in the background.
- [ ] On a network that blocks IRC (some work or school networks), the screen turns amber with a clear message, and R retries.
- [ ] ~~With 2 or 3 Xbins connections set in Setup (F9), the panes open after the first login and the header shows the others coming online one at a time.~~ *Removed in 0.1.2: Xbins' FTP server refuses a second connection at the same time, so Larnax now uses one.*

## Browsing and keys

- [ ] Arrow keys, Page Up/Down, Home/End move the selection; Enter opens a folder; Backspace goes up.
- [ ] Tab switches panes; clicking a row selects it; double-click opens a folder.
- [ ] Space or Insert marks several files; Esc clears the marks.
- [ ] Ctrl+F filters the current folder; Esc clears the filter.
- [ ] Ctrl+R refreshes; going back to a folder you've seen on Xbins is instant.
- [ ] The pane menu `[ … ▾ ]` switches each pane between Xbins, LOCAL and your saved FTP servers; `…` picks a local folder.
- [ ] Browsing Xbins while a download runs works (with one connection the download pauses briefly, then carries on).

## Searching Xbins

The index fills from every Xbins folder you open, and from a slow background crawl that only uses the Xbins connection when nothing else needs it (it never asks the bot for another login). A full crawl takes hours; leave Larnax connected and idle for a while before these.

- [ ] The header shows `IDX` and a count; the dot after it blinks while the crawl lists folders, and the log says "indexing Xbins while the connection is idle".
- [ ] Downloads aren't slowed or paused by the crawl: start a download while the dot is blinking and note the speed.
- [ ] Alt+F7 (or clicking SEARCH in the key bar) opens the search; results appear as you type. Note how quick it feels once the index is big.
- [ ] Enter on a result opens its folder in the Xbins pane with it selected; F5 queues it to the other pane.
- [ ] "Only new" lists what turned up recently (this needs the crawl to have listed folders twice, days apart, so it may be empty at first).
- [ ] After a restart, Xbins folders you've opened before appear at once, then update if they changed; the footer says when they were listed.
- [ ] Setup (F9) → Xbins index: turning the crawl off stops the blinking; CLEAR empties the index.

## Downloads and the queue

- [ ] F5 on an Xbins file copies it to the local folder in the other pane; the queue shows progress, speed and time left. Note the speed you get.
- [ ] F5 on a whole Xbins folder copies everything inside it, keeping the folder structure.
- [ ] Several marked items queue together; the header counts active and waiting items.
- [ ] PAUSE ALL stops transfers and RESUME ALL continues them from where they stopped.
- [ ] Unplug the network (or turn Wi-Fi off) mid-download for a minute, then reconnect: the item shows RETRY and finishes without starting over.
- [ ] Quit during a download and start again: the queue comes back and the download resumes.
- [ ] ✕ cancels an item; CLEAR DONE removes finished ones; RETRY FAILED retries failed ones.
- [ ] A large download (1 GB or more) finishes and its size matches Xbins'.

## Your Xbox over FTP

This is the part least tested so far, so please be thorough. Back up anything important on the Xbox first.

- [ ] Pane menu → + ADD FTP SERVER: enter your Xbox's address and login, keep "Xbox (FATX)" ticked, SAVE. The pane shows the Xbox's drives (C, E, F…).
- [ ] Restart Larnax: the server is still listed and connects without asking for the password again.
- [ ] Browse into E:\\Apps (or similar); the listing matches what the Xbox has.
- [ ] Copy a file from your PC to the Xbox (F5 with the PC pane active); it appears on the Xbox and runs or opens correctly.
- [ ] Copy a folder from your PC to the Xbox, including an empty folder inside it.
- [ ] Copy from Xbins straight to the Xbox: the file goes via your PC and lands on the Xbox.
- [ ] Copy from the Xbox to your PC (a save or a screenshot is a good test).
- [ ] F7 makes a folder, F2 renames, and F8 deletes (a folder with everything inside) on the Xbox.
- [ ] Files with long names or characters such as + : ? show in amber with ⚠ while the Xbox is in the other pane; hovering shows the new name. After copying, the Xbox has the shortened name and the queue says "saved as …".
- [ ] F7 or F2 on the Xbox with a name over 42 characters is refused with a reason.
- [ ] Browsing the Xbox while something copies to it works.
- [ ] With the Xbox on, + ADD FTP SERVER → SCAN LAN finds it within a few seconds and marks it XBOX. Picking it fills in the address and login. **Please report the greeting text it shows** (and your dashboard), even if it's marked right; if it isn't marked XBOX, that's a bug to report.
- [ ] Browse into E:\\Apps (or E:\\Games): app folders show their real titles, dimmed, next to their names, filling in over a second or two. Hovering shows the title ID. Typing part of a title in the filter finds the folder.
- [ ] Browsing into another folder while titles are still filling in isn't held up.
- [ ] The same on your PC: a local folder of Xbox apps shows titles too.
- [ ] Apps with a title image show it as a small icon between the name and the title, once the titles are in. Hovering shows it large. Apps without one (much homebrew) just show the title. Say if an icon looks wrong (garbled, wrong colours, upside down), and which app it was.
- [ ] Copy a game disc image (.iso or .xiso of an original Xbox game) from your PC to the Xbox's Games folder (F5). The queue shows a folder named after the image, then its files one by one; no copy of the image is made on your PC. The game runs from the Xbox's menu. Note that `$SystemUpdate` (the disc's dashboard update) is left out on purpose.
- [ ] A disc image that is cut short, or isn't an Xbox image, is not sent as a folder (the second is sent as the plain file, or refused if over 4 GB); say what you saw.
- [ ] The same image copied to a non-Xbox FTP server goes as the .iso file itself.

## Saved games

Larnax keeps a library of saves on your PC (in its settings folder, under `saves`). You need an Xbox with a few saved games on its E drive; back up anything you care about first.

- [ ] With the Xbox open in a pane, Ctrl+S (or SAVES in the key bar) opens SAVED GAMES: PC LIBRARY on the left, the Xbox on the right. The Xbox side shows READING n/N while it reads, then the games that have saves. Note how long it took and how many games there were.
- [ ] Each game shows its picture and name, and its saves under it with their own picture (or the game's), name, size and date. Say if a picture looks wrong (garbled, wrong colours) or a name is missing, and which game it was. Saves without a picture show an empty box.
- [ ] With no Xbox open in either pane, the Xbox side says so plainly; open one, press REFRESH, and it fills in. An Xbox with no saves at all (a fresh E drive) says there are none yet.
- [ ] Click picks a save, Ctrl+click adds, Shift+click picks a run, and clicking a game's line picks all its saves. The tick boxes show what is picked.
- [ ] ← COPY TO PC queues the picked Xbox saves; the log says "queued N saves — see the queue", and once the queue has finished them the PC side shows them (with the games' names and pictures) without pressing REFRESH.
- [ ] COPY TO XBOX → sends saves from the PC library back; the Xbox side updates once the queue is done, and the game sees the save on the Xbox (load it, or look in the dashboard's memory screen).
- [ ] Copying a save the other side already has asks REPLACE? and names it; CANCEL leaves both sides alone.
- [ ] Copying a save marked NO COPY shows an amber warning that the console may refuse it. Note whether the Xbox (or the game) accepted it afterwards.
- [ ] DELETE on the PC side asks first, then removes the saves from the library.
- [ ] DELETE on the Xbox side asks in amber and says it cannot be undone; after DELETE the saves are gone from the Xbox (check in the dashboard).
- [ ] ADD FROM FOLDER: pick a folder holding saves (a copied UDATA folder, a game's folder, or a single save folder). The dialog lists what it found; saves whose game isn't known ask for the game's ID (8 hex digits) before ADD. After ADD they appear in the PC library.
- [ ] REFRESH (or Ctrl+R) reads both sides again from scratch.

## Homebrew store

The store is the Xbox Homebrew Store, a service by Team Resurgent; Larnax only reads its list and downloads what you install. Larnax can't check these files, so install only what you trust. You need an Xbox for the install items; browsing works without one.

- [ ] Ctrl+B (or STORE in the key bar) opens HOMEBREW STORE: it shows LOADING THE STORE… and then the list (name, author, category). Note how long it took and how many programs there were. Close it and press Ctrl+B again: the list is there at once.
- [ ] Typing in the search box narrows the list as you type (names, authors and descriptions, any case; every word must match). The category chips (ALL plus the store's categories) narrow it further; the line above the list says how many are shown.
- [ ] Clicking a program (or Up/Down) shows its name, author, category and description on the right, then its versions: the newest is picked, with its size, date, title ID (if any) and changes. Pick another version from the dropdown and the details change.
- [ ] With an Xbox open in a pane, INSTALL TO XBOX on an app: the row shows the folder (the Xbox's Apps folder) and "INSTALL TO /E/Apps/<folder>". The popup shows DOWNLOADING n OF size, then UNPACKING, then "QUEUED <name> — SEE THE QUEUE" (also in the log). The queue shows the program's folder going to the Xbox, and it runs from the dashboard.
- [ ] The same with a game: it goes into the Games folder. Pick another folder from the dropdown first and it goes there instead.
- [ ] Install the same program again: it asks ALREADY ON THIS XBOX — REPLACE FILES?; CANCEL leaves it alone, REPLACE sends it again.
- [ ] A dashboard or BIOS entry shows everything but has no INSTALL button, only the amber line saying to do it by hand.
- [ ] With no Xbox open in either pane, you can still browse; INSTALL TO XBOX is greyed out and says why.
- [ ] With the network unplugged (or the store down), opening the store (or REFRESH) shows a plain amber message with RETRY, and nothing hangs. Plug it back in and RETRY loads the list.
- [ ] Close the popup during a download: the install finishes by itself and still shows up in the queue. Esc doesn't close the popup while an install is under way.
- [ ] Once the queue has finished sending it, the `store-stage` folder in Larnax's settings folder is empty or gone (also after a restart).

## Checksums

On by default: Setup (F9) → Checksums. Many Xbins folders have no checksum files; any folder with an .sfv, .md5 or .sha file will do.

- [ ] Copy a folder that has an .sfv (or .md5) file to your PC: the queue shows CHECK after each listed file downloads, then DONE with ✓ and the method (hover for the list's name).
- [ ] Files the list doesn't mention finish as plain DONE, without ✓.
- [ ] Edit a hash in a local copy of the list, then copy that file again into the same folder: the queue shows RETRY ("checksum: … doesn't match"), it downloads once more, then FAILED. The file is kept, and RETRY FAILED downloads it again.
- [ ] Copy a single file first, then its .sfv on its own: the file is checked when the .sfv arrives.
- [ ] With the setting off, nothing shows CHECK.
- [ ] A large file (an ISO) checks without freezing the window, and the progress bar moves.

## Unpacking archives

On by default: Setup (F9) → Archives.

- [ ] A downloaded .zip unpacks next to itself into a folder; the queue shows UNPACK, then DONE, and the zip is kept.
- [ ] A .7z unpacks the same way.
- [ ] A .rar unpacks if 7-Zip or WinRAR is installed (Setup says which it found); without either, the log says it was left packed.
- [ ] A multi-part .rar (.part1.rar, .part2.rar…) unpacks once all parts are downloaded.
- [ ] An archive holding a single folder unpacks into that folder, not a folder inside a folder.
- [ ] Copying an archive from Xbins straight to the Xbox puts the unpacked folder on the Xbox, not the archive.
- [ ] With "Then delete the archive" ticked, the archive goes after unpacking.
- [ ] A damaged archive shows FAILED with a reason and leaves no half-unpacked folder behind.

## Themes and motion

- [ ] Setup (F9) → Theme: DARK, PAPER and LCD all switch instantly, and all text is easy to read in each.
- [ ] SYSTEM follows your system's light/dark setting, using the light theme you picked last; switching the system setting while Larnax is open changes it.
- [ ] Motion FULL, SUBTLE and OFF behave as named; OFF removes the rain.
- [ ] With your system's animation effects turned off, the rain stands still.
- [ ] The header rain speeds up while downloading.
- [ ] Note how much CPU Larnax uses when idle and while downloading (Task Manager or Activity Monitor), and whether the fan spins up.

## Languages

- [ ] Larnax starts in your system's language if it has it (English, German, Spanish, French, Italian, Polish, Brazilian Portuguese or Russian), otherwise in English.
- [ ] Setup (F9) → Language switches everything at once, and the choice is kept after a restart. SYSTEM goes back to following the system.
- [ ] If you speak one of these languages: note anything that reads oddly, is wrong, or is cut off, with a screenshot. These translations are drafts.

## Updates

Larnax asks GitHub for a newer release at start (at most every 20 hours) and, on Windows, can install it. Most of this can only be tried once a release newer than yours exists; until then, check what you can and say which items you couldn't try.

- [ ] Setup (F9) → Updates: "Check for updates at start" can be turned off and on, and stays as you left it after a restart.
- [ ] With no newer release out, CHECK NOW shows "YOU HAVE THE NEWEST VERSION" under the button (and in the log, Ctrl+L). With the network unplugged it shows the reason in amber instead, and nothing pops up.
- [ ] `larnax-cli update` says the same from the command line (it only checks, never installs).
- [ ] With a newer release out (testers with a build tool: lower `version` in `Cargo.toml`, e.g. to 0.0.1, and build), the header shows UPDATE and the new version within a few seconds of starting. It doesn't cover the title or the status box; on a narrow window it takes the status box's place.
- [ ] Clicking it opens the update dialog: the new and your version, the release notes (scrollable), and the line about the SHA-256 check. OPEN RELEASE PAGE opens the release in your browser; LATER closes the dialog and the badge stays.
- [ ] SKIP THIS VERSION hides the badge, also after a restart; it comes back only for a newer version than the one skipped.
- [ ] **Windows:** with a download running, INSTALL AND RESTART first says how many transfers are in progress; CANCEL goes back. Confirming shows the download's progress, then Larnax closes and the new version starts by itself, with the panes and queue as they were and the transfers carrying on.
- [ ] **Windows:** after the restart the header shows the new version, `larnax.exe.old` is next to `larnax.exe` for a moment at most, and it's gone after the next start.
- [ ] **Windows:** in a folder you can't write to (e.g. under Program Files), INSTALL AND RESTART fails with a clear amber message, the dialog's buttons still work, and the old version keeps running.
- [ ] **Linux / macOS:** the dialog has no INSTALL button and says to download the new version from the release page.

## Reporting a problem

One report per problem, copied from this template. Screenshots of the window and the log (Ctrl+L) help most. Post it to [GitHub Issues](https://github.com/MadMerlyn/Larnax/issues) with the title "TESTING - Issues Found".

```markdown
**What happened:**
**What I expected:**
**Steps to make it happen again:**
1.
2.
**How often:** every time / sometimes / once
**System:** Windows 11 / macOS 15 / Ubuntu 24.04 …
**Xbox:** dashboard and FTP server (e.g. XBMC4Gamers, UnleashX)
**Larnax version:** 0.2.1 (shown top left)
**Log / screenshots:**
```
