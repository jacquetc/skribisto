# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Налаштування нового запису
story-bible-modal-name-label = Назва
story-bible-modal-name-placeholder = Персонаж, місце, будь-що, що варто занотувати…
story-bible-modal-no-binders = У цьому проєкті ще немає підшивки, куди можна його помістити
story-bible-modal-template-label = Почати з шаблону (необов’язково)
story-bible-modal-template-placeholder = Без шаблону
story-bible-modal-body-label = Текст запису
story-bible-modal-cancel = Скасувати
story-bible-modal-create = Створити
story-bible-modal-create-and-open = Створити й відкрити
story-bible-modal-failed = Не вдалося створити запис
ctx-add-as-note = Додати як &нотатку…
ctx-add-as-note-all-tags = Усі мітки…
ctx-add-as-note-untagged = Без мітки
story-bible-grid-label = Довідник історії
story-bible-grid-untagged = Ще без мітки
story-bible-grid-empty-title = Тут поки що нічого не занотовано
story-bible-grid-empty-hint = Позначте нотатку міткою пошуку в прозі або додайте її з виділеного тексту, і вона з’явиться тут.
story-bible-grid-alias-count = { $count ->
    [0] Інших імен ще немає
    [one] { $count } інше ім’я
    [few] { $count } інші імені
    [many] { $count } інших імен
   *[other] { $count } іншого імені
}
story-bible-grid-mention-count = { $count ->
    [0] Ще ніде не трапляється
    [one] Трапляється в { $count } сцені в усьому проєкті
    [few] Трапляється в { $count } сценах в усьому проєкті
    [many] Трапляється в { $count } сценах в усьому проєкті
   *[other] Трапляється в { $count } сцени в усьому проєкті
}
story-bible-books-filter-all = Усі книги
story-bible-grid-not-searched = Ще не шукалося: потрібна мітка довідника історії
note-in-prose-pov = Точка зору
note-in-prose-cast = Дійові особи
note-in-prose-pov-and-cast = Точка зору · Дійові особи
note-in-prose-no-books = У цьому проєкті ще немає книги
# The page lists only scenes where the writer placed the entry in the cast or the point of
# view, never the ones the scan merely found its name in, so an empty page says so: a bare
# "nothing here" read as a search that had failed.
note-in-prose-empty-book = У жодній сцені цієї книги цей запис ще не вказано серед дійових осіб чи як точку зору.
note-in-prose-empty-viewpoint = Жодну сцену цієї книги ще не розказано з точки зору цього запису.
note-in-prose-scope = «У прозі» показує лише сцени, які ви підтвердили. Сцена, де названо цей запис, лишається пропозицією, доки ви не додасте запис до її дійових осіб на сторінці «Подробиці» або в інспекторі.
# A switch beside the Book bar: keep only the scenes this entry narrates.
note-in-prose-viewpoint-only = Лише сцени з його точки зору
note-in-prose-viewpoint-only-tooltip = Показати лише сцени, розказані з точки зору цього запису, і сховати ті, де він лише з’являється
story-bible-capture-toast = «{ $name }» додано до довідника історії
story-bible-capture-open = Відкрити
story-bible-capture-undo = Скасувати
story-bible-capture-where-title = Куди помістити ці нотатки?
story-bible-capture-where-prompt = Виберіть теку, у яку потраплятимуть нові нотатки.
story-bible-capture-where-confirm = Помістити сюди
story-bible-capture-where-needs-folder = Виберіть теку, у яку помістити ці нотатки.
story-bible-capture-where-tag = Запитується лише раз. Відтепер нотатки з міткою «{ $tag }» потраплятимуть сюди; змінити це можна пізніше в «Налаштування ▸ Проєкт ▸ Мітки».
story-bible-capture-where-untagged = Запитується лише раз. Відтепер нотатки без мітки потраплятимуть сюди; змінити це можна пізніше в «Налаштування ▸ Проєкт ▸ Мітки».

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Запис довідника історії
binder-row-story-bible-entry-with-label = Запис довідника історії, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Вставити ім’я…
shortcut-name-story-bible-insert-name = Вставити ім’я з довідника історії
name-picker-title = Вставити ім’я
name-picker-field = Ім’я для вставлення
name-picker-placeholder = Введіть частину імені
name-picker-alias-of = Інше ім’я: { $entry }
name-picker-in-italics = Пишеться курсивом
name-picker-alias-of-in-italics = Інше ім’я: { $entry }, пишеться курсивом
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } з { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } з { $total }
name-picker-no-match = Жодне ім’я не відповідає цьому пошуку.
name-picker-empty = У вашому довіднику історії ще немає імен. Виділіть ім’я в тексті й виберіть Додати як нотатку або додайте Запис довідника історії в підшивці.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Пропозиція: { $name }. Натисніть Tab, щоб прийняти.
