# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

# Tips: one short sentence shown in the status bar when a project opens, and
# on request from Help > Show a tip.
#
# For translators:
#
# - One sentence, read at a glance in a bar one line high. Keep it as short as
#   your language allows. It is cut with an ellipsis when it does not fit.
# - `{ settings-page-focus }` and the like are the names of pages and controls,
#   taken from the messages that label them. Keep every such reference exactly
#   as written, braces included, so the tip always shows the name your own
#   translation gives that page. Move it wherever your grammar needs it.
# - `{ $keys }` and the other `$` values are keyboard shortcuts, filled in by
#   the application as the writer has them set. Keep them too.
# - A menu name written out in a sentence (Work, Help, Close others) must be
#   spelled exactly as your translation of that menu row spells it, without its
#   `&`.
# - No dash used as punctuation.

## The tip itself, in the status bar

# What a screen reader is told when a tip appears. { $tip } is the sentence.
tips-announcement = Dica: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Ler esta dica na íntegra
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Mostrar-me
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Dica seguinte
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Ocultar esta dica

## Settings and the Help menu

settings-show-tips = Mostrar uma dica ao iniciar
settings-show-tips-tip = Quando abre um projeto, aparece uma dica curta na barra de estado, que desaparece ao fim de um minuto. Ajuda ▸ Mostrar uma dica mostra uma a qualquer momento, mesmo com esta opção desativada.
menu-help-tip = Mostrar uma &dica
shortcut-name-help-tip = Mostrar uma dica

## The tips

tip-work-settings = As definições próprias deste projeto estão em { settings-title }, na secção que tem o seu título.
tip-command-palette = Prima { $keys } e escreva parte do nome de um comando para o executar sem passar pelos menus.
tip-autosave-off = A gravação automática está desativada até a ativar em { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Uma nota torna-se uma entrada da bíblia da história quando lhe dá uma etiqueta com a opção { settings-tags-discoverable } ativada.
tip-go-to = Prima { $keys }, escreva algumas letras e prima Enter para saltar para qualquer item.
tip-backup-folder = As cópias de segurança vão para a pasta própria do Skribisto; acrescente outra noutro disco em { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = O { scratchpad-title } ({ $keys }) guarda notas privadas para cada item, nunca exportadas nem contadas.
tip-convert-to = Clique com o botão direito numa cena e escolha Converter em para mudar o que ela é sem perder o texto.
tip-versions = O painel { versions-title } ({ $keys }) repõe um estado anterior de um texto com { versions-restore-button }.
tip-fade = { $keys } esbate o texto à volta da frase que está a escrever.
tip-add-as-note = Selecione um nome no seu texto, clique com o botão direito e escolha Adicionar como nota… para o arquivar na sua bíblia da história.
tip-next-scene = Enquanto escreve, { $next } abre a cena seguinte e { $previous } a anterior.
tip-tips-off = As dicas como esta podem ser desativadas em { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Projeto ▸ Criar cópia de segurança agora faz de imediato uma cópia de segurança do seu projeto.
tip-open-beside = Clique com o botão direito num item do painel { binder } e escolha Abrir ao lado para o ler junto ao seu texto.
tip-scene-break = Prima { $scene } para marcar uma quebra de cena, ou { $major } para uma quebra principal.
tip-tabs-kept = A opção { settings-tab-limit }, em { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, define quantos separadores ficam abertos.
tip-names-italics = Ative { settings-tags-write-in-italics } numa etiqueta e os nomes das suas entradas passam a itálico enquanto os escreve.
tip-deleted-back = Uma cena eliminada definitivamente pode voltar: abra { timeline-title } ({ $keys }) e escolha { versions-recreate-button }.
tip-comment = Selecione algumas palavras e prima { $keys } para as comentar na margem.
tip-picture-external = Clique com o botão direito numa imagem e escolha Abrir noutra aplicação: o que gravar lá volta para o seu texto.
tip-unnumber = Para deixar um prólogo fora da numeração dos capítulos, clique nele com o botão direito e escolha Não numerar este capítulo.
tip-text-replacements = As { settings-page-text-replacements } expandem abreviaturas enquanto escreve; um Backspace logo a seguir anula a expansão.
tip-keymap = Qualquer atalho pode ser alterado em { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Clique com o botão direito no seu texto e escolha { name-picker-menu-row } para escolher um nome da sua bíblia da história.
tip-distribute = Clique em { goal-distribute-action } num livro ou capítulo para repartir a sua meta de palavras pelos itens que contém.
tip-typewriter = { settings-typewriter } mantém a sua linha a uma altura fixa; { settings-typewriter-position }, em { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, muda essa altura.
tip-pin-tab = Fixe um separador com { $keys }: Fechar os outros e Fechar todos passam a deixá-lo aberto.
tip-bell = Uma mensagem que desapareceu cedo demais fica guardada sob o sino na barra de estado.
tip-always-forward = { games-forward-name } desativa Backspace, Delete, Cortar e Anular enquanto escreve o rascunho; inicie-o em { games-title }.
tip-import-here = Clique com o botão direito num item do painel { binder } e escolha Importar aqui… para trazer ficheiros Word, Markdown ou de texto.
tip-suggest-names = Ative { settings-suggest-names } em { settings-title } e prima Tab para completar um nome.
tip-search-settings = { settings-search } encontra uma opção pelo nome e salta para a sua página.
tip-no-break-space = Prima { $keys } para um espaço sem quebra, que mantém duas palavras juntas na mesma linha.
tip-target = Dê uma { inspector-goal } a uma cena ou capítulo no painel { inspector } e a barra de estado mostra o seu progresso.
tip-picture-drop = Largue um ficheiro de imagem sobre o seu texto, ou cole-o, para o colocar aí.
tip-new-window = Prima { $keys } para mostrar o mesmo projeto numa segunda janela, com dois capítulos lado a lado.
tip-export-comments = As exportações para Word e LibreOffice incluem os seus comentários, a não ser que desative { settings-styles-field-comments } no estilo de exportação.
tip-other-names = Acrescente alcunhas em { note-details-aliases } numa entrada da bíblia da história e o Skribisto também as encontra nas suas cenas.
tip-highlight-caret = { settings-highlight-scope }, em { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, sombreia a frase ou o parágrafo que está a escrever.
tip-multi-select = Selecione vários itens no painel { binder } e clique com o botão direito para lhes pôr um rótulo, duplicá-los ou enviá-los para o lixo de uma vez.
tip-replace = { $keys } abre a pesquisa no projeto com { search-replace-label } pronto; { search-replace-all } anula-se num só passo.
tip-user-name = Preencha { settings-field-user-name } na página { settings-page-user } de { settings-title } para que os comentários que escreve fiquem assinados.
tip-statuses = Mude o nome, a ordem ou acrescente etapas de escrita nas definições deste projeto, na página { settings-page-statuses }.
tip-footnote = Prima { $keys } para pôr uma nota de rodapé no cursor.
tip-distraction-free-gear = No modo sem distrações, a roda dentada em baixo muda o tipo de letra, o tamanho do texto e o tema sem sair do modo.
tip-french-spacing = Escreve em francês? Ative { settings-punctuation-spacing } em { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Uma cena pode ter o seu próprio idioma de verificação ortográfica: defina { inspector-dict-language } no painel { inspector }.
tip-save-as-template = Escreva uma ficha de personagem uma vez e escolha Guardar como modelo… no menu Documento para a reutilizar.
tip-parts-only = Em { full-book }, escolha { stream-show-parts-only } ou { stream-show-down-to-chapters } para ler o seu livro como um esquema.
tip-read-as-exported = Ative { stream-read-as-exported } em { full-book } para ver o livro tal como o seu leitor o vai receber.
tip-corkboard-drop = No quadro de cortiça, largue um cartão sobre o cartão de um capítulo para o mover para dentro desse capítulo.
tip-book-stands = Projeto ▸ { status-completion-open } mostra quantas cenas estão terminadas.
tip-resource-drag = Arraste um recurso do painel { resources-title } para um item do painel { binder } para o anexar também aí.
tip-text-scale = { settings-field-text-scale }, em { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, aumenta todo o texto da aplicação.
tip-theme-duplicate = Escolha um tema em { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } e clique em { settings-themes-duplicate } para criar o seu.
tip-show-a-tip = Ajuda ▸ Mostrar uma dica mostra outra dica a qualquer momento.
tip-trash = Os itens eliminados esperam no { trash-title } ({ $keys }) até o esvaziar.
tip-panels = { $keys } mostra ou oculta os painéis do lado do painel { binder }; Ver ▸ Painéis lista todos os painéis com o respetivo atalho.
tip-import-read-only = Importar um projeto do Scrivener ou do Manuskript apenas o lê; o original fica como estava.
tip-move-tab-window = Clique com o botão direito num separador e escolha Mover para uma nova janela para o levar para outro ecrã.
tip-point-of-view = Use { pov-add } no painel { inspector } para indicar através de que olhos uma cena é contada.
tip-line-break = { $keys } começa uma nova linha dentro do mesmo parágrafo, ideal para poemas, canções e cartas.
tip-binder-move = No painel { binder }, { $up } e { $down } movem o item selecionado sem usar o rato.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Uma dica na barra de estado
