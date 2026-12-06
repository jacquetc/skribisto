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
tips-announcement = טיפ: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = קריאת הטיפ במלואו
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = הראו לי
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = הטיפ הבא
# Tooltip and accessible name of the button that removes the tip.
tips-hide = הסתרת הטיפ

## Settings and the Help menu

settings-show-tips = הצגת טיפ בהפעלה
settings-show-tips-tip = טיפ קצר מופיע בשורת המצב כשפרויקט נפתח, ונעלם אחרי דקה. הפקודה "עזרה ▸ הצגת טיפ" מציגה טיפ בכל עת, גם כשהאפשרות כבויה.
menu-help-tip = הצגת טיפ (&I)
shortcut-name-help-tip = הצגת טיפ

## The tips

tip-work-settings = ההגדרות של הפרויקט הזה בלבד נמצאות ב{ settings-title }, במקטע שנושא את שמו.
tip-command-palette = לחצו על { $keys } והקלידו חלק משם של פקודה כדי להפעיל אותה בלי התפריטים.
tip-autosave-off = השמירה האוטומטית כבויה עד שתפעילו אותה ב{ settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = פתק הופך לרשומה בתיק הסיפור כשנותנים לו תג שהאפשרות "{ settings-tags-discoverable }" מופעלת בו.
tip-go-to = לחצו על { $keys }, הקלידו כמה אותיות ולחצו על Enter כדי לקפוץ לכל פריט.
tip-backup-folder = הגיבויים נשמרים בתיקייה של Skribisto עצמה; אפשר להוסיף תיקייה בדיסק אחר ב{ settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = החלונית { scratchpad-title } ({ $keys }) שומרת הערות פרטיות לכל פריט, שלעולם לא מיוצאות ולא נספרות.
tip-convert-to = לחצו לחיצה ימנית על סצנה ובחרו "המרה אל" כדי לשנות את סוגה בלי לאבד את הטקסט שלה.
tip-versions = החלונית { versions-title } ({ $keys }) מחזירה מצב קודם של טקסט בעזרת "{ versions-restore-button }".
tip-fade = הקיצור { $keys } מעמעם את הטקסט שסביב המשפט שאתם כותבים.
tip-add-as-note = סמנו שם בטקסט, לחצו לחיצה ימנית ובחרו "הוספה כפתק…" כדי לתייק אותו בתיק הסיפור.
tip-next-scene = בזמן הכתיבה, { $next } פותח את הסצנה הבאה ו־{ $previous } את הקודמת.
tip-tips-off = אפשר לכבות טיפים כמו זה ב{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = הפקודה "פרויקט ▸ גיבוי עכשיו" יוצרת מיד גיבוי של הפרויקט שלכם.
tip-open-beside = לחצו לחיצה ימנית על פריט ב{ binder } ובחרו "פתיחה בצד" כדי לקרוא אותו לצד הטקסט שלכם.
tip-scene-break = לחצו על { $scene } כדי לסמן מעבר סצנה, או על { $major } למעבר סצנה ראשי.
tip-tabs-kept = האפשרות "{ settings-tab-limit }", ב{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, קובעת כמה לשוניות נשארות פתוחות.
tip-names-italics = הפעילו את "{ settings-tags-write-in-italics }" בתג, ושמות הרשומות שלו יופיעו בנטוי בזמן שאתם מקלידים אותם.
tip-deleted-back = סצנה שנמחקה לצמיתות יכולה לחזור: פתחו את "{ timeline-title }" ({ $keys }) ובחרו "{ versions-recreate-button }".
tip-comment = סמנו מילים ולחצו על { $keys } כדי להוסיף הערה בשוליים.
tip-picture-external = לחצו לחיצה ימנית על תמונה ובחרו "פתיחה באפליקציה אחרת": מה שתשמרו שם יחזור לטקסט שלכם.
tip-unnumber = כדי להוציא פרולוג ממספור הפרקים, לחצו עליו לחיצה ימנית ובחרו "ביטול המספור של הפרק הזה".
tip-text-replacements = בזמן ההקלדה, "{ settings-page-text-replacements }" מרחיבות קיצורים; Backspace מיד אחר כך מבטל את ההרחבה.
tip-keymap = אפשר לשנות כל קיצור ב{ settings-title } ▸ { settings-page-keymap }.
tip-insert-name = לחצו לחיצה ימנית בטקסט ובחרו "{ name-picker-menu-row }" כדי לבחור שם מתיק הסיפור.
tip-distribute = לחצו על "{ goal-distribute-action }" בספר או בפרק כדי לחלק את יעד המילים שלו בין הפריטים שבתוכו.
tip-typewriter = האפשרות "{ settings-typewriter }" שומרת את השורה שלכם בגובה קבוע; "{ settings-typewriter-position }", ב{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, משנה אותו.
tip-pin-tab = הצמידו לשונית בעזרת { $keys }: "סגירת האחרות" ו"סגירת הכול" ישאירו אותה פתוחה.
tip-bell = הודעה שנעלמה מהר מדי נשמרת מתחת לפעמון בשורת המצב.
tip-always-forward = המשחק "{ games-forward-name }" משבית את Backspace, ‏Delete, הגזירה וביטול הפעולה בזמן כתיבת הטיוטה; אפשר להתחיל אותו מ"{ games-title }".
tip-import-here = לחצו לחיצה ימנית על פריט ב{ binder } ובחרו "ייבוא לכאן…" כדי להביא קובצי Word, ‏Markdown או טקסט.
tip-suggest-names = הפעילו את "{ settings-suggest-names }" ב{ settings-title }, ואז לחצו על Tab כדי להשלים שם.
tip-search-settings = השדה "{ settings-search }" מוצא אפשרות לפי השם שלה וקופץ לדף שלה.
tip-no-break-space = לחצו על { $keys } לרווח בלתי נשבר, ששומר שתי מילים יחד באותה שורה.
tip-target = תנו לסצנה או לפרק "{ inspector-goal }" בחלונית { inspector }, ושורת המצב תציג את ההתקדמות שלכם.
tip-picture-drop = גררו קובץ תמונה אל הטקסט, או הדביקו תמונה, כדי למקם אותה שם.
tip-new-window = לחצו על { $keys } כדי להציג את אותו פרויקט בחלון שני, לשני פרקים זה לצד זה.
tip-export-comments = ייצוא ל־Word ול־LibreOffice כולל את ההערות שלכם, אלא אם תכבו את "{ settings-styles-field-comments }" בסגנון הייצוא.
tip-other-names = הוסיפו כינויים תחת "{ note-details-aliases }" ברשומה של תיק הסיפור, ו־Skribisto ימצא אותם גם בסצנות שלכם.
tip-highlight-caret = האפשרות "{ settings-highlight-scope }", ב{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, מצללת את המשפט או הפסקה שאתם כותבים.
tip-multi-select = בחרו כמה פריטים ב{ binder }, ואז לחצו לחיצה ימנית כדי להגדיר להם תווית, לשכפל אותם או להעביר אותם לאשפה יחד.
tip-replace = הקיצור { $keys } פותח את החיפוש בפרויקט עם "{ search-replace-label }" מוכן; "{ search-replace-all }" הוא צעד אחד שאפשר לבטל.
tip-user-name = מלאו את "{ settings-field-user-name }" בדף { settings-page-user } ב{ settings-title } כדי שההערות שאתם כותבים ייחתמו בשמכם.
tip-statuses = אפשר לשנות את השמות של שלבי הכתיבה, לסדר אותם מחדש או להוסיף חדשים בהגדרות של הפרויקט הזה, בדף { settings-page-statuses }.
tip-footnote = לחצו על { $keys } כדי להוסיף הערת שוליים במיקום הסמן.
tip-distraction-free-gear = במצב ללא הסחות דעת, גלגל השיניים שבתחתית משנה את הגופן, גודל הטקסט וערכת הנושא בלי לצאת מהמצב.
tip-french-spacing = כותבים בצרפתית? הפעילו את "{ settings-punctuation-spacing }" ב{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = לסצנה יכולה להיות שפת בדיקת איות משלה: הגדירו "{ inspector-dict-language }" בחלונית { inspector }.
tip-save-as-template = כתבו דף דמות פעם אחת, ואז בחרו "שמירה כתבנית…" בתפריט "מסמך" כדי להשתמש בו שוב.
tip-parts-only = בתצוגה "{ full-book }", בחרו "{ stream-show-parts-only }" או "{ stream-show-down-to-chapters }" כדי לקרוא את הספר כמתווה.
tip-read-as-exported = הפעילו את "{ stream-read-as-exported }" בתצוגה "{ full-book }" כדי לראות את הספר כפי שהקוראים יקבלו אותו.
tip-corkboard-drop = בלוח השעם, שחררו כרטיס על כרטיס של פרק כדי להעביר אותו לתוך הפרק הזה.
tip-book-stands = הפקודה "פרויקט ▸ { status-completion-open }" מראה כמה סצנות הושלמו.
tip-resource-drag = גררו משאב מהחלונית { resources-title } אל פריט ב{ binder } כדי לצרף אותו גם לשם.
tip-text-scale = האפשרות "{ settings-field-text-scale }", ב{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, מגדילה את כל הטקסט באפליקציה.
tip-theme-duplicate = השתמשו ב"{ settings-themes-duplicate }" על ערכת נושא ב{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } כדי ליצור ערכה משלכם.
tip-show-a-tip = הפקודה "עזרה ▸ הצגת טיפ" מציגה טיפ נוסף בכל עת.
tip-trash = פריטים שנמחקו ממתינים ב{ trash-title } ({ $keys }) עד שתרוקנו אותה.
tip-panels = הקיצור { $keys } מציג או מסתיר את החלוניות שבצד של ה{ binder }; "תצוגה ▸ חלוניות" מפרט כל חלונית עם הקיצור שלה.
tip-import-read-only = ייבוא של פרויקט Scrivener או Manuskript רק קורא אותו; המקור נשאר כפי שהיה.
tip-move-tab-window = לחצו לחיצה ימנית על לשונית ובחרו "העברה לחלון חדש" כדי להעביר אותה למסך אחר.
tip-point-of-view = השתמשו ב"{ pov-add }" בחלונית { inspector } כדי לציין דרך עיניו של מי מסופרת הסצנה.
tip-line-break = הקיצור { $keys } פותח שורה חדשה באותה פסקה, וזה מתאים לשירים, לפזמונים ולמכתבים.
tip-binder-move = ב{ binder }, { $up } ו־{ $down } מזיזים את הפריט הנבחר בלי העכבר.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = טיפ בשורת המצב
