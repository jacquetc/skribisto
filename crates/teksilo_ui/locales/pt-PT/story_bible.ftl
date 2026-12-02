# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Configurar a nova entrada
story-bible-modal-name-label = Nome
story-bible-modal-name-placeholder = Uma personagem, um lugar, qualquer coisa que mereça ser arquivada…
story-bible-modal-no-binders = Este projeto ainda não tem arquivadores onde a arquivar
story-bible-modal-template-label = Iniciar a partir de um modelo (opcional)
story-bible-modal-template-placeholder = Sem modelo
story-bible-modal-body-label = Corpo
story-bible-modal-cancel = Cancelar
story-bible-modal-create = Criar
story-bible-modal-create-and-open = Criar e abrir
story-bible-modal-failed = Não foi possível criar a entrada

ctx-add-as-note = &Adicionar como nota…
ctx-add-as-note-all-tags = Todas as etiquetas…
ctx-add-as-note-untagged = Sem etiqueta

story-bible-grid-label = Bíblia da história
story-bible-grid-untagged = Ainda não etiquetado
story-bible-grid-empty-title = Ainda não há nada arquivado aqui
story-bible-grid-empty-hint = Etiquete uma nota para a procurar na prosa, ou adicione uma a partir de uma seleção, e ela aparece aqui.
story-bible-grid-alias-count = { $count ->
    [0] Ainda sem outros nomes
    [one] { $count } outro nome
   *[other] { $count } outros nomes
}
story-bible-grid-mention-count = { $count ->
    [0] Ainda sem aparições
    [one] Aparece em { $count } cena em todo o projeto
   *[other] Aparece em { $count } cenas em todo o projeto
}
story-bible-books-filter-all = Todos os livros
story-bible-grid-not-searched = Ainda não procurado: precisa de uma etiqueta da bíblia da história

note-in-prose-pov = Ponto de vista
note-in-prose-cast = Elenco
note-in-prose-pov-and-cast = Ponto de vista · Elenco
note-in-prose-no-books = Este projeto ainda não tem nenhum livro
note-in-prose-empty-book = Nenhuma cena deste livro tem ainda esta entrada no seu elenco ou no seu ponto de vista.
note-in-prose-empty-viewpoint = Nenhuma cena deste livro é ainda narrada do ponto de vista desta entrada.
note-in-prose-scope = A página Em prosa mostra apenas as cenas que confirmou. Uma cena que nomeia esta entrada continua a ser uma sugestão até adicionar a entrada ao seu elenco, em Detalhes ou no Inspetor.
note-in-prose-viewpoint-only = Apenas cenas do seu ponto de vista
note-in-prose-viewpoint-only-tooltip = Mostrar apenas as cenas narradas do ponto de vista desta entrada e ocultar aquelas em que só aparece

story-bible-capture-toast = «{ $name }» adicionado à bíblia da história
story-bible-capture-open = Abrir
story-bible-capture-undo = Anular
story-bible-capture-where-title = Para onde vão estas notas?
story-bible-capture-where-prompt = Escolha a pasta onde as notas novas devem ser arquivadas.
story-bible-capture-where-confirm = Arquivar aqui
story-bible-capture-where-needs-folder = Escolha uma pasta onde colocar estas notas.
story-bible-capture-where-tag = Perguntado uma só vez. As notas com a etiqueta «{ $tag }» passam a ir para aqui, e pode alterar isto mais tarde em Definições, Projeto, Etiquetas.
story-bible-capture-where-untagged = Perguntado uma só vez. As notas sem etiqueta passam a ir para aqui, e pode alterar isto mais tarde em Definições, Projeto, Etiquetas.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Entrada da bíblia da história
binder-row-story-bible-entry-with-label = Entrada da bíblia da história, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Inserir um nome…
shortcut-name-story-bible-insert-name = Inserir um nome da bíblia da história
name-picker-title = Inserir um nome
name-picker-field = Nome a inserir
name-picker-placeholder = Escreva parte de um nome
name-picker-alias-of = Outro nome de { $entry }
name-picker-in-italics = Escrito em itálico
name-picker-alias-of-in-italics = Outro nome de { $entry }, escrito em itálico
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } de { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } de { $total }
name-picker-no-match = Nenhum nome corresponde a essa pesquisa.
name-picker-empty = A sua bíblia da história ainda não tem nomes. Selecione um nome no seu texto e escolha Adicionar como nota, ou adicione uma Entrada da bíblia da história no arquivador.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Sugestão: { $name }. Prima Tab para aceitar.
