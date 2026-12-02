# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = إعداد المدخل الجديد
story-bible-modal-name-label = الاسم
story-bible-modal-name-placeholder = شخصية، مكان، أي شيء يستحق التدوين…
story-bible-modal-no-binders = لا توجد في هذا المشروع حافظة لتدوينه فيها بعد
story-bible-modal-template-label = البدء من قالب (اختياري)
story-bible-modal-template-placeholder = بلا قالب
story-bible-modal-body-label = المتن
story-bible-modal-cancel = إلغاء
story-bible-modal-create = إنشاء
story-bible-modal-create-and-open = الإنشاء والفتح
story-bible-modal-failed = تعذّر إنشاء المدخل
ctx-add-as-note = إضافة كملاحظة… (&N)
ctx-add-as-note-all-tags = كل الوسوم…
ctx-add-as-note-untagged = بلا وسم
story-bible-grid-label = مرجع القصة
story-bible-grid-untagged = لم يُوسم بعد
story-bible-grid-empty-title = لم يُدوَّن شيء هنا بعد
story-bible-grid-empty-hint = ضع على ملاحظة وسمًا للبحث عنها في النص، أو أضف واحدة من نص محدد، فتظهر هنا.
story-bible-grid-alias-count = { $count ->
    [0] لا أسماء بديلة بعد
    [zero] لا أسماء بديلة بعد
    [one] اسم بديل واحد
    [two] اسمان بديلان
    [few] { $count } أسماء بديلة
    [many] { $count } اسمًا بديلًا
   *[other] { $count } اسم بديل
}
story-bible-grid-mention-count = { $count ->
    [0] لم يظهر في أي مشهد بعد
    [zero] لم يظهر في أي مشهد بعد
    [one] يظهر في مشهد واحد في المشروع كله
    [two] يظهر في مشهدين في المشروع كله
    [few] يظهر في { $count } مشاهد في المشروع كله
    [many] يظهر في { $count } مشهدًا في المشروع كله
   *[other] يظهر في { $count } مشهد في المشروع كله
}
story-bible-books-filter-all = كل الكتب
story-bible-grid-not-searched = لم يُبحث عنه بعد: يحتاج إلى وسم مرجع القصة
note-in-prose-pov = وجهة النظر
note-in-prose-cast = الحاضرون
note-in-prose-pov-and-cast = وجهة النظر · الحاضرون
note-in-prose-no-books = لا يوجد كتاب في هذا المشروع بعد
# The page lists only scenes where the writer placed the entry in the cast or the point of
# view, never the ones the scan merely found its name in, so an empty page says so: a bare
# "nothing here" read as a search that had failed.
note-in-prose-empty-book = لم يُضَف هذا المدخل بعد إلى الحاضرين أو إلى وجهة النظر في أي مشهد من هذا الكتاب.
note-in-prose-empty-viewpoint = لم يُروَ بعد أي مشهد في هذا الكتاب من وجهة نظر هذا المدخل.
note-in-prose-scope = لا تعرض صفحة «في النص» إلا المشاهد التي أكّدتها. يبقى المشهد الذي يذكر هذا المدخل اقتراحًا حتى تضيف المدخل إلى الحاضرين فيه، من «التفاصيل» أو من لوحة الخصائص.
# A switch beside the Book bar: keep only the scenes this entry narrates.
note-in-prose-viewpoint-only = مشاهد وجهة نظره فقط
note-in-prose-viewpoint-only-tooltip = عرض المشاهد المروية من وجهة نظر هذا المدخل فقط، وإخفاء المشاهد التي يظهر فيها فحسب
story-bible-capture-toast = أُضيف «{ $name }» إلى مرجع القصة
story-bible-capture-open = فتح
story-bible-capture-undo = تراجع
story-bible-capture-where-title = أين توضع هذه الملاحظات؟
story-bible-capture-where-prompt = اختر المجلد الذي تُدوَّن فيه الملاحظات الجديدة.
story-bible-capture-where-confirm = التدوين هنا
story-bible-capture-where-needs-folder = اختر مجلدًا توضع هذه الملاحظات بداخله.
story-bible-capture-where-tag = يُسأل هذا مرة واحدة. ستوضع الملاحظات الموسومة بـ«{ $tag }» هنا من الآن فصاعدًا، ويمكنك تغيير ذلك لاحقًا في الإعدادات ▸ المشروع ▸ الوسوم.
story-bible-capture-where-untagged = يُسأل هذا مرة واحدة. ستوضع الملاحظات التي بلا وسم هنا من الآن فصاعدًا، ويمكنك تغيير ذلك لاحقًا في الإعدادات ▸ المشروع ▸ الوسوم.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = مدخل مرجع القصة
binder-row-story-bible-entry-with-label = مدخل مرجع القصة، { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = إدراج اسم…
shortcut-name-story-bible-insert-name = إدراج اسم من مرجع القصة
name-picker-title = إدراج اسم
name-picker-field = الاسم المراد إدراجه
name-picker-placeholder = اكتب جزءًا من الاسم
name-picker-alias-of = اسم آخر لـ { $entry }
name-picker-in-italics = يُكتب بخط مائل
name-picker-alias-of-in-italics = اسم آخر لـ { $entry }، يُكتب بخط مائل
name-picker-row-label = { $name }، { $detail }
name-picker-row = { $name }، { $position } من { $total }
name-picker-row-detail = { $name }، { $detail }، { $position } من { $total }
name-picker-no-match = لا يطابق هذا البحث أي اسم.
name-picker-empty = لا يحتوي مرجع القصة على أسماء بعد. حدّد اسمًا في نصك واختر إضافة كملاحظة، أو أضف مدخلًا في مرجع القصة من الحافظة.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = اقتراح: { $name }. اضغط Tab للقبول.
