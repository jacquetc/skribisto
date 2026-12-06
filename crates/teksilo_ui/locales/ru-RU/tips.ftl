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
tips-announcement = Совет: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Прочитать совет целиком
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Показать
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Следующий совет
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Скрыть этот совет

## Settings and the Help menu

settings-show-tips = Показывать совет при запуске
settings-show-tips-tip = При открытии проекта в строке состояния появляется один короткий совет и через минуту исчезает. Справка ▸ Показать совет показывает совет в любой момент, даже если эта настройка выключена.
menu-help-tip = &Показать совет
shortcut-name-help-tip = Показать совет

## The tips

tip-work-settings = Настройки, относящиеся только к этому проекту, находятся в окне «{ settings-title }», в разделе с его названием.
tip-command-palette = Нажмите { $keys } и введите часть названия команды, чтобы выполнить её без меню.
tip-autosave-off = Автосохранение выключено, пока вы его не включите: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Заметка становится записью библии истории, когда вы даёте ей тег с включённым параметром «{ settings-tags-discoverable }».
tip-go-to = Нажмите { $keys }, введите несколько букв и нажмите Enter, чтобы перейти к любому элементу.
tip-backup-folder = Резервные копии хранятся в собственной папке Skribisto; добавьте ещё одну на другом диске: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = «{ scratchpad-title }» ({ $keys }) хранит личные заметки к каждому элементу, которые никогда не экспортируются и не подсчитываются.
tip-convert-to = Щёлкните сцену правой кнопкой и выберите «Преобразовать в», чтобы изменить её тип, не теряя текста.
tip-versions = Панель «{ versions-title }» ({ $keys }) возвращает прежнее состояние текста кнопкой «{ versions-restore-button }».
tip-fade = { $keys } приглушает текст вокруг предложения, которое вы пишете.
tip-add-as-note = Выделите имя в тексте, щёлкните правой кнопкой и выберите «Добавить как заметку…», чтобы занести его в библию истории.
tip-next-scene = Во время письма { $next } открывает следующую сцену, а { $previous } предыдущую.
tip-tips-off = Такие советы можно отключить: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Проект ▸ Создать резервную копию сразу делает резервную копию вашего проекта.
tip-open-beside = Щёлкните элемент на панели «{ binder }» правой кнопкой и выберите «Открыть сбоку», чтобы читать его рядом со своим текстом.
tip-scene-break = Нажмите { $scene }, чтобы отметить разрыв сцены, или { $major } для большого разрыва.
tip-tabs-kept = Параметр «{ settings-tab-limit }» ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }) задаёт, сколько вкладок остаётся открытыми.
tip-names-italics = Включите для тега «{ settings-tags-write-in-italics }», и имена его записей будут выделяться курсивом прямо при наборе.
tip-deleted-back = Сцену, удалённую навсегда, можно вернуть: откройте «{ timeline-title }» ({ $keys }) и выберите «{ versions-recreate-button }».
tip-comment = Выделите слова и нажмите { $keys }, чтобы оставить комментарий на полях.
tip-picture-external = Щёлкните изображение правой кнопкой и выберите «Открыть в другом приложении»: всё, что вы там сохраните, вернётся в ваш текст.
tip-unnumber = Чтобы пролог не участвовал в нумерации глав, щёлкните его правой кнопкой и выберите «Не нумеровать эту главу».
tip-text-replacements = «{ settings-page-text-replacements }» раскрывает сокращения при наборе; Backspace сразу после этого отменяет замену.
tip-keymap = Любое сочетание клавиш можно изменить: { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Щёлкните правой кнопкой в тексте и выберите «{ name-picker-menu-row }», чтобы взять имя из библии истории.
tip-distribute = Нажмите «{ goal-distribute-action }» у книги или главы, чтобы разделить её цель по словам между вложенными элементами.
tip-typewriter = «{ settings-typewriter }» держит вашу строку на одной высоте; её меняет «{ settings-typewriter-position }» ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }).
tip-pin-tab = Закрепите вкладку сочетанием { $keys }: тогда «Закрыть остальные» и «Закрыть все» её не тронут.
tip-bell = Сообщение, которое исчезло слишком быстро, хранится под колокольчиком в строке состояния.
tip-always-forward = Игра «{ games-forward-name }» отключает Backspace, Delete, «Вырезать» и «Отменить», пока вы пишете черновик; запустите её на панели «{ games-title }».
tip-import-here = Щёлкните элемент на панели «{ binder }» правой кнопкой и выберите «Импортировать сюда…», чтобы добавить файлы Word, Markdown или текстовые файлы.
tip-suggest-names = Включите «{ settings-suggest-names }» в окне «{ settings-title }», затем нажимайте Tab, чтобы дописать имя.
tip-search-settings = Поле «{ settings-search }» находит параметр по названию и переходит на его страницу.
tip-no-break-space = Нажмите { $keys }, чтобы вставить неразрывный пробел, который удержит два слова на одной строке.
tip-target = Задайте сцене или главе «{ inspector-goal }» на панели «{ inspector }», и строка состояния покажет ваш прогресс.
tip-picture-drop = Перетащите файл изображения на текст или вставьте его, чтобы поместить туда.
tip-new-window = Нажмите { $keys }, чтобы открыть тот же проект во втором окне и держать две главы рядом.
tip-export-comments = Экспорт в Word и LibreOffice включает ваши комментарии, если в стиле экспорта не выключен параметр «{ settings-styles-field-comments }».
tip-other-names = Добавьте прозвища в поле «{ note-details-aliases }» записи библии истории, и Skribisto найдёт их и в ваших сценах.
tip-highlight-caret = «{ settings-highlight-scope }» ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) подсвечивает предложение или абзац, который вы пишете.
tip-multi-select = Выделите несколько элементов на панели «{ binder }» и щёлкните правой кнопкой, чтобы разом задать им метку, дублировать их или переместить в корзину.
tip-replace = { $keys } открывает поиск по проекту с готовым полем «{ search-replace-label }»; «{ search-replace-all }» отменяется за один шаг.
tip-user-name = Заполните поле «{ settings-field-user-name }» на странице «{ settings-page-user }» в окне «{ settings-title }», чтобы ваши комментарии были подписаны.
tip-statuses = Переименовывайте, переупорядочивайте и добавляйте этапы работы в настройках этого проекта, на странице «{ settings-page-statuses }».
tip-footnote = Нажмите { $keys }, чтобы вставить сноску в позиции курсора.
tip-distraction-free-gear = В режиме без отвлечений шестерёнка внизу меняет шрифт, размер текста и тему, не выводя вас из режима.
tip-french-spacing = Пишете по-французски? Включите «{ settings-punctuation-spacing }»: { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = У сцены может быть свой язык проверки орфографии: задайте «{ inspector-dict-language }» на панели «{ inspector }».
tip-save-as-template = Напишите анкету персонажа один раз, затем выберите «Сохранить как шаблон…» в меню «Документ», чтобы использовать её снова.
tip-parts-only = В режиме «{ full-book }» выберите «{ stream-show-parts-only }» или «{ stream-show-down-to-chapters }», чтобы читать книгу как план.
tip-read-as-exported = Включите «{ stream-read-as-exported }» в режиме «{ full-book }», чтобы увидеть книгу такой, какой её получит читатель.
tip-corkboard-drop = На пробковой доске перетащите карточку на карточку главы, чтобы переместить её в эту главу.
tip-book-stands = Проект ▸ { status-completion-open } показывает, сколько сцен уже готово.
tip-resource-drag = Перетащите ресурс с панели «{ resources-title }» на элемент на панели «{ binder }», чтобы прикрепить его и туда.
tip-text-scale = «{ settings-field-text-scale }» ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }) увеличивает весь текст приложения.
tip-theme-duplicate = Чтобы создать свою тему, нажмите «{ settings-themes-duplicate }» у готовой: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }.
tip-show-a-tip = Справка ▸ Показать совет в любой момент показывает ещё один совет.
tip-trash = Удалённые элементы ждут на панели «{ trash-title }» ({ $keys }), пока вы её не очистите.
tip-panels = { $keys } показывает или скрывает панели со стороны панели «{ binder }»; Вид ▸ Панели перечисляет все панели с их сочетаниями клавиш.
tip-import-read-only = Импорт проекта Scrivener или Manuskript только читает его; оригинал остаётся прежним.
tip-move-tab-window = Щёлкните вкладку правой кнопкой и выберите «Переместить в новое окно», чтобы перенести её на другой экран.
tip-point-of-view = Кнопка «{ pov-add }» на панели «{ inspector }» указывает, чьими глазами рассказана сцена.
tip-line-break = { $keys } начинает новую строку внутри того же абзаца, что удобно для стихов, песен и писем.
tip-binder-move = На панели «{ binder }» { $up } и { $down } перемещают выбранный элемент без мыши.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Совет в строке состояния
