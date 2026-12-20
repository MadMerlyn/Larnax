# Larnax: Русский. Draft translation; corrections welcome.

## Function-key bar

key-pane = Панель
key-rename = Переимен.
key-copy = Копировать
key-mkdir = MkDir
key-delete = Удалить
key-search = Поиск
key-filter = Фильтр
key-log = Журнал
key-setup = Настройки
key-quit = Выход

## Connect screen (shown in capitals)

connect-motto = Открой ларец. Прими безумие.
connect-reaching = запрашиваю у EFnet доступ к Xbins
connect-dialing = звоню на { $server }
connect-answered = { $server } ответил ({ $seconds }s)
connect-registered = зарегистрирован на { $server } как { $nick }
connect-joined = вошёл в #xbins на { $server }
connect-asked = попросил бота о доступе на { $server }
connect-logged-in = вход выполнен как { $user }
connect-failed = не удалось подключиться: { $error }
connect-listing-failed = не удалось получить список: { $error }
connect-open = ларец открыт
connect-retrying = пробую снова
connect-hint = Esc или щелчок — пропустить · соединение продолжается
connect-hint-failed = R — повторить · Esc или щелчок — пропустить

## Header

status-online = XBINS В СЕТИ
status-connecting = ПОДКЛЮЧЕНИЕ
status-error = ОШИБКА XBINS
status-off = XBINS ВЫКЛ.
status-paused = ПАУЗА

## Panes

pane-local = ЛОКАЛЬНО
pane-this-pc = ЭТОТ КОМПЬЮТЕР
pane-add-server = + ДОБАВИТЬ FTP-СЕРВЕР
pane-manage-servers = УПРАВЛЕНИЕ СЕРВЕРАМИ
pane-choose-folder = Выбрать папку
pane-filter = фильтр
pane-col-name = ИМЯ
pane-col-size = РАЗМЕР
pane-col-date = ДАТА
pane-listing = ЧТЕНИЕ { $path }
pane-items =
    { $n ->
        [one] { $n } элемент
        [few] { $n } элемента
       *[other] { $n } элементов
    }
pane-marked = отмечено: { $n }
pane-shown = показано: { $n }
pane-read-only = только чтение
pane-listed-now = обновлено только что
pane-listed-ago = обновлено { $minutes } мин назад
pane-listed-hours = обновлено { $hours } ч назад
pane-listed-days = обновлено { $days } дн. назад
pane-title-id = { $title } · ID игры { $id }
pane-fatx-becomes = { $why }: на { $target } станет { $name }

## Hints and refusals (shown in the log)

hint-copy-file = F5 копирует его в другую панель
hint-open-file = пока файлы открываются через файловый менеджер
why-xbins-read-only = Xbins доступен только для чтения
why-pick-folder = сначала выберите папку
why-local-to-local = Larnax пока не копирует между локальными папками
why-open-folders = сначала откройте папку в обеих панелях
queued-items =
    { $n ->
        [one] в очередь добавлен { $n } элемент → { $target }
        [few] в очередь добавлено { $n } элемента → { $target }
       *[other] в очередь добавлено { $n } элементов → { $target }
    }
password-not-saved = пароль не сохранён: { $error }

## Queue

queue-title = ОЧЕРЕДЬ
queue-summary = активно { $active } · ждёт { $waiting } · повтор { $retrying } · ошибок { $failed } · готово { $done }
queue-log = ЖУРНАЛ
queue-clear-done = УБРАТЬ ГОТОВЫЕ
queue-retry-failed = ПОВТОРИТЬ ОШИБКИ
queue-pause-all = ПАУЗА
queue-resume-all = ПРОДОЛЖИТЬ
queue-empty = очередь пуста · выберите что-нибудь на Xbins и нажмите F5
queue-cancel = Отменить

job-active = АКТИВНО
job-check = ПРОВЕРКА
job-unpack = РАСПАКОВКА
job-wait = ОЖИДАНИЕ
job-retry = ПОВТОР
job-failed = ОШИБКА
job-done = ГОТОВО
job-cancelled = ОТМЕНА

job-listing = чтение папки
job-checking = проверка суммы
job-unpacking = распаковка
job-unpacking-size = распаковка { $size }
job-eta = осталось { $time }
job-queued = в очереди
job-attempt = попытка { $attempt }/{ $max } через { $seconds }s
job-folder-queued = папка в очереди
job-done-size = готово { $size }
job-cancelled-info = отменено
job-renamed = ⚠ FATX: сохранено как { $name }
job-checked = Проверено: { $how }
job-checksum-failed = Контрольная сумма: { $why }

## Dialogs

dialog-mkdir = НОВАЯ ПАПКА
dialog-make = СОЗДАТЬ
dialog-rename = ПЕРЕИМЕНОВАТЬ
dialog-delete = УДАЛИТЬ
dialog-delete-items =
    { $n ->
        [one] { $n } элемент
        [few] { $n } элемента
       *[other] { $n } элементов
    }
dialog-delete-confirm = Удалить { $what }? Папки удаляются вместе со всем содержимым.
dialog-delete-system = Это системный диск Xbox. Если удалить здесь не тот файл, Xbox может перестать запускаться.
dialog-overwrite = ЗАМЕНИТЬ
dialog-overwrite-confirm = { $what } уже есть. Копировать поверх? Файлы с тем же именем будут заменены, папки объединены.
dialog-cancel = ОТМЕНА
dialog-close = ЗАКРЫТЬ
dialog-save = СОХРАНИТЬ

## Setup

setup-title = НАСТРОЙКИ
setup-language = ЯЗЫК
setup-language-system = СИСТЕМНЫЙ
setup-language-note = Переводы новые: исправления приветствуются на GitHub.
setup-theme = ТЕМА
theme-dark = ТЁМНАЯ
theme-paper = БУМАГА
theme-lcd = LCD
theme-system = СИСТЕМНАЯ
setup-motion = АНИМАЦИЯ
motion-full = ПОЛНАЯ
motion-subtle = СДЕРЖАННАЯ
motion-off = ВЫКЛ.
setup-reduce-motion = В системе отключены анимации, поэтому дождь стоит на месте.
setup-sound = Звук модема на экране подключения
setup-test = ПРОВЕРИТЬ
setup-archives = АРХИВЫ
setup-extract = Распаковывать zip, 7z и rar после загрузки
setup-delete-archives = Затем удалять архив (загрузки на этот компьютер)
setup-checksums = КОНТРОЛЬНЫЕ СУММЫ
setup-verify = Проверять загрузки по файлам .sfv, .md5 и .sha рядом с ними
setup-rar-tool = Файлы RAR открываются через { $tool }
setup-rar-missing = Для файлов RAR нужен установленный 7-Zip или WinRAR
setup-raw-irc = Показывать сырые строки IRC в журнале
setup-index = ИНДЕКС XBINS
setup-index-crawl = Строить поисковый индекс в фоне, пока Xbins простаивает
setup-index-clear = ОЧИСТИТЬ
setup-index-note = Использует открытое соединение с Xbins, только когда оно больше ни для чего не нужно, и никогда не просит у бота логин.

## FTP servers

servers-title = FTP-СЕРВЕРЫ
servers-none = Серверов пока нет.
servers-edit = ИЗМЕНИТЬ
servers-delete = УДАЛИТЬ
servers-add = + ДОБАВИТЬ
server-add-title = ДОБАВИТЬ FTP-СЕРВЕР
server-edit-title = ИЗМЕНИТЬ FTP-СЕРВЕР
server-name = ИМЯ
server-address = АДРЕС
server-port = ПОРТ
server-user = ПОЛЬЗОВАТЕЛЬ
server-password = ПАРОЛЬ
server-default-name = Мой Xbox
server-fatx = Xbox (FATX): имена при копировании сюда укладываются в 42 символа
server-help = Xbox с софтмодом обычно принимает пользователя xbox и пароль xbox. Пароль хранится в системной связке ключей.
server-error-address = не указан адрес
server-error-port = порт должен быть числом от 1 до 65535
scan-button = ПОИСК В СЕТИ
scan-tooltip = Искать FTP-серверы, например Xbox с софтмодом, в этой сети
scan-idle = находит Xbox и другие FTP-серверы в этой сети
scan-running = поиск…
scan-none = ни один FTP-сервер не ответил
scan-found = найдено: { $n } · выберите один, чтобы заполнить форму

## Search (Alt+F7)

search-title = ПОИСК ПО XBINS
search-hint = слова из имени или пути
search-new = Только новое (последние { $days } дн.)
search-stats = Индекс: папок { $folders } · файлов { $files } · { $size }
search-unlisted = папок в очереди: { $n }
search-crawling = индексация…
search-crawl-off = фоновая индексация выключена
search-loading = Загрузка индекса…
search-empty-index = Индекс пуст. Он заполняется, пока Xbins подключён и ничем не занят, и с каждой открытой папкой.
search-type = Начните вводить для поиска.
search-none = Ничего не найдено.
search-more = Показаны первые результаты: { $n }.
search-go = ПЕРЕЙТИ [ENTER]
search-copy = КОПИРОВАТЬ [F5]
search-new-tag = НОВОЕ
search-no-target = сначала откройте локальную папку или сервер в панели, где не показан Xbins

# go to folder

goto-title = ПЕРЕЙТИ К ПАПКЕ · { $server }
goto-searching = Поиск…
goto-none = Папки с играми и приложениями не найдены.
goto-open = ОТКРЫТЬ [ENTER]
goto-refresh = ИСКАТЬ СНОВА [^R]
goto-kind-games = ИГРЫ
goto-kind-apps = ПРИЛОЖЕНИЯ
goto-kind-other = ДРУГИЕ
goto-new = НОВАЯ
goto-free = свободно { $size }
goto-why-xbox = переход к папке (Ctrl+G) работает в панели, где открыт Xbox

# saves

key-saves = Сохранения
saves-title = СОХРАНЕНИЯ ИГР
saves-pc = БИБЛИОТЕКА НА ПК
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = ищу сохранения…
saves-reading = чтение { $done }/{ $total }
saves-failed = не удалось прочитать сохранения
saves-count = игр: { $games } · сохранений: { $saves } · { $size }
saves-selected = выбрано: { $n }
saves-no-xbox = Xbox не открыт. Откройте его в панели и нажмите ОБНОВИТЬ.
saves-none-yet = На этом Xbox пока нет сохранений.
saves-empty-pc = В библиотеке пока нет сохранений. Скопируйте их с Xbox или нажмите ДОБАВИТЬ ИЗ ПАПКИ.
saves-no-library = Larnax не находит свою папку настроек, где хранится библиотека.
saves-no-copy = БЕЗ КОПИИ
saves-copy-to-xbox = КОПИРОВАТЬ НА XBOX →
saves-copy-to-pc = ← КОПИРОВАТЬ НА ПК
saves-delete = УДАЛИТЬ
saves-add = ДОБАВИТЬ ИЗ ПАПКИ
saves-refresh = ОБНОВИТЬ [^R]
saves-help = Щелчок выбирает · Ctrl+щелчок добавляет · Shift+щелчок выбирает диапазон · строка игры выбирает все её сохранения
saves-copy-title = КОПИРОВАНИЕ СОХРАНЕНИЙ
saves-replace-title = ЗАМЕНИТЬ?
saves-copy-confirm = Скопировать сохранения ({ $n }) → { $target }?
saves-replace = Уже есть и будут заменены:
saves-replace-button = ЗАМЕНИТЬ
saves-copy = КОПИРОВАТЬ
saves-no-copy-warn = Сохранений с пометкой игры БЕЗ КОПИИ: { $n }. Консоль может их не принять.
saves-delete-title = УДАЛЕНИЕ СОХРАНЕНИЙ
saves-delete-confirm = Удалить сохранения ({ $n })? Где: { $place }
saves-delete-xbox-warn = Они будут удалены на самом Xbox. Это нельзя отменить.
saves-import-title = ДОБАВЛЕНИЕ СОХРАНЕНИЙ
saves-import-found = Найдено сохранений в { $path }: { $n }
saves-import-game-why = Без указания игры: { $n }. Введите ID игры (на Xbox это папка над сохранением):
saves-import-game = ID ИГРЫ
saves-import-game-hint = 8 шестнадцатеричных цифр, напр. 4D530004
saves-import = ДОБАВИТЬ
saves-and-more = …и ещё { $n }
saves-queued = в очередь добавлено сохранений: { $n } — смотрите очередь
saves-deleted = удалено сохранений: { $n }
saves-imported = добавлено в библиотеку сохранений: { $n }
saves-import-none = в { $path } не найдено сохранений

# updates

update-badge = обновление { $version }
update-badge-tip = Вышла новая версия Larnax: нажмите, чтобы узнать подробности
update-title = ОБНОВЛЕНИЕ LARNAX
update-available = Вышел Larnax { $version } (у вас { $current })
update-no-notes = Описания выпуска нет.
update-trust = Перед установкой сверяется с SHA-256 из выпуска. Выпуски не подписаны цифровой подписью.
update-no-install = На этой системе Larnax не может сам установить обновление: скачайте его со страницы выпуска.
update-no-file = В этом выпуске нет файла с контрольной суммой для этой системы: скачайте его со страницы выпуска.
update-transfers = Незавершённых передач: { $n }. Они сохранены и продолжатся после перезапуска.
update-install = УСТАНОВИТЬ И ПЕРЕЗАПУСТИТЬ
update-downloading = загрузка { $got } из { $size }
update-installing = проверка и установка…
update-restarting = перезапуск…
update-open-page = ОТКРЫТЬ СТРАНИЦУ ВЫПУСКА
update-skip = ПРОПУСТИТЬ ЭТУ ВЕРСИЮ
update-later = ПОЗЖЕ
update-no-folder = Larnax не находит свою папку настроек, чтобы скачать туда обновление.
update-newest = У вас самая новая версия.
setup-updates = ОБНОВЛЕНИЯ
setup-updates-check = Проверять обновления при запуске
setup-updates-now = ПРОВЕРИТЬ СЕЙЧАС
setup-updates-checking = ПРОВЕРКА…
setup-updates-note = Спрашивает у github.com самый новый выпуск и больше ничего не отправляет: в запросе есть только эта версия Larnax.

# store

key-store = Магазин
store-title = МАГАЗИН HOMEBREW
store-search-hint = поиск по названиям, авторам, описаниям
store-all = ВСЕ
store-count = { $shown } из { $total }
store-loading = загрузка магазина…
store-failed = Не удалось связаться с магазином: { $error }
store-retry = ПОВТОРИТЬ
store-none = Ничего не найдено.
store-pick = Выберите программу слева.
store-by = автор: { $author }
store-no-description = Нет описания.
store-versions-loading = загрузка версий…
store-versions-failed = Не удалось прочитать версии: { $error }
store-no-versions = В магазине нет версий этой программы.
store-version = ВЕРСИЯ
store-size = РАЗМЕР
store-date = ДАТА
store-title-id = ID ИГРЫ
store-changelog = ИЗМЕНЕНИЯ
store-install = УСТАНОВИТЬ НА XBOX
store-install-to = УСТАНОВИТЬ В { $path }
store-xbox = XBOX · { $name }
store-no-xbox = Xbox не открыт: откройте его в панели, чтобы устанавливать. Смотреть можно и так.
store-busy = Уже идёт другая установка.
store-no-files = В этой версии нечего скачивать.
store-by-hand = Дашборды и файлы BIOS меняют то, как запускается ваш Xbox. Larnax их не устанавливает: сделайте это вручную.
store-checking = ищу { $name } на Xbox…
store-downloading = скачивание { $name }: { $got } из { $size }
store-downloading-unknown = скачивание { $name }: { $got }
store-unpacking = распаковка { $name }…
store-queued = { $name } в очереди — см. очередь
store-not-installed = { $name } не установлен: { $error }
store-replace-skipped = { $name } уже есть на этом Xbox: откройте магазин снова, чтобы заменить.
store-no-folder = Larnax не находит свою папку настроек, чтобы скачать в неё.
store-replace-title = УЖЕ ЕСТЬ НА ЭТОМ XBOX — ЗАМЕНИТЬ ФАЙЛЫ?
store-replace = { $path } уже существует. Файлы с теми же именами заменяются; остальные остаются.
store-replace-button = ЗАМЕНИТЬ
store-footer = Магазин — сервис Team Resurgent. Larnax не может проверить эти файлы: устанавливайте только то, чему доверяете.
store-refresh = ОБНОВИТЬ [^R]
