# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Настройка новой записи
story-bible-modal-name-label = Название
story-bible-modal-name-placeholder = Персонаж, место — всё, что стоит учесть…
story-bible-modal-no-binders = В этом проекте пока нет подшивки, куда можно поместить запись
story-bible-modal-template-label = Начать с шаблона (необязательно)
story-bible-modal-template-placeholder = Нет шаблона
story-bible-modal-body-label = Текст
story-bible-modal-cancel = Отмена
story-bible-modal-create = Создать
story-bible-modal-create-and-open = Создать и открыть
story-bible-modal-failed = Не удалось создать запись

ctx-add-as-note = Добавить как &заметку…
ctx-add-as-note-all-tags = Все теги…
ctx-add-as-note-untagged = Без тега

story-bible-grid-label = Библия истории
story-bible-grid-untagged = Ещё без тега
story-bible-grid-empty-title = Здесь пока ничего нет
story-bible-grid-empty-hint = Пометьте заметку тегом с поиском в прозе или добавьте её из выделенного текста, и она появится здесь.
story-bible-grid-alias-count = { $count ->
    [0] Других имён пока нет
    [one] { $count } другое имя
    [few] { $count } других имени
    [many] { $count } других имён
   *[other] { $count } другого имени
}
story-bible-grid-mention-count = { $count ->
    [0] Пока нигде не встречается
    [one] Встречается в { $count } сцене во всём проекте
    [few] Встречается в { $count } сценах во всём проекте
    [many] Встречается в { $count } сценах во всём проекте
   *[other] Встречается в { $count } сцены во всём проекте
}
story-bible-books-filter-all = Все книги
story-bible-grid-not-searched = Поиск ещё не выполнялся: нужен тег библии истории

note-in-prose-pov = Точка зрения
note-in-prose-cast = Действующие лица
note-in-prose-pov-and-cast = Точка зрения · Действующие лица
note-in-prose-no-books = В этом проекте пока нет книги
# The page lists only scenes where the writer placed the entry in the cast or the point of
# view, never the ones the scan merely found its name in, so an empty page says so: a bare
# "nothing here" read as a search that had failed.
note-in-prose-empty-book = Ни в одной сцене этой книги эта запись пока не указана среди действующих лиц или как точка зрения.
note-in-prose-empty-viewpoint = Ни одна сцена этой книги пока не рассказана с точки зрения этой записи.
note-in-prose-scope = «В прозе» показывает только сцены, которые вы подтвердили. Сцена, где названа эта запись, остаётся предложением, пока вы не добавите запись в её действующие лица на странице «Подробности» или в инспекторе.
# A switch beside the Book bar: keep only the scenes this entry narrates.
note-in-prose-viewpoint-only = Только сцены с её точки зрения
note-in-prose-viewpoint-only-tooltip = Показать только сцены, рассказанные с точки зрения этой записи, и скрыть те, где она лишь появляется

story-bible-capture-toast = «{ $name }» добавлено в библию истории
story-bible-capture-open = Открыть
story-bible-capture-undo = Отменить
story-bible-capture-where-title = Куда помещать эти заметки?
story-bible-capture-where-prompt = Выберите папку, в которую будут помещаться новые заметки.
story-bible-capture-where-confirm = Поместить сюда
story-bible-capture-where-needs-folder = Выберите папку, в которую будут помещаться эти заметки.
story-bible-capture-where-tag = Спрашиваем один раз. Заметки с тегом «{ $tag }» теперь будут помещаться сюда; изменить это можно позже в разделе Настройки ▸ Проект ▸ Теги.
story-bible-capture-where-untagged = Спрашиваем один раз. Заметки без тега теперь будут помещаться сюда; изменить это можно позже в разделе Настройки ▸ Проект ▸ Теги.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Запись библии истории
binder-row-story-bible-entry-with-label = Запись библии истории, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Вставить имя…
shortcut-name-story-bible-insert-name = Вставить имя из библии истории
name-picker-title = Вставить имя
name-picker-field = Имя для вставки
name-picker-placeholder = Введите часть имени
name-picker-alias-of = Другое имя: { $entry }
name-picker-in-italics = Пишется курсивом
name-picker-alias-of-in-italics = Другое имя: { $entry }, пишется курсивом
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } из { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } из { $total }
name-picker-no-match = Ни одно имя не соответствует запросу.
name-picker-empty = В вашей библии истории пока нет имён. Выделите имя в тексте и выберите Добавить как заметку или добавьте Запись библии истории в подшивке.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Предложение: { $name }. Нажмите Tab, чтобы принять.
