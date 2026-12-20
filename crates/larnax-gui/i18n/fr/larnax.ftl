# Larnax: Français. Draft translation; corrections welcome.

## Function-key bar

key-pane = Volet
key-rename = Renommer
key-copy = Copier
key-mkdir = MkDir
key-delete = Supprimer
key-search = Chercher
key-filter = Filtre
key-log = Journal
key-setup = Options
key-quit = Quitter

## Connect screen (shown in capitals)

connect-motto = Ouvre le coffre. Embrasse la folie.
connect-reaching = demande d'un accès Xbins sur EFnet
connect-dialing = appel de { $server }
connect-answered = { $server } a répondu ({ $seconds }s)
connect-registered = inscrit sur { $server } comme { $nick }
connect-joined = entré dans #xbins sur { $server }
connect-asked = accès demandé au bot sur { $server }
connect-logged-in = connecté en tant que { $user }
connect-failed = échec de la connexion : { $error }
connect-listing-failed = échec du listage : { $error }
connect-open = le coffre est ouvert
connect-retrying = nouvel essai
connect-hint = Échap ou clic pour passer · la connexion continue
connect-hint-failed = R réessayer · Échap ou clic pour passer

## Header

status-online = XBINS EN LIGNE
status-connecting = CONNEXION
status-error = ERREUR XBINS
status-off = XBINS ÉTEINT
status-paused = EN PAUSE

## Panes

pane-local = LOCAL
pane-this-pc = CE PC
pane-add-server = + AJOUTER UN SERVEUR FTP
pane-manage-servers = GÉRER LES SERVEURS
pane-choose-folder = Choisir un dossier
pane-filter = filtre
pane-col-name = NOM
pane-col-size = TAILLE
pane-col-date = DATE
pane-listing = LISTAGE { $path }
pane-items =
    { $n ->
        [one] { $n } élément
       *[other] { $n } éléments
    }
pane-marked =
    { $n ->
        [one] { $n } marqué
       *[other] { $n } marqués
    }
pane-shown =
    { $n ->
        [one] { $n } affiché
       *[other] { $n } affichés
    }
pane-read-only = lecture seule
pane-listed-now = listé à l'instant
pane-listed-ago = listé il y a { $minutes } min
pane-listed-hours = listé il y a { $hours } h
pane-listed-days = listé il y a { $days } j
pane-title-id = { $title } · ID de titre { $id }
pane-fatx-becomes = { $why } : devient { $name } sur { $target }

## Hints and refusals (shown in the log)

hint-copy-file = F5 le copie dans l'autre volet
hint-open-file = pour l'instant, les fichiers s'ouvrent depuis votre gestionnaire de fichiers
why-xbins-read-only = Xbins est en lecture seule
why-pick-folder = choisissez d'abord un dossier
why-local-to-local = Larnax ne copie pas encore entre dossiers locaux
why-open-folders = ouvrez d'abord un dossier dans les deux volets
queued-items =
    { $n ->
        [one] { $n } élément en file → { $target }
       *[other] { $n } éléments en file → { $target }
    }
password-not-saved = mot de passe non enregistré : { $error }

## Queue

queue-title = FILE
queue-summary = { $active } actifs · { $waiting } en attente · { $retrying } en reprise · { $failed } échoués · { $done } terminés
queue-log = JOURNAL
queue-clear-done = EFFACER TERMINÉS
queue-retry-failed = RELANCER ÉCHECS
queue-pause-all = TOUT SUSPENDRE
queue-resume-all = TOUT REPRENDRE
queue-empty = file vide · choisissez quelque chose sur Xbins et appuyez sur F5
queue-cancel = Annuler

job-active = ACTIF
job-check = VÉRIF
job-unpack = EXTRAIT
job-wait = ATTENTE
job-retry = REPRISE
job-failed = ÉCHEC
job-done = FINI
job-cancelled = ANNULÉ

job-listing = listage du dossier
job-checking = vérification de la somme
job-unpacking = extraction
job-unpacking-size = extraction de { $size }
job-eta = reste { $time }
job-queued = en file
job-attempt = essai { $attempt }/{ $max } dans { $seconds }s
job-folder-queued = dossier mis en file
job-done-size = fini { $size }
job-cancelled-info = annulé
job-renamed = ⚠ FATX : enregistré sous { $name }
job-checked = Vérifié : { $how }
job-checksum-failed = Somme de contrôle : { $why }

## Dialogs

dialog-mkdir = CRÉER UN DOSSIER
dialog-make = CRÉER
dialog-rename = RENOMMER
dialog-delete = SUPPRIMER
dialog-delete-items =
    { $n ->
        [one] { $n } élément
       *[other] { $n } éléments
    }
dialog-delete-confirm = Supprimer { $what } ? Les dossiers partent avec tout leur contenu.
dialog-delete-system = Ceci est un lecteur système de la Xbox. Supprimer le mauvais fichier ici peut empêcher la Xbox de démarrer.
dialog-overwrite = ÉCRASER
dialog-overwrite-confirm = { $what } est déjà là. Copier par-dessus ? Les fichiers du même nom sont remplacés, les dossiers fusionnés.
dialog-cancel = ANNULER
dialog-close = FERMER
dialog-save = ENREGISTRER

## Setup

setup-title = OPTIONS
setup-language = LANGUE
setup-language-system = SYSTÈME
setup-language-note = Les traductions sont nouvelles : les corrections sont bienvenues sur GitHub.
setup-theme = THÈME
theme-dark = SOMBRE
theme-paper = PAPIER
theme-lcd = LCD
theme-system = SYSTÈME
setup-motion = ANIMATION
motion-full = COMPLÈTE
motion-subtle = DISCRÈTE
motion-off = AUCUNE
setup-reduce-motion = Les animations sont désactivées dans le système : la pluie reste immobile.
setup-sound = Son de modem sur l'écran de connexion
setup-test = TESTER
setup-archives = ARCHIVES
setup-extract = Extraire les fichiers zip, 7z et rar après le téléchargement
setup-delete-archives = Puis supprimer l'archive (téléchargements vers cet ordinateur)
setup-checksums = SOMMES DE CONTRÔLE
setup-verify = Vérifier les téléchargements avec les fichiers .sfv, .md5 et .sha voisins
setup-rar-tool = Les fichiers RAR s'ouvrent avec { $tool }
setup-rar-missing = Les fichiers RAR demandent 7-Zip ou WinRAR installé
setup-raw-irc = Afficher les lignes IRC brutes dans le journal
setup-index = INDEX XBINS
setup-index-crawl = Construire l'index de recherche en arrière-plan quand Xbins est inactif
setup-index-clear = VIDER
setup-index-note = N'utilise la connexion Xbins ouverte que quand rien d'autre n'en a besoin, et ne demande jamais d'identifiants au bot.

## FTP servers

servers-title = SERVEURS FTP
servers-none = Aucun serveur enregistré pour l'instant.
servers-edit = MODIFIER
servers-delete = SUPPRIMER
servers-add = + AJOUTER
server-add-title = AJOUTER UN SERVEUR FTP
server-edit-title = MODIFIER LE SERVEUR FTP
server-name = NOM
server-address = ADRESSE
server-port = PORT
server-user = UTILISATEUR
server-password = MOT DE PASSE
server-default-name = Ma Xbox
server-fatx = Xbox (FATX) : les noms copiés ici tiennent en 42 caractères
server-help = Une Xbox softmoddée prend en général l'utilisateur xbox et le mot de passe xbox. Le mot de passe est gardé dans le trousseau du système.
server-error-address = l'adresse manque
server-error-port = le port doit être un nombre de 1 à 65535
scan-button = SCANNER LE RÉSEAU
scan-tooltip = Chercher des serveurs FTP, comme une Xbox softmoddée, sur ce réseau
scan-idle = trouve les Xbox et autres serveurs FTP de ce réseau
scan-running = recherche…
scan-none = aucun serveur FTP n'a répondu
scan-found = { $n } trouvé(s) · choisissez-en un pour remplir le formulaire

## Search (Alt+F7)

search-title = CHERCHER DANS XBINS
search-hint = mots du nom ou du chemin
search-new = Seulement les nouveautés ({ $days } derniers jours)
search-stats = Index : { $folders } dossiers · { $files } fichiers · { $size }
search-unlisted = dossiers à lister : { $n }
search-crawling = indexation…
search-crawl-off = indexation en arrière-plan désactivée
search-loading = Chargement de l'index…
search-empty-index = L'index est vide. Il se remplit quand Xbins est connecté sans rien d'autre à faire, et avec chaque dossier que vous ouvrez.
search-type = Tapez pour chercher.
search-none = Rien trouvé.
search-more = Les { $n } premiers résultats.
search-go = ALLER [ENTRÉE]
search-copy = COPIER [F5]
search-new-tag = NOUVEAU
search-no-target = ouvrez d'abord un dossier local ou un serveur dans un volet qui n'affiche pas Xbins

# go to folder

goto-title = ALLER AU DOSSIER · { $server }
goto-searching = Recherche…
goto-none = Aucun dossier de jeux ou d'applications trouvé.
goto-open = OUVRIR [ENTRÉE]
goto-refresh = CHERCHER À NOUVEAU [^R]
goto-kind-games = JEUX
goto-kind-apps = APPLIS
goto-kind-other = AUTRES
goto-new = NOUVEAU
goto-free = { $size } libres
goto-why-xbox = aller au dossier (Ctrl+G) sert pour un panneau qui affiche une Xbox

# saves

key-saves = Sauvegardes
saves-title = SAUVEGARDES
saves-pc = BIBLIOTHÈQUE PC
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = recherche des sauvegardes…
saves-reading = lecture { $done }/{ $total }
saves-failed = impossible de lire les sauvegardes
saves-count = jeux : { $games } · sauvegardes : { $saves } · { $size }
saves-selected = sélectionnées : { $n }
saves-no-xbox = Aucune Xbox ouverte. Affichez-en une dans un volet, puis appuyez sur ACTUALISER.
saves-none-yet = Pas encore de sauvegardes sur cette Xbox.
saves-empty-pc = Pas encore de sauvegardes dans la bibliothèque. Copiez-en depuis la Xbox, ou utilisez AJOUTER UN DOSSIER.
saves-no-library = Larnax ne trouve pas son dossier de réglages pour y ranger la bibliothèque.
saves-no-copy = NON COPIABLE
saves-copy-to-xbox = COPIER VERS XBOX →
saves-copy-to-pc = ← COPIER VERS PC
saves-delete = SUPPRIMER
saves-add = AJOUTER UN DOSSIER
saves-refresh = ACTUALISER [^R]
saves-help = Clic choisit · Ctrl+clic ajoute · Maj+clic choisit une plage · la ligne d'un jeu choisit toutes ses sauvegardes
saves-copy-title = COPIER DES SAUVEGARDES
saves-replace-title = REMPLACER ?
saves-copy-confirm =
    { $n ->
        [one] Copier { $n } sauvegarde vers { $target } ?
       *[other] Copier { $n } sauvegardes vers { $target } ?
    }
saves-replace = Déjà présentes, elles seront remplacées :
saves-replace-button = REMPLACER
saves-copy = COPIER
saves-no-copy-warn =
    { $n ->
        [one] { $n } sauvegarde est marquée NON COPIABLE par son jeu : la console peut la refuser.
       *[other] { $n } sauvegardes sont marquées NON COPIABLE par leur jeu : la console peut les refuser.
    }
saves-delete-title = SUPPRIMER DES SAUVEGARDES
saves-delete-confirm =
    { $n ->
        [one] Supprimer { $n } sauvegarde de { $place } ?
       *[other] Supprimer { $n } sauvegardes de { $place } ?
    }
saves-delete-xbox-warn = Elles sont supprimées sur la Xbox elle-même. C'est irréversible.
saves-import-title = AJOUTER DES SAUVEGARDES
saves-import-found =
    { $n ->
        [one] { $n } sauvegarde trouvée dans { $path } :
       *[other] { $n } sauvegardes trouvées dans { $path } :
    }
saves-import-game-why =
    { $n ->
        [one] { $n } d'entre elles ne dit pas à quel jeu elle appartient. Tapez l'ID du jeu (sur la Xbox, le dossier au-dessus de la sauvegarde) :
       *[other] { $n } d'entre elles ne disent pas à quel jeu elles appartiennent. Tapez l'ID du jeu (sur la Xbox, le dossier au-dessus de la sauvegarde) :
    }
saves-import-game = ID DU JEU
saves-import-game-hint = 8 chiffres hexa, p. ex. 4D530004
saves-import = AJOUTER
saves-and-more = …et { $n } de plus
saves-queued =
    { $n ->
        [one] { $n } sauvegarde en file — voir la file
       *[other] { $n } sauvegardes en file — voir la file
    }
saves-deleted = sauvegardes supprimées : { $n }
saves-imported = sauvegardes ajoutées à la bibliothèque : { $n }
saves-import-none = aucune sauvegarde trouvée dans { $path }

# updates

update-badge = mise à jour { $version }
update-badge-tip = Une version plus récente de Larnax est sortie : cliquez pour les détails
update-title = MISE À JOUR DE LARNAX
update-available = Larnax { $version } est sorti (vous avez { $current })
update-no-notes = Pas de notes de version.
update-trust = Vérifiée avec le SHA-256 de la version avant d'être installée. Les versions ne sont pas signées.
update-no-install = Sur ce système, Larnax ne peut pas s'installer lui-même : téléchargez-le depuis la page de la version.
update-no-file = Cette version n'a pas de téléchargement avec somme de contrôle pour ce système : téléchargez-le depuis la page de la version.
update-transfers =
    { $n ->
        [one] 1 transfert est en cours. Il est enregistré et reprend après le redémarrage.
       *[other] { $n } transferts sont en cours. Ils sont enregistrés et reprennent après le redémarrage.
    }
update-install = INSTALLER ET REDÉMARRER
update-downloading = téléchargement : { $got } sur { $size }
update-installing = vérification et installation…
update-restarting = redémarrage…
update-open-page = OUVRIR LA PAGE DE LA VERSION
update-skip = IGNORER CETTE VERSION
update-later = PLUS TARD
update-no-folder = Larnax ne trouve pas son dossier de réglages pour y télécharger la mise à jour.
update-newest = Vous avez la version la plus récente.
setup-updates = MISES À JOUR
setup-updates-check = Chercher les mises à jour au démarrage
setup-updates-now = CHERCHER MAINTENANT
setup-updates-checking = RECHERCHE…
setup-updates-note = Demande à github.com la version la plus récente et n'envoie rien d'autre : la requête ne donne que cette version de Larnax.

# store

key-store = Boutique
store-title = BOUTIQUE HOMEBREW
store-search-hint = chercher noms, auteurs, descriptions
store-all = TOUT
store-count = { $shown } sur { $total }
store-loading = chargement de la boutique…
store-failed = Impossible de joindre la boutique : { $error }
store-retry = RÉESSAYER
store-none = Aucun résultat.
store-pick = Choisissez un programme à gauche.
store-by = par { $author }
store-no-description = Pas de description.
store-versions-loading = chargement des versions…
store-versions-failed = Impossible de lire les versions : { $error }
store-no-versions = La boutique n'a aucune version de ce programme.
store-version = VERSION
store-size = TAILLE
store-date = DATE
store-title-id = ID DU TITRE
store-changelog = CHANGEMENTS
store-install = INSTALLER SUR LA XBOX
store-install-to = INSTALLER DANS { $path }
store-xbox = XBOX · { $name }
store-no-xbox = Aucune Xbox ouverte : affichez-en une dans un panneau pour installer. Vous pouvez toujours parcourir.
store-busy = Une autre installation est en cours.
store-no-files = Cette version n'a rien à télécharger.
store-by-hand = Les dashboards et les fichiers BIOS changent la façon dont votre Xbox démarre. Larnax ne les installe pas : faites-le à la main.
store-checking = recherche de { $name } sur la Xbox…
store-downloading = téléchargement de { $name } : { $got } sur { $size }
store-downloading-unknown = téléchargement de { $name } : { $got }
store-unpacking = décompression de { $name }…
store-queued = { $name } ajouté — voir la file
store-not-installed = { $name } non installé : { $error }
store-replace-skipped = { $name } est déjà sur cette Xbox : rouvrez la boutique pour le remplacer.
store-no-folder = Larnax ne trouve pas son dossier de réglages pour y télécharger.
store-replace-title = DÉJÀ SUR CETTE XBOX — REMPLACER LES FICHIERS ?
store-replace = { $path } existe déjà. Les fichiers de même nom sont remplacés ; les autres sont gardés.
store-replace-button = REMPLACER
store-footer = Service de boutique par Team Resurgent. Larnax ne peut pas vérifier ces fichiers : n'installez que ce en quoi vous avez confiance.
store-refresh = ACTUALISER [^R]
