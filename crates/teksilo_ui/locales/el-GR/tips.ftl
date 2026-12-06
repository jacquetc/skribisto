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
tips-announcement = Συμβουλή: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Ανάγνωση ολόκληρης της συμβουλής
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Δείξτε μου
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Επόμενη συμβουλή
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Απόκρυψη αυτής της συμβουλής

## Settings and the Help menu

settings-show-tips = Εμφάνιση συμβουλής κατά την εκκίνηση
settings-show-tips-tip = Όταν ανοίγει ένα έργο, μια σύντομη συμβουλή εμφανίζεται στη γραμμή κατάστασης και φεύγει μετά από ένα λεπτό. Η Βοήθεια ▸ Εμφάνιση συμβουλής δείχνει μία οποιαδήποτε στιγμή, ακόμη κι αν αυτό είναι ανενεργό.
menu-help-tip = Εμφάνιση &συμβουλής
shortcut-name-help-tip = Εμφάνιση συμβουλής

## The tips

tip-work-settings = Οι ρυθμίσεις που αφορούν μόνο αυτό το έργο βρίσκονται στις { settings-title }, στην ενότητα που φέρει τον τίτλο του.
tip-command-palette = Πατήστε { $keys } και πληκτρολογήστε μέρος του ονόματος μιας εντολής για να την εκτελέσετε χωρίς τα μενού.
tip-autosave-off = Η αυτόματη αποθήκευση μένει ανενεργή μέχρι να την ενεργοποιήσετε στις { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Μια σημείωση γίνεται καταχώριση της βίβλου ιστορίας όταν της δώσετε μια ετικέτα με ενεργή την επιλογή «{ settings-tags-discoverable }».
tip-go-to = Πατήστε { $keys }, πληκτρολογήστε λίγα γράμματα και πατήστε Enter για να μεταβείτε σε οποιοδήποτε στοιχείο.
tip-backup-folder = Τα αντίγραφα ασφαλείας πηγαίνουν στον φάκελο του Skribisto· προσθέστε έναν σε άλλο δίσκο στις { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Το { scratchpad-title } ({ $keys }) κρατά ιδιωτικές σημειώσεις για κάθε στοιχείο, που δεν εξάγονται ούτε μετριούνται ποτέ.
tip-convert-to = Κάντε δεξί κλικ σε μια σκηνή και επιλέξτε «Μετατροπή σε» για να αλλάξετε το είδος της χωρίς να χάσετε το κείμενό της.
tip-versions = Το πλαίσιο «{ versions-title }» ({ $keys }) επαναφέρει μια παλαιότερη κατάσταση ενός κειμένου με το κουμπί «{ versions-restore-button }».
tip-fade = Το { $keys } εξασθενίζει το κείμενο γύρω από την πρόταση που γράφετε.
tip-add-as-note = Επιλέξτε ένα όνομα στο κείμενό σας, κάντε δεξί κλικ και επιλέξτε «Προσθήκη ως σημείωση…» για να το καταχωρίσετε στη βίβλο ιστορίας σας.
tip-next-scene = Ενώ γράφετε, το { $next } ανοίγει την επόμενη σκηνή και το { $previous } την προηγούμενη.
tip-tips-off = Συμβουλές σαν αυτή απενεργοποιούνται στις { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Η εντολή Έργο ▸ Αντίγραφο ασφαλείας τώρα δημιουργεί αμέσως ένα αντίγραφο ασφαλείας του έργου σας.
tip-open-beside = Κάντε δεξί κλικ σε ένα στοιχείο στο πλαίσιο «{ binder }» και επιλέξτε «Άνοιγμα στο πλάι» για να το διαβάσετε δίπλα στο κείμενό σας.
tip-scene-break = Πατήστε { $scene } για διαχωριστικό σκηνής ή { $major } για μείζον διαχωριστικό.
tip-tabs-kept = Η ρύθμιση «{ settings-tab-limit }», στις { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, ορίζει πόσες καρτέλες μένουν ανοιχτές.
tip-names-italics = Ενεργοποιήστε την επιλογή «{ settings-tags-write-in-italics }» σε μια ετικέτα και τα ονόματα των καταχωρίσεών της γράφονται με πλάγια καθώς τα πληκτρολογείτε.
tip-deleted-back = Μια σκηνή που διαγράφηκε οριστικά μπορεί να επιστρέψει: ανοίξτε την «{ timeline-title }» ({ $keys }) και επιλέξτε «{ versions-recreate-button }».
tip-comment = Επιλέξτε λέξεις και πατήστε { $keys } για να γράψετε ένα σχόλιο στο περιθώριο.
tip-picture-external = Κάντε δεξί κλικ σε μια εικόνα και επιλέξτε «Άνοιγμα σε άλλη εφαρμογή»: ό,τι αποθηκεύσετε εκεί επιστρέφει στο κείμενό σας.
tip-unnumber = Για να μείνει ένας πρόλογος έξω από την αρίθμηση των κεφαλαίων, κάντε δεξί κλικ πάνω του και επιλέξτε «Χωρίς αρίθμηση για αυτό το κεφάλαιο».
tip-text-replacements = Οι { settings-page-text-replacements } αναπτύσσουν συντομογραφίες καθώς γράφετε· το Backspace αμέσως μετά αναιρεί την αλλαγή.
tip-keymap = Κάθε συντόμευση αλλάζει στις { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Κάντε δεξί κλικ στο κείμενό σας και επιλέξτε «{ name-picker-menu-row }» για να διαλέξετε ένα όνομα από τη βίβλο ιστορίας σας.
tip-distribute = Πατήστε «{ goal-distribute-action }» σε ένα βιβλίο ή κεφάλαιο για να μοιράσετε τον στόχο λέξεών του στα στοιχεία που περιέχει.
tip-typewriter = Η «{ settings-typewriter }» κρατά τη γραμμή σας σε σταθερό ύψος· η ρύθμιση «{ settings-typewriter-position }», στις { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, το αλλάζει.
tip-pin-tab = Καρφιτσώστε μια καρτέλα με { $keys }: τότε το «Κλείσιμο υπολοίπων» και το «Κλείσιμο όλων» την αφήνουν ανοιχτή.
tip-bell = Ένα μήνυμα που χάθηκε πολύ γρήγορα φυλάσσεται κάτω από το καμπανάκι στη γραμμή κατάστασης.
tip-always-forward = Το «{ games-forward-name }» απενεργοποιεί τα Backspace, Delete, Αποκοπή και Αναίρεση όσο γράφετε το προσχέδιο· ξεκινήστε το από τα «{ games-title }».
tip-import-here = Κάντε δεξί κλικ σε ένα στοιχείο στο πλαίσιο «{ binder }» και επιλέξτε «Εισαγωγή εδώ…» για να φέρετε αρχεία Word, Markdown ή κειμένου.
tip-suggest-names = Ενεργοποιήστε την επιλογή «{ settings-suggest-names }» στις { settings-title } και μετά πατήστε Tab για να ολοκληρώσετε ένα όνομα.
tip-search-settings = Η «{ settings-search }» βρίσκει μια επιλογή από το όνομά της και μεταβαίνει στη σελίδα της.
tip-no-break-space = Πατήστε { $keys } για ένα αδιάσπαστο κενό που κρατά δύο λέξεις μαζί στην ίδια γραμμή.
tip-target = Ορίστε το πεδίο «{ inspector-goal }» μιας σκηνής ή ενός κεφαλαίου στο πλαίσιο «{ inspector }» και η γραμμή κατάστασης δείχνει την πρόοδό σας.
tip-picture-drop = Αφήστε ένα αρχείο εικόνας πάνω στο κείμενό σας, ή επικολλήστε το, για να μπει εκεί.
tip-new-window = Πατήστε { $keys } για να δείτε το ίδιο έργο σε δεύτερο παράθυρο, με δύο κεφάλαια δίπλα δίπλα.
tip-export-comments = Οι εξαγωγές για Word και LibreOffice περιλαμβάνουν τα σχόλιά σας, εκτός αν απενεργοποιήσετε την επιλογή «{ settings-styles-field-comments }» στο στιλ εξαγωγής.
tip-other-names = Προσθέστε παρατσούκλια στο πεδίο «{ note-details-aliases }» μιας καταχώρισης της βίβλου ιστορίας και το Skribisto τα βρίσκει και στις σκηνές σας.
tip-highlight-caret = Η ρύθμιση «{ settings-highlight-scope }», στις { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, σκιάζει την πρόταση ή την παράγραφο που γράφετε.
tip-multi-select = Επιλέξτε πολλά στοιχεία στο πλαίσιο «{ binder }» και κάντε δεξί κλικ για να τους ορίσετε λεζάντα, να δημιουργήσετε διπλότυπα ή να τα μετακινήσετε στον κάδο όλα μαζί.
tip-replace = Το { $keys } ανοίγει την αναζήτηση στο έργο με έτοιμο το πεδίο «{ search-replace-label }»· η «{ search-replace-all }» αναιρείται σε ένα βήμα.
tip-user-name = Ορίστε το πεδίο «{ settings-field-user-name }» στις { settings-title }, στη σελίδα «{ settings-page-user }», ώστε τα σχόλια που γράφετε να είναι υπογεγραμμένα.
tip-statuses = Μετονομάστε, αναδιατάξτε ή προσθέστε στάδια γραφής στις ρυθμίσεις αυτού του έργου, στη σελίδα «{ settings-page-statuses }».
tip-footnote = Πατήστε { $keys } για να βάλετε μια υποσημείωση στη θέση του δρομέα.
tip-distraction-free-gear = Στη λειτουργία χωρίς περισπασμούς, το γρανάζι στο κάτω μέρος αλλάζει γραμματοσειρά, μέγεθος κειμένου και θέμα χωρίς να βγείτε από αυτήν.
tip-french-spacing = Γράφετε στα γαλλικά; Ενεργοποιήστε την επιλογή «{ settings-punctuation-spacing }» στις { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Μια σκηνή μπορεί να έχει δική της γλώσσα ορθογραφικού ελέγχου: ορίστε το πεδίο «{ inspector-dict-language }» στο πλαίσιο «{ inspector }».
tip-save-as-template = Γράψτε ένα δελτίο χαρακτήρα μία φορά και μετά επιλέξτε «Αποθήκευση ως πρότυπο…» στο μενού Έγγραφο για να το ξαναχρησιμοποιείτε.
tip-parts-only = Στην προβολή «{ full-book }», επιλέξτε «{ stream-show-parts-only }» ή «{ stream-show-down-to-chapters }» για να διαβάσετε το βιβλίο σας ως διάρθρωση.
tip-read-as-exported = Ενεργοποιήστε την επιλογή «{ stream-read-as-exported }» στην προβολή «{ full-book }» για να δείτε το βιβλίο όπως θα το πάρει ο αναγνώστης σας.
tip-corkboard-drop = Στον φελλοπίνακα, αφήστε μια κάρτα πάνω στην κάρτα ενός κεφαλαίου για να τη μετακινήσετε μέσα σε αυτό.
tip-book-stands = Η εντολή Έργο ▸ { status-completion-open } δείχνει πόσες σκηνές έχουν τελειώσει.
tip-resource-drag = Σύρετε έναν πόρο από το πλαίσιο «{ resources-title }» σε ένα στοιχείο στο πλαίσιο «{ binder }» για να τον επισυνάψετε και εκεί.
tip-text-scale = Η ρύθμιση «{ settings-field-text-scale }», στις { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, μεγαλώνει όλο το κείμενο της εφαρμογής.
tip-theme-duplicate = Πατήστε «{ settings-themes-duplicate }» σε ένα θέμα στις { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } για να φτιάξετε το δικό σας.
tip-show-a-tip = Η Βοήθεια ▸ Εμφάνιση συμβουλής δείχνει μια άλλη συμβουλή οποιαδήποτε στιγμή.
tip-trash = Τα διαγραμμένα στοιχεία περιμένουν στην προβολή «{ trash-title }» ({ $keys }) μέχρι να αδειάσετε τον κάδο.
tip-panels = Το { $keys } εμφανίζει ή κρύβει τα πλαίσια στην πλευρά του πλαισίου «{ binder }»· η Προβολή ▸ Πλαίσια δείχνει κάθε πλαίσιο με τη συντόμευσή του.
tip-import-read-only = Η εισαγωγή ενός έργου Scrivener ή Manuskript μόνο το διαβάζει· το πρωτότυπό σας μένει όπως ήταν.
tip-move-tab-window = Κάντε δεξί κλικ σε μια καρτέλα και επιλέξτε «Μετακίνηση σε νέο παράθυρο» για να τη βάλετε σε άλλη οθόνη.
tip-point-of-view = Με το «{ pov-add }» στο πλαίσιο «{ inspector }» δηλώνετε μέσα από ποια μάτια αφηγείται μια σκηνή.
tip-line-break = Το { $keys } ξεκινά νέα γραμμή μέσα στην ίδια παράγραφο, κάτι που ταιριάζει σε ποιήματα, τραγούδια και γράμματα.
tip-binder-move = Στο πλαίσιο «{ binder }», τα { $up } και { $down } μετακινούν το επιλεγμένο στοιχείο χωρίς το ποντίκι.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Μια συμβουλή στη γραμμή κατάστασης
