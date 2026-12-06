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
tips-announcement = Порада: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Прочитати пораду повністю
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Показати
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Наступна порада
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Сховати цю пораду

## Settings and the Help menu

settings-show-tips = Показувати пораду під час запуску
settings-show-tips-tip = Коли відкривається проєкт, у рядку стану з’являється одна коротка порада і зникає за хвилину. Довідка ▸ Показати пораду показує пораду будь-коли, навіть коли цей параметр вимкнено.
menu-help-tip = Показати &пораду
shortcut-name-help-tip = Показати пораду

## The tips

tip-work-settings = Налаштування, що стосуються лише цього проєкту, є у вікні «{ settings-title }», у розділі з його назвою.
tip-command-palette = Натисніть { $keys } і введіть частину назви команди, щоб виконати її без меню.
tip-autosave-off = Автозбереження вимкнене, доки ви його не ввімкнете: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Нотатка стає записом довідника історії, коли ви додаєте їй мітку з увімкненим параметром «{ settings-tags-discoverable }».
tip-go-to = Натисніть { $keys }, введіть кілька літер і натисніть Enter, щоб перейти до будь-якого елемента.
tip-backup-folder = Резервні копії зберігаються у власній теці Skribisto; додайте ще одну на іншому диску: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = «{ scratchpad-title }» ({ $keys }) зберігає особисті нотатки до кожного елемента, які ніколи не експортуються й не рахуються.
tip-convert-to = Клацніть сцену правою кнопкою і виберіть «Перетворити на», щоб змінити її тип, не втративши тексту.
tip-versions = Панель «{ versions-title }» ({ $keys }) повертає давніший стан тексту кнопкою «{ versions-restore-button }».
tip-fade = { $keys } приглушує текст навколо речення, яке ви пишете.
tip-add-as-note = Виділіть ім’я в тексті, клацніть правою кнопкою і виберіть «Додати як нотатку…», щоб занести його до довідника історії.
tip-next-scene = Під час письма { $next } відкриває наступну сцену, а { $previous } попередню.
tip-tips-off = Такі поради можна вимкнути: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Проєкт ▸ Створити резервну копію одразу робить резервну копію вашого проєкту.
tip-open-beside = Клацніть елемент на панелі «{ binder }» правою кнопкою і виберіть «Відкрити збоку», щоб читати його поруч зі своїм текстом.
tip-scene-break = Натисніть { $scene }, щоб позначити розрив сцени, або { $major } для головного розриву.
tip-tabs-kept = Параметр «{ settings-tab-limit }» ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }) визначає, скільки вкладок лишається відкритими.
tip-names-italics = Увімкніть для мітки «{ settings-tags-write-in-italics }», і імена її записів ставатимуть курсивом просто під час набору.
tip-deleted-back = Сцену, видалену назавжди, можна повернути: відкрийте «{ timeline-title }» ({ $keys }) і виберіть «{ versions-recreate-button }».
tip-comment = Виділіть слова і натисніть { $keys }, щоб залишити коментар на полях.
tip-picture-external = Клацніть зображення правою кнопкою і виберіть «Відкрити в іншій програмі»: усе, що ви там збережете, повернеться у ваш текст.
tip-unnumber = Щоб пролог не враховувався в нумерації розділів, клацніть його правою кнопкою і виберіть «Не нумерувати цей розділ».
tip-text-replacements = «{ settings-page-text-replacements }» розгортає скорочення під час набору; Backspace одразу після цього скасовує заміну.
tip-keymap = Будь-яке клавіатурне скорочення можна змінити: { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Клацніть правою кнопкою в тексті й виберіть «{ name-picker-menu-row }», щоб узяти ім’я з довідника історії.
tip-distribute = Натисніть «{ goal-distribute-action }» біля книги чи розділу, щоб поділити ціль за кількістю слів між елементами всередині.
tip-typewriter = «{ settings-typewriter }» тримає ваш рядок на одній висоті; «{ settings-typewriter-position }» ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) її змінює.
tip-pin-tab = Закріпіть вкладку скороченням { $keys }: тоді «Закрити інші» й «Закрити всі» її не зачеплять.
tip-bell = Повідомлення, що зникло надто швидко, зберігається під дзвіночком у рядку стану.
tip-always-forward = Гра «{ games-forward-name }» вимикає Backspace, Delete, «Вирізати» й «Скасувати», поки ви пишете чернетку; запустіть її на панелі «{ games-title }».
tip-import-here = Клацніть елемент на панелі «{ binder }» правою кнопкою і виберіть «Імпортувати сюди…», щоб додати файли Word, Markdown або текстові файли.
tip-suggest-names = Увімкніть «{ settings-suggest-names }» у вікні «{ settings-title }», а потім натискайте Tab, щоб дописати ім’я.
tip-search-settings = Поле «{ settings-search }» знаходить параметр за назвою й переходить на його сторінку.
tip-no-break-space = Натисніть { $keys }, щоб вставити нерозривний пробіл, який тримає два слова в одному рядку.
tip-target = Задайте сцені чи розділу «{ inspector-goal }» на панелі «{ inspector }», і рядок стану показуватиме ваш поступ.
tip-picture-drop = Перетягніть файл зображення на текст або вставте його, щоб розмістити там.
tip-new-window = Натисніть { $keys }, щоб показати той самий проєкт у другому вікні й тримати два розділи поруч.
tip-export-comments = Експорт у Word і LibreOffice містить ваші коментарі, якщо в стилі експорту не вимкнено параметр «{ settings-styles-field-comments }».
tip-other-names = Додайте прізвиська в поле «{ note-details-aliases }» запису довідника історії, і Skribisto знайде їх і у ваших сценах.
tip-highlight-caret = «{ settings-highlight-scope }» ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) виділяє речення чи абзац, який ви пишете.
tip-multi-select = Виділіть кілька елементів на панелі «{ binder }» і клацніть правою кнопкою, щоб разом задати їм позначку, дублювати їх або перемістити в кошик.
tip-replace = { $keys } відкриває пошук у проєкті з готовим полем «{ search-replace-label }»; «{ search-replace-all }» скасовується одним кроком.
tip-user-name = Заповніть поле «{ settings-field-user-name }» на сторінці «{ settings-page-user }» у вікні «{ settings-title }», щоб ваші коментарі були підписані.
tip-statuses = Перейменовуйте, впорядковуйте й додавайте етапи роботи в налаштуваннях цього проєкту, на сторінці «{ settings-page-statuses }».
tip-footnote = Натисніть { $keys }, щоб вставити виноску в місці курсора.
tip-distraction-free-gear = У режимі без відволікань шестерня внизу змінює шрифт, розмір тексту й тему, і з режиму виходити не треба.
tip-french-spacing = Пишете французькою? Увімкніть «{ settings-punctuation-spacing }»: { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Сцена може мати власну мову перевірки правопису: задайте «{ inspector-dict-language }» на панелі «{ inspector }».
tip-save-as-template = Напишіть анкету персонажа один раз, потім виберіть «Зберегти як шаблон…» у меню «Документ», щоб використовувати її знову.
tip-parts-only = У режимі «{ full-book }» виберіть «{ stream-show-parts-only }» або «{ stream-show-down-to-chapters }», щоб читати книгу як план.
tip-read-as-exported = Увімкніть «{ stream-read-as-exported }» у режимі «{ full-book }», щоб побачити книгу такою, якою її отримає читач.
tip-corkboard-drop = На корковій дошці перетягніть картку на картку розділу, щоб перемістити її в цей розділ.
tip-book-stands = Проєкт ▸ { status-completion-open } показує, скільки сцен уже готово.
tip-resource-drag = Перетягніть ресурс із панелі «{ resources-title }» на елемент на панелі «{ binder }», щоб прикріпити його й там.
tip-text-scale = «{ settings-field-text-scale }» ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }) збільшує весь текст програми.
tip-theme-duplicate = Щоб створити власну тему, натисніть «{ settings-themes-duplicate }» біля наявної: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }.
tip-show-a-tip = Довідка ▸ Показати пораду будь-коли показує ще одну пораду.
tip-trash = Видалені елементи чекають на панелі «{ trash-title }» ({ $keys }), доки ви її не очистите.
tip-panels = { $keys } показує або ховає панелі з боку панелі «{ binder }»; Вигляд ▸ Панелі перелічує всі панелі з їхніми скороченнями.
tip-import-read-only = Імпорт проєкту Scrivener чи Manuskript лише читає його; оригінал лишається незмінним.
tip-move-tab-window = Клацніть вкладку правою кнопкою і виберіть «Перемістити в нове вікно», щоб перенести її на інший екран.
tip-point-of-view = Кнопка «{ pov-add }» на панелі «{ inspector }» вказує, чиїми очима розказано сцену.
tip-line-break = { $keys } починає новий рядок у тому самому абзаці, що зручно для віршів, пісень і листів.
tip-binder-move = На панелі «{ binder }» { $up } і { $down } переміщують вибраний елемент без миші.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Порада в рядку стану
