# Larnax: Español. Draft translation; corrections welcome.

## Function-key bar

key-pane = Panel
key-rename = Renombrar
key-copy = Copiar
key-mkdir = MkDir
key-delete = Borrar
key-search = Buscar
key-filter = Filtro
key-log = Registro
key-setup = Opciones
key-quit = Salir

## Connect screen (shown in capitals)

connect-motto = Abre el cofre. Abraza la locura.
connect-reaching = pidiendo a EFnet un acceso a Xbins
connect-dialing = llamando a { $server }
connect-answered = { $server } respondió ({ $seconds }s)
connect-registered = registrado en { $server } como { $nick }
connect-joined = dentro de #xbins en { $server }
connect-asked = acceso pedido al bot en { $server }
connect-logged-in = conectado como { $user }
connect-failed = fallo de conexión: { $error }
connect-listing-failed = fallo al listar: { $error }
connect-open = el cofre está abierto
connect-retrying = reintentando
connect-hint = Esc o clic para saltar · la conexión sigue
connect-hint-failed = R reintentar · Esc o clic para saltar

## Header

status-online = XBINS EN LÍNEA
status-connecting = CONECTANDO
status-error = ERROR DE XBINS
status-off = XBINS APAGADO
status-paused = EN PAUSA

## Panes

pane-local = LOCAL
pane-this-pc = ESTE EQUIPO
pane-add-server = + AÑADIR SERVIDOR FTP
pane-manage-servers = GESTIONAR SERVIDORES
pane-choose-folder = Elegir una carpeta
pane-filter = filtro
pane-col-name = NOMBRE
pane-col-size = TAMAÑO
pane-col-date = FECHA
pane-listing = LISTANDO { $path }
pane-items =
    { $n ->
        [one] 1 elemento
       *[other] { $n } elementos
    }
pane-marked =
    { $n ->
        [one] 1 marcado
       *[other] { $n } marcados
    }
pane-shown =
    { $n ->
        [one] 1 visible
       *[other] { $n } visibles
    }
pane-read-only = solo lectura
pane-listed-now = listado ahora mismo
pane-listed-ago = listado hace { $minutes } min
pane-listed-hours = listado hace { $hours } h
pane-listed-days = listado hace { $days } d
pane-title-id = { $title } · ID de título { $id }
pane-fatx-becomes = { $why }: en { $target } será { $name }

## Hints and refusals (shown in the log)

hint-copy-file = F5 lo copia al otro panel
hint-open-file = por ahora, los archivos se abren desde tu explorador de archivos
why-xbins-read-only = Xbins es de solo lectura
why-pick-folder = elige antes una carpeta
why-local-to-local = Larnax aún no copia entre carpetas locales
why-open-folders = abre antes una carpeta en ambos paneles
queued-items =
    { $n ->
        [one] 1 elemento en cola → { $target }
       *[other] { $n } elementos en cola → { $target }
    }
password-not-saved = contraseña no guardada: { $error }

## Queue

queue-title = COLA
queue-summary = { $active } activos · { $waiting } en espera · { $retrying } reintentando · { $failed } fallidos · { $done } hechos
queue-log = REGISTRO
queue-clear-done = QUITAR HECHOS
queue-retry-failed = REINTENTAR FALLIDOS
queue-pause-all = PAUSAR TODO
queue-resume-all = REANUDAR TODO
queue-empty = cola vacía · elige algo en Xbins y pulsa F5
queue-cancel = Cancelar

job-active = ACTIVO
job-check = VERIFICA
job-unpack = EXTRAE
job-wait = ESPERA
job-retry = REINTENTO
job-failed = FALLO
job-done = HECHO
job-cancelled = CANCELADO

job-listing = listando carpeta
job-checking = comprobando suma
job-unpacking = extrayendo
job-unpacking-size = extrayendo { $size }
job-eta = faltan { $time }
job-queued = en cola
job-attempt = intento { $attempt }/{ $max } en { $seconds }s
job-folder-queued = carpeta en cola
job-done-size = hecho { $size }
job-cancelled-info = cancelado
job-renamed = ⚠ FATX: guardado como { $name }
job-checked = Comprobado: { $how }
job-checksum-failed = Suma de control: { $why }

## Dialogs

dialog-mkdir = CREAR CARPETA
dialog-make = CREAR
dialog-rename = RENOMBRAR
dialog-delete = BORRAR
dialog-delete-items =
    { $n ->
        [one] 1 elemento
       *[other] { $n } elementos
    }
dialog-delete-confirm = ¿Borrar { $what }? Las carpetas se borran con todo su contenido.
dialog-delete-system = Esta es una unidad de sistema de la Xbox. Borrar el archivo equivocado aquí puede impedir que la Xbox arranque.
dialog-overwrite = SOBRESCRIBIR
dialog-overwrite-confirm = { $what } ya está ahí. ¿Copiar encima? Los archivos con el mismo nombre se reemplazan y las carpetas se combinan.
dialog-cancel = CANCELAR
dialog-close = CERRAR
dialog-save = GUARDAR

## Setup

setup-title = OPCIONES
setup-language = IDIOMA
setup-language-system = SISTEMA
setup-language-note = Las traducciones son nuevas: se agradecen correcciones en GitHub.
setup-theme = TEMA
theme-dark = OSCURO
theme-paper = PAPEL
theme-lcd = LCD
theme-system = SISTEMA
setup-motion = MOVIMIENTO
motion-full = COMPLETO
motion-subtle = SUAVE
motion-off = NO
setup-reduce-motion = El sistema tiene las animaciones desactivadas, así que la lluvia queda quieta.
setup-sound = Sonido de módem en la pantalla de conexión
setup-test = PROBAR
setup-archives = ARCHIVOS COMPRIMIDOS
setup-extract = Extraer archivos zip, 7z y rar tras descargarlos
setup-delete-archives = Después, borrar el comprimido (descargas a este equipo)
setup-checksums = SUMAS DE CONTROL
setup-verify = Comprobar las descargas con los archivos .sfv, .md5 y .sha que haya junto a ellas
setup-rar-tool = Los RAR se abren con { $tool }
setup-rar-missing = Para los RAR hace falta tener 7-Zip o WinRAR instalado
setup-raw-irc = Mostrar las líneas IRC en bruto en el registro
setup-index = ÍNDICE DE XBINS
setup-index-crawl = Crear el índice de búsqueda en segundo plano mientras Xbins está libre
setup-index-clear = VACIAR
setup-index-note = Usa la conexión abierta con Xbins solo cuando nada más la necesita, y nunca pide un acceso al bot.

## FTP servers

servers-title = SERVIDORES FTP
servers-none = Aún no hay servidores guardados.
servers-edit = EDITAR
servers-delete = BORRAR
servers-add = + AÑADIR
server-add-title = AÑADIR SERVIDOR FTP
server-edit-title = EDITAR SERVIDOR FTP
server-name = NOMBRE
server-address = DIRECCIÓN
server-port = PUERTO
server-user = USUARIO
server-password = CONTRASEÑA
server-default-name = Mi Xbox
server-fatx = Xbox (FATX): los nombres copiados aquí caben en 42 caracteres
server-help = Una Xbox con softmod suele usar usuario xbox y contraseña xbox. La contraseña se guarda en el llavero del sistema.
server-error-address = falta la dirección
server-error-port = el puerto debe ser un número del 1 al 65535
scan-button = BUSCAR EN LA RED
scan-tooltip = Buscar servidores FTP, como una Xbox con softmod, en esta red
scan-idle = encuentra Xbox y otros servidores FTP en esta red
scan-running = buscando…
scan-none = ningún servidor FTP respondió
scan-found = { $n } encontrados · elige uno para rellenar el formulario

## Search (Alt+F7)

search-title = BUSCAR EN XBINS
search-hint = palabras del nombre o la ruta
search-new = Solo lo nuevo (últimos { $days } días)
search-stats = Índice: { $folders } carpetas · { $files } archivos · { $size }
search-unlisted = carpetas por listar: { $n }
search-crawling = indexando…
search-crawl-off = indexado en segundo plano desactivado
search-loading = Cargando el índice…
search-empty-index = El índice está vacío. Se llena mientras Xbins está conectado y sin nada que hacer, y con cada carpeta que abres.
search-type = Escribe para buscar.
search-none = No se encontró nada.
search-more = Se muestran los primeros { $n } resultados.
search-go = IR [ENTER]
search-copy = COPIAR [F5]
search-new-tag = NUEVO
search-no-target = abre antes una carpeta local o un servidor en un panel que no muestre Xbins

# go to folder

goto-title = IR A CARPETA · { $server }
goto-searching = Buscando…
goto-none = No se encontraron carpetas de juegos ni de aplicaciones.
goto-open = ABRIR [ENTER]
goto-refresh = BUSCAR DE NUEVO [^R]
goto-kind-games = JUEGOS
goto-kind-apps = APPS
goto-kind-other = OTRAS
goto-new = NUEVA
goto-free = { $size } libres
goto-why-xbox = ir a carpeta (Ctrl+G) es para un panel que muestra una Xbox

# saves

key-saves = Partidas
saves-title = PARTIDAS GUARDADAS
saves-pc = BIBLIOTECA DEL PC
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = buscando partidas…
saves-reading = leyendo { $done }/{ $total }
saves-failed = no se pudieron leer las partidas
saves-count = juegos: { $games } · partidas: { $saves } · { $size }
saves-selected = seleccionadas: { $n }
saves-no-xbox = No hay ninguna Xbox abierta. Muestra una en un panel y pulsa ACTUALIZAR.
saves-none-yet = Esta Xbox aún no tiene partidas guardadas.
saves-empty-pc = La biblioteca aún no tiene partidas. Copia alguna desde la Xbox o usa AÑADIR DE CARPETA.
saves-no-library = Larnax no encuentra su carpeta de configuración para guardar la biblioteca.
saves-no-copy = NO COPIAR
saves-copy-to-xbox = COPIAR A LA XBOX →
saves-copy-to-pc = ← COPIAR AL PC
saves-delete = BORRAR
saves-add = AÑADIR DE CARPETA
saves-refresh = ACTUALIZAR [^R]
saves-help = Clic elige · Ctrl+clic añade · Mayús+clic elige un tramo · la línea de un juego elige todas sus partidas
saves-copy-title = COPIAR PARTIDAS
saves-replace-title = ¿REEMPLAZAR?
saves-copy-confirm =
    { $n ->
        [one] ¿Copiar 1 partida a { $target }?
       *[other] ¿Copiar { $n } partidas a { $target }?
    }
saves-replace = Ya están ahí y se reemplazarán:
saves-replace-button = REEMPLAZAR
saves-copy = COPIAR
saves-no-copy-warn =
    { $n ->
        [one] 1 partida está marcada NO COPIAR por su juego: puede que la consola la rechace.
       *[other] { $n } partidas están marcadas NO COPIAR por sus juegos: puede que la consola las rechace.
    }
saves-delete-title = BORRAR PARTIDAS
saves-delete-confirm =
    { $n ->
        [one] ¿Borrar 1 partida de { $place }?
       *[other] ¿Borrar { $n } partidas de { $place }?
    }
saves-delete-xbox-warn = Se borran en la propia Xbox. No se puede deshacer.
saves-import-title = AÑADIR PARTIDAS
saves-import-found =
    { $n ->
        [one] 1 partida encontrada en { $path }:
       *[other] { $n } partidas encontradas en { $path }:
    }
saves-import-game-why =
    { $n ->
        [one] 1 de ellas no indica a qué juego pertenece. Escribe el ID del juego (en la Xbox, la carpeta encima de la partida):
       *[other] { $n } de ellas no indican a qué juego pertenecen. Escribe el ID del juego (en la Xbox, la carpeta encima de la partida):
    }
saves-import-game = ID DEL JUEGO
saves-import-game-hint = 8 dígitos hex, p. ej. 4D530004
saves-import = AÑADIR
saves-and-more = …y { $n } más
saves-queued =
    { $n ->
        [one] 1 partida en cola — mira la cola
       *[other] { $n } partidas en cola — mira la cola
    }
saves-deleted = partidas borradas: { $n }
saves-imported = partidas añadidas a la biblioteca: { $n }
saves-import-none = no se encontraron partidas guardadas en { $path }

# updates

update-badge = actualización { $version }
update-badge-tip = Hay una versión más nueva de Larnax: haz clic para ver los detalles
update-title = ACTUALIZACIÓN DE LARNAX
update-available = Ya está Larnax { $version } (tienes la { $current })
update-no-notes = Sin notas de la versión.
update-trust = Se comprueba con el SHA-256 de la versión antes de instalarla. Las versiones no están firmadas digitalmente.
update-no-install = En este sistema Larnax no puede instalar actualizaciones por sí mismo: descárgala desde la página de la versión.
update-no-file = Esta versión no tiene una descarga con suma de comprobación para este sistema: descárgala desde la página de la versión.
update-transfers =
    { $n ->
        [one] Hay 1 transferencia en curso. Queda guardada y sigue después del reinicio.
       *[other] Hay { $n } transferencias en curso. Quedan guardadas y siguen después del reinicio.
    }
update-install = INSTALAR Y REINICIAR
update-downloading = descargando { $got } de { $size }
update-installing = comprobando e instalando…
update-restarting = reiniciando…
update-open-page = ABRIR PÁGINA DE LA VERSIÓN
update-skip = SALTAR ESTA VERSIÓN
update-later = MÁS TARDE
update-no-folder = Larnax no encuentra su carpeta de configuración para descargar ahí la actualización.
update-newest = Tienes la versión más reciente.
setup-updates = ACTUALIZACIONES
setup-updates-check = Buscar actualizaciones al iniciar
setup-updates-now = BUSCAR AHORA
setup-updates-checking = BUSCANDO…
setup-updates-note = Pregunta a github.com por la versión más reciente y no envía nada más: la petición solo indica esta versión de Larnax.

# store

key-store = Tienda
store-title = TIENDA HOMEBREW
store-search-hint = buscar nombres, autores, descripciones
store-all = TODO
store-count = { $shown } de { $total }
store-loading = cargando la tienda…
store-failed = No se pudo conectar con la tienda: { $error }
store-retry = REINTENTAR
store-none = No hay coincidencias.
store-pick = Elige un programa a la izquierda.
store-by = de { $author }
store-no-description = Sin descripción.
store-versions-loading = cargando versiones…
store-versions-failed = No se pudieron leer las versiones: { $error }
store-no-versions = La tienda no tiene versiones de este programa.
store-version = VERSIÓN
store-size = TAMAÑO
store-date = FECHA
store-title-id = ID DE TÍTULO
store-changelog = CAMBIOS
store-install = INSTALAR EN LA XBOX
store-install-to = INSTALAR EN { $path }
store-xbox = XBOX · { $name }
store-no-xbox = No hay ninguna Xbox abierta: muestra una en un panel para instalar. Puedes seguir mirando.
store-busy = Hay otra instalación en curso.
store-no-files = Esta versión no tiene nada que descargar.
store-by-hand = Los dashboards y los archivos BIOS cambian cómo arranca tu Xbox. Larnax no los instala: hazlo a mano.
store-checking = buscando { $name } en la Xbox…
store-downloading = descargando { $name }: { $got } de { $size }
store-downloading-unknown = descargando { $name }: { $got }
store-unpacking = descomprimiendo { $name }…
store-queued = { $name } en cola — mira la cola
store-not-installed = { $name } no instalado: { $error }
store-replace-skipped = { $name } ya está en esta Xbox: abre la tienda otra vez para reemplazarlo.
store-no-folder = Larnax no encuentra su carpeta de ajustes para descargar en ella.
store-replace-title = YA ESTÁ EN ESTA XBOX — ¿REEMPLAZAR ARCHIVOS?
store-replace = { $path } ya existe. Los archivos con el mismo nombre se reemplazan; los demás se conservan.
store-replace-button = REEMPLAZAR
store-footer = Servicio de tienda de Team Resurgent. Larnax no puede comprobar estos archivos: instala solo lo que sea de confianza.
store-refresh = ACTUALIZAR [^R]
