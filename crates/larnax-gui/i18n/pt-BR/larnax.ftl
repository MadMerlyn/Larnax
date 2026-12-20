# Larnax: Português (Brasil). Draft translation; corrections welcome.

## Function-key bar

key-pane = Painel
key-rename = Renomear
key-copy = Copiar
key-mkdir = MkDir
key-delete = Excluir
key-search = Buscar
key-filter = Filtro
key-log = Registro
key-setup = Opções
key-quit = Sair

## Connect screen (shown in capitals)

connect-motto = Abra o baú. Abrace a loucura.
connect-reaching = pedindo ao EFnet um acesso ao Xbins
connect-dialing = discando para { $server }
connect-answered = { $server } respondeu ({ $seconds }s)
connect-registered = registrado em { $server } como { $nick }
connect-joined = entrou em #xbins no { $server }
connect-asked = acesso pedido ao bot no { $server }
connect-logged-in = conectado como { $user }
connect-failed = falha na conexão: { $error }
connect-listing-failed = falha ao listar: { $error }
connect-open = o baú está aberto
connect-retrying = tentando de novo
connect-hint = Esc ou clique para pular · a conexão continua
connect-hint-failed = R tentar de novo · Esc ou clique para pular

## Header

status-online = XBINS ONLINE
status-connecting = CONECTANDO
status-error = ERRO NO XBINS
status-off = XBINS DESLIGADO
status-paused = PAUSADO

## Panes

pane-local = LOCAL
pane-this-pc = ESTE PC
pane-add-server = + ADICIONAR SERVIDOR FTP
pane-manage-servers = GERENCIAR SERVIDORES
pane-choose-folder = Escolher uma pasta
pane-filter = filtro
pane-col-name = NOME
pane-col-size = TAMANHO
pane-col-date = DATA
pane-listing = LISTANDO { $path }
pane-items =
    { $n ->
        [one] { $n } item
       *[other] { $n } itens
    }
pane-marked =
    { $n ->
        [one] { $n } marcado
       *[other] { $n } marcados
    }
pane-shown =
    { $n ->
        [one] { $n } visível
       *[other] { $n } visíveis
    }
pane-read-only = somente leitura
pane-listed-now = listado agora
pane-listed-ago = listado há { $minutes } min
pane-listed-hours = listado há { $hours } h
pane-listed-days = listado há { $days } d
pane-title-id = { $title } · ID do título { $id }
pane-fatx-becomes = { $why }: no { $target } vira { $name }

## Hints and refusals (shown in the log)

hint-copy-file = F5 copia para o outro painel
hint-open-file = por enquanto, os arquivos abrem pelo gerenciador de arquivos
why-xbins-read-only = o Xbins é somente leitura
why-pick-folder = escolha uma pasta primeiro
why-local-to-local = o Larnax ainda não copia entre pastas locais
why-open-folders = abra uma pasta nos dois painéis primeiro
queued-items =
    { $n ->
        [one] { $n } item na fila → { $target }
       *[other] { $n } itens na fila → { $target }
    }
password-not-saved = senha não salva: { $error }

## Queue

queue-title = FILA
queue-summary = { $active } ativos · { $waiting } esperando · { $retrying } repetindo · { $failed } com falha · { $done } prontos
queue-log = REGISTRO
queue-clear-done = LIMPAR PRONTOS
queue-retry-failed = REPETIR FALHAS
queue-pause-all = PAUSAR TUDO
queue-resume-all = RETOMAR TUDO
queue-empty = fila vazia · escolha algo no Xbins e aperte F5
queue-cancel = Cancelar

job-active = ATIVO
job-check = CONFERE
job-unpack = EXTRAI
job-wait = ESPERA
job-retry = REPETE
job-failed = FALHOU
job-done = PRONTO
job-cancelled = CANCELADO

job-listing = listando pasta
job-checking = conferindo checksum
job-unpacking = extraindo
job-unpacking-size = extraindo { $size }
job-eta = faltam { $time }
job-queued = na fila
job-attempt = tentativa { $attempt }/{ $max } em { $seconds }s
job-folder-queued = pasta na fila
job-done-size = pronto { $size }
job-cancelled-info = cancelado
job-renamed = ⚠ FATX: salvo como { $name }
job-checked = Conferido: { $how }
job-checksum-failed = Checksum: { $why }

## Dialogs

dialog-mkdir = CRIAR PASTA
dialog-make = CRIAR
dialog-rename = RENOMEAR
dialog-delete = EXCLUIR
dialog-delete-items =
    { $n ->
        [one] { $n } item
       *[other] { $n } itens
    }
dialog-delete-confirm = Excluir { $what }? As pastas vão junto com tudo o que têm dentro.
dialog-delete-system = Esta é uma unidade de sistema do Xbox. Excluir o arquivo errado aqui pode impedir o Xbox de iniciar.
dialog-overwrite = SOBRESCREVER
dialog-overwrite-confirm = { $what } já está lá. Copiar por cima? Arquivos com o mesmo nome são substituídos e as pastas, mescladas.
dialog-cancel = CANCELAR
dialog-close = FECHAR
dialog-save = SALVAR

## Setup

setup-title = OPÇÕES
setup-language = IDIOMA
setup-language-system = SISTEMA
setup-language-note = As traduções são novas: correções são bem-vindas no GitHub.
setup-theme = TEMA
theme-dark = ESCURO
theme-paper = PAPEL
theme-lcd = LCD
theme-system = SISTEMA
setup-motion = MOVIMENTO
motion-full = COMPLETO
motion-subtle = SUAVE
motion-off = DESLIGADO
setup-reduce-motion = O sistema está com as animações desligadas, então a chuva fica parada.
setup-sound = Som de discagem na tela de conexão
setup-test = TESTAR
setup-archives = ARQUIVOS COMPACTADOS
setup-extract = Extrair arquivos zip, 7z e rar depois de baixar
setup-delete-archives = Depois, excluir o compactado (downloads para este computador)
setup-checksums = CHECKSUMS
setup-verify = Conferir os downloads com os arquivos .sfv, .md5 e .sha ao lado deles
setup-rar-tool = Arquivos RAR abrem com { $tool }
setup-rar-missing = Arquivos RAR precisam do 7-Zip ou WinRAR instalado
setup-raw-irc = Mostrar as linhas IRC brutas no registro
setup-index = ÍNDICE DO XBINS
setup-index-crawl = Montar o índice de busca em segundo plano enquanto o Xbins está ocioso
setup-index-clear = LIMPAR
setup-index-note = Usa a conexão aberta com o Xbins só quando nada mais precisa dela, e nunca pede um login ao bot.

## FTP servers

servers-title = SERVIDORES FTP
servers-none = Nenhum servidor salvo ainda.
servers-edit = EDITAR
servers-delete = EXCLUIR
servers-add = + ADICIONAR
server-add-title = ADICIONAR SERVIDOR FTP
server-edit-title = EDITAR SERVIDOR FTP
server-name = NOME
server-address = ENDEREÇO
server-port = PORTA
server-user = USUÁRIO
server-password = SENHA
server-default-name = Meu Xbox
server-fatx = Xbox (FATX): nomes copiados para cá cabem em 42 caracteres
server-help = Um Xbox com softmod costuma usar usuário xbox e senha xbox. A senha fica guardada no chaveiro do sistema.
server-error-address = falta o endereço
server-error-port = a porta deve ser um número de 1 a 65535
scan-button = PROCURAR NA REDE
scan-tooltip = Procurar servidores FTP, como um Xbox com softmod, nesta rede
scan-idle = encontra Xbox e outros servidores FTP nesta rede
scan-running = procurando…
scan-none = nenhum servidor FTP respondeu
scan-found = { $n } encontrados · escolha um para preencher o formulário

## Search (Alt+F7)

search-title = BUSCAR NO XBINS
search-hint = palavras do nome ou do caminho
search-new = Só novidades (últimos { $days } dias)
search-stats = Índice: { $folders } pastas · { $files } arquivos · { $size }
search-unlisted = pastas a listar: { $n }
search-crawling = indexando…
search-crawl-off = indexação em segundo plano desligada
search-loading = Carregando o índice…
search-empty-index = O índice está vazio. Ele se enche enquanto o Xbins está conectado e sem mais nada a fazer, e com cada pasta que você abre.
search-type = Digite para buscar.
search-none = Nada encontrado.
search-more = Mostrando os primeiros { $n } resultados.
search-go = IR [ENTER]
search-copy = COPIAR [F5]
search-new-tag = NOVO
search-no-target = primeiro abra uma pasta local ou um servidor num painel que não mostre o Xbins

# go to folder

goto-title = IR PARA PASTA · { $server }
goto-searching = Buscando…
goto-none = Nenhuma pasta de jogos ou apps encontrada.
goto-open = ABRIR [ENTER]
goto-refresh = BUSCAR DE NOVO [^R]
goto-kind-games = JOGOS
goto-kind-apps = APPS
goto-kind-other = OUTRAS
goto-new = NOVA
goto-free = { $size } livres
goto-why-xbox = ir para pasta (Ctrl+G) é para um painel que mostra um Xbox

# saves

key-saves = Saves
saves-title = JOGOS SALVOS
saves-pc = BIBLIOTECA DO PC
saves-xbox = XBOX · { $name }
saves-xbox-none = XBOX
saves-finding = procurando saves…
saves-reading = lendo { $done }/{ $total }
saves-failed = não foi possível ler os saves
saves-count = jogos: { $games } · saves: { $saves } · { $size }
saves-selected = selecionados: { $n }
saves-no-xbox = Nenhum Xbox aberto. Mostre um num painel e aperte ATUALIZAR.
saves-none-yet = Ainda não há jogos salvos neste Xbox.
saves-empty-pc = Ainda não há saves na biblioteca. Copie alguns do Xbox ou use ADICIONAR DE PASTA.
saves-no-library = O Larnax não encontra sua pasta de configurações para guardar a biblioteca.
saves-no-copy = SEM CÓPIA
saves-copy-to-xbox = COPIAR PARA XBOX →
saves-copy-to-pc = ← COPIAR PARA PC
saves-delete = EXCLUIR
saves-add = ADICIONAR DE PASTA
saves-refresh = ATUALIZAR [^R]
saves-help = Clique escolhe · Ctrl+clique adiciona · Shift+clique escolhe um trecho · a linha de um jogo escolhe todos os seus saves
saves-copy-title = COPIAR SAVES
saves-replace-title = SUBSTITUIR?
saves-copy-confirm =
    { $n ->
        [one] Copiar { $n } save para { $target }?
       *[other] Copiar { $n } saves para { $target }?
    }
saves-replace = Já estão lá e serão substituídos:
saves-replace-button = SUBSTITUIR
saves-copy = COPIAR
saves-no-copy-warn =
    { $n ->
        [one] { $n } save está marcado SEM CÓPIA pelo jogo: o console pode recusá-lo.
       *[other] { $n } saves estão marcados SEM CÓPIA pelos jogos: o console pode recusá-los.
    }
saves-delete-title = EXCLUIR SAVES
saves-delete-confirm =
    { $n ->
        [one] Excluir { $n } save de { $place }?
       *[other] Excluir { $n } saves de { $place }?
    }
saves-delete-xbox-warn = Isso os exclui no próprio Xbox. Não dá para desfazer.
saves-import-title = ADICIONAR SAVES
saves-import-found =
    { $n ->
        [one] { $n } save encontrado em { $path }:
       *[other] { $n } saves encontrados em { $path }:
    }
saves-import-game-why =
    { $n ->
        [one] { $n } deles não diz a que jogo pertence. Digite o ID do jogo (no Xbox, a pasta acima do save):
       *[other] { $n } deles não dizem a que jogo pertencem. Digite o ID do jogo (no Xbox, a pasta acima do save):
    }
saves-import-game = ID DO JOGO
saves-import-game-hint = 8 dígitos hex, ex. 4D530004
saves-import = ADICIONAR
saves-and-more = …e mais { $n }
saves-queued =
    { $n ->
        [one] { $n } save na fila — veja a fila
       *[other] { $n } saves na fila — veja a fila
    }
saves-deleted = saves excluídos: { $n }
saves-imported = saves adicionados à biblioteca: { $n }
saves-import-none = nenhum jogo salvo encontrado em { $path }

# updates

update-badge = atualização { $version }
update-badge-tip = Saiu uma versão mais nova do Larnax: clique para ver os detalhes
update-title = ATUALIZAÇÃO DO LARNAX
update-available = Saiu o Larnax { $version } (você tem o { $current })
update-no-notes = Sem notas da versão.
update-trust = Conferido com o SHA-256 da versão antes de ser instalado. As versões não têm assinatura digital.
update-no-install = Neste sistema o Larnax não consegue se atualizar sozinho: baixe a nova versão na página da versão.
update-no-file = Esta versão não tem um download com checksum para este sistema: baixe-a na página da versão.
update-transfers =
    { $n ->
        [one] 1 transferência em andamento. Ela está salva e continua depois de reiniciar.
       *[other] { $n } transferências em andamento. Elas estão salvas e continuam depois de reiniciar.
    }
update-install = INSTALAR E REINICIAR
update-downloading = baixando { $got } de { $size }
update-installing = conferindo e instalando…
update-restarting = reiniciando…
update-open-page = ABRIR PÁGINA DA VERSÃO
update-skip = PULAR ESTA VERSÃO
update-later = DEPOIS
update-no-folder = O Larnax não encontra sua pasta de configurações para baixar a atualização nela.
update-newest = Você tem a versão mais recente.
setup-updates = ATUALIZAÇÕES
setup-updates-check = Procurar atualizações ao iniciar
setup-updates-now = PROCURAR AGORA
setup-updates-checking = PROCURANDO…
setup-updates-note = Pergunta ao github.com qual é a versão mais recente e não envia mais nada: o pedido informa só esta versão do Larnax.

# store

key-store = Loja
store-title = LOJA HOMEBREW
store-search-hint = buscar nomes, autores, descrições
store-all = TUDO
store-count = { $shown } de { $total }
store-loading = carregando a loja…
store-failed = Não foi possível acessar a loja: { $error }
store-retry = TENTAR DE NOVO
store-none = Nada encontrado.
store-pick = Escolha um programa à esquerda.
store-by = por { $author }
store-no-description = Sem descrição.
store-versions-loading = carregando versões…
store-versions-failed = Não foi possível ler as versões: { $error }
store-no-versions = A loja não tem versões deste programa.
store-version = VERSÃO
store-size = TAMANHO
store-date = DATA
store-title-id = ID DO TÍTULO
store-changelog = MUDANÇAS
store-install = INSTALAR NO XBOX
store-install-to = INSTALAR EM { $path }
store-xbox = XBOX · { $name }
store-no-xbox = Nenhum Xbox aberto: mostre um num painel para instalar. Você ainda pode navegar.
store-busy = Outra instalação está em andamento.
store-no-files = Esta versão não tem nada para baixar.
store-by-hand = Dashboards e arquivos de BIOS mudam como o seu Xbox inicia. O Larnax não os instala: faça isso à mão.
store-checking = procurando { $name } no Xbox…
store-downloading = baixando { $name }: { $got } de { $size }
store-downloading-unknown = baixando { $name }: { $got }
store-unpacking = descompactando { $name }…
store-queued = { $name } na fila — veja a fila
store-not-installed = { $name } não instalado: { $error }
store-replace-skipped = { $name } já está neste Xbox: abra a loja de novo para substituí-lo.
store-no-folder = O Larnax não encontra sua pasta de configurações para baixar nela.
store-replace-title = JÁ ESTÁ NESTE XBOX — SUBSTITUIR ARQUIVOS?
store-replace = { $path } já existe. Arquivos com o mesmo nome são substituídos; os outros ficam.
store-replace-button = SUBSTITUIR
store-footer = Serviço de loja da Team Resurgent. O Larnax não pode verificar estes arquivos: instale só o que for de confiança.
store-refresh = ATUALIZAR [^R]
