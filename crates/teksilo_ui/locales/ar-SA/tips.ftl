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
tips-announcement = نصيحة: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = قراءة هذه النصيحة كاملة
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = أرني
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = النصيحة التالية
# Tooltip and accessible name of the button that removes the tip.
tips-hide = إخفاء هذه النصيحة

## Settings and the Help menu

settings-show-tips = إظهار نصيحة عند البدء
settings-show-tips-tip = تظهر نصيحة قصيرة في شريط الحالة عند فتح مشروع، وتختفي بعد دقيقة. يعرض «مساعدة ▸ عرض نصيحة» نصيحة في أي وقت، حتى مع إيقاف هذا الخيار.
menu-help-tip = عرض نصيحة (&I)
shortcut-name-help-tip = عرض نصيحة

## The tips

tip-work-settings = الإعدادات الخاصة بهذا المشروع وحده موجودة في { settings-title }، في القسم الذي يحمل عنوانه.
tip-command-palette = اضغط { $keys } واكتب جزءًا من اسم أمر لتنفيذه دون المرور بالقوائم.
tip-autosave-off = الحفظ التلقائي متوقف حتى تشغّله في { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = تصبح الملاحظة مدخلًا في مرجع القصة عندما تعطيها وسمًا مفعّلًا فيه خيار «{ settings-tags-discoverable }».
tip-go-to = اضغط { $keys } واكتب بضعة أحرف ثم اضغط Enter للانتقال إلى أي عنصر.
tip-backup-folder = تُحفظ النسخ الاحتياطية في مجلد Skribisto الخاص؛ أضف مجلدًا على قرص آخر في { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = تحتفظ لوحة «{ scratchpad-title }» ({ $keys }) بملاحظات خاصة لكل عنصر، لا تُصدَّر ولا تُحتسب أبدًا.
tip-convert-to = انقر بزر الفأرة الأيمن على مشهد واختر «تحويل إلى» لتغيير نوعه دون أن تفقد نصه.
tip-versions = تعيد لوحة { versions-title } ({ $keys }) حالة أقدم من النص بزر «{ versions-restore-button }».
tip-fade = يخفّف { $keys } وضوح النص حول الجملة التي تكتبها.
tip-add-as-note = حدّد اسمًا في نصك، وانقر بزر الفأرة الأيمن واختر «إضافة كملاحظة…» لحفظه في مرجع القصة.
tip-next-scene = أثناء الكتابة، يفتح { $next } المشهد التالي و{ $previous } المشهد السابق.
tip-tips-off = يمكن إيقاف النصائح مثل هذه في { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = يُنشئ «المشروع ▸ نسخ احتياطي الآن» نسخة احتياطية من مشروعك فورًا.
tip-open-beside = انقر بزر الفأرة الأيمن على عنصر في { binder } واختر «فتح في الجانب» لقراءته بجانب نصك.
tip-scene-break = اضغط { $scene } لوضع فاصل مشهد، أو { $major } لفاصل مشهد رئيسي.
tip-tabs-kept = يحدد خيار «{ settings-tab-limit }» في { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } عدد علامات التبويب التي تبقى مفتوحة.
tip-names-italics = فعّل «{ settings-tags-write-in-italics }» لوسم ما، فتظهر أسماء مدخلاته بخط مائل وأنت تكتبها.
tip-deleted-back = يمكن استعادة مشهد حُذف نهائيًا: افتح «{ timeline-title }» ({ $keys }) واختر «{ versions-recreate-button }».
tip-comment = حدّد كلمات واضغط { $keys } لإضافة تعليق في الهامش.
tip-picture-external = انقر بزر الفأرة الأيمن على صورة واختر «فتح في تطبيق آخر»: ما تحفظه هناك يعود إلى نصك.
tip-unnumber = لاستثناء تمهيد من ترقيم الفصول، انقر عليه بزر الفأرة الأيمن واختر «عدم ترقيم هذا الفصل».
tip-text-replacements = يوسّع «{ settings-page-text-replacements }» الاختصارات أثناء الكتابة؛ والضغط على Backspace بعدها مباشرة يلغي ذلك.
tip-keymap = يمكن تغيير كل اختصار في { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = انقر بزر الفأرة الأيمن في نصك واختر «{ name-picker-menu-row }» لاختيار اسم من مرجع القصة.
tip-distribute = انقر «{ goal-distribute-action }» على كتاب أو فصل لتوزيع هدف كلماته على العناصر التي يحتويها.
tip-typewriter = يُبقي «{ settings-typewriter }» سطرك على ارتفاع واحد؛ ويغيّره «{ settings-typewriter-position }» في { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }.
tip-pin-tab = اضغط { $keys } لتثبيت علامة تبويب: فيتركها «إغلاق الأخرى» و«إغلاق الكل» مفتوحة.
tip-bell = الرسالة التي اختفت بسرعة تبقى محفوظة تحت الجرس في شريط الحالة.
tip-always-forward = تعطّل لعبة «{ games-forward-name }» مفاتيح Backspace وDelete والقص والتراجع أثناء كتابة المسودة؛ ابدأها من «{ games-title }».
tip-import-here = انقر بزر الفأرة الأيمن على عنصر في { binder } واختر «استيراد هنا…» لجلب ملفات Word أو Markdown أو ملفات نصية.
tip-suggest-names = فعّل «{ settings-suggest-names }» في { settings-title }، ثم اضغط Tab لإكمال الاسم.
tip-search-settings = يجد «{ settings-search }» الخيار باسمه وينتقل إلى صفحته.
tip-no-break-space = اضغط { $keys } لإدراج مسافة غير منقسمة تُبقي كلمتين معًا على السطر نفسه.
tip-target = حدّد لمشهد أو فصل «{ inspector-goal }» في لوحة { inspector }، فيعرض شريط الحالة تقدمك.
tip-picture-drop = أفلت ملف صورة على نصك، أو الصق صورة، لوضعها هناك.
tip-new-window = اضغط { $keys } لعرض المشروع نفسه في نافذة ثانية، لترى فصلين جنبًا إلى جنب.
tip-export-comments = تتضمن عمليات التصدير إلى Word وLibreOffice تعليقاتك ما لم توقف «{ settings-styles-field-comments }» في نمط التصدير.
tip-other-names = أضف ألقابًا في «{ note-details-aliases }» على مدخل مرجع القصة، وسيجدها Skribisto في مشاهدك أيضًا.
tip-highlight-caret = يظلّل «{ settings-highlight-scope }» في { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } الجملة أو الفقرة التي تكتبها.
tip-multi-select = حدّد عدة عناصر في { binder }، ثم انقر بزر الفأرة الأيمن لتعيين تسميتها أو تكرارها أو نقلها إلى سلة المهملات معًا.
tip-replace = يفتح { $keys } البحث في المشروع مع حقل «{ search-replace-label }» جاهزًا؛ و«{ search-replace-all }» خطوة واحدة يمكن التراجع عنها.
tip-user-name = املأ «{ settings-field-user-name }» في صفحة { settings-page-user } من { settings-title } لتُوقَّع التعليقات التي تكتبها.
tip-statuses = أعد تسمية مراحل كتابتك أو رتّبها أو أضف غيرها في إعدادات هذا المشروع، في صفحة { settings-page-statuses }.
tip-footnote = اضغط { $keys } لإدراج حاشية سفلية عند المؤشر.
tip-distraction-free-gear = في وضع بلا تشتيت، يغيّر الترس في الأسفل الخط وحجم النص والسمة دون الخروج منه.
tip-french-spacing = تكتب بالفرنسية؟ فعّل «{ settings-punctuation-spacing }» في { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = يمكن أن تكون للمشهد لغة تدقيق إملائي خاصة به: حدّد «{ inspector-dict-language }» في لوحة { inspector }.
tip-save-as-template = اكتب ملف شخصية مرة واحدة، ثم اختر «حفظ كقالب…» من قائمة «المستند» لإعادة استخدامه.
tip-parts-only = في «{ full-book }»، اختر «{ stream-show-parts-only }» أو «{ stream-show-down-to-chapters }» لقراءة كتابك كمخطط.
tip-read-as-exported = فعّل «{ stream-read-as-exported }» في «{ full-book }» لترى الكتاب كما سيصل إلى قارئك.
tip-corkboard-drop = في لوحة البطاقات، أفلت بطاقة على بطاقة فصل لنقلها داخل ذلك الفصل.
tip-book-stands = يُظهر «المشروع ▸ { status-completion-open }» عدد المشاهد المكتملة.
tip-resource-drag = اسحب موردًا من لوحة { resources-title } إلى عنصر في { binder } لإرفاقه به أيضًا.
tip-text-scale = يكبّر «{ settings-field-text-scale }» في { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } كل نصوص التطبيق.
tip-theme-duplicate = استخدم «{ settings-themes-duplicate }» على سمة في { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } لتصنع سمتك الخاصة.
tip-show-a-tip = يعرض «مساعدة ▸ عرض نصيحة» نصيحة أخرى في أي وقت.
tip-trash = تنتظر العناصر المحذوفة في { trash-title } ({ $keys }) حتى تفرغها.
tip-panels = يُظهر { $keys } اللوحات في جهة { binder } أو يخفيها؛ وتسرد «عرض ▸ اللوحات» كل لوحة مع اختصارها.
tip-import-read-only = استيراد مشروع Scrivener أو Manuskript يقرؤه فقط؛ ويبقى الأصل كما كان.
tip-move-tab-window = انقر بزر الفأرة الأيمن على علامة تبويب واختر «نقل إلى نافذة جديدة» لوضعها على شاشة أخرى.
tip-point-of-view = استخدم «{ pov-add }» في لوحة { inspector } لتحدد بعيني من يُروى المشهد.
tip-line-break = يبدأ { $keys } سطرًا جديدًا داخل الفقرة نفسها، وهذا يناسب القصائد والأغاني والرسائل.
tip-binder-move = في { binder }، ينقل { $up } و{ $down } العنصر المحدد دون الفأرة.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = نصيحة في شريط الحالة
