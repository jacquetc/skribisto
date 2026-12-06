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
tips-announcement = İpucu: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Bu ipucunun tamamını oku
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Bana göster
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Sonraki ipucu
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Bu ipucunu gizle

## Settings and the Help menu

settings-show-tips = Açılışta bir ipucu göster
settings-show-tips-tip = Bir proje açıldığında durum çubuğunda kısa bir ipucu belirir ve bir dakika sonra kaybolur. Bu ayar kapalıyken bile Yardım ▸ Bir ipucu göster ile istediğiniz an bir ipucu görebilirsiniz.
menu-help-tip = Bir i&pucu göster
shortcut-name-help-tip = Bir ipucu göster

## The tips

tip-work-settings = Yalnızca bu projeye ait ayarlar, { settings-title } penceresinde projenin adını taşıyan bölümdedir.
tip-command-palette = Bir komutu menülere girmeden çalıştırmak için { $keys } kısayoluna basıp adının bir kısmını yazın.
tip-autosave-off = Otomatik kaydetme, siz { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave } sayfasında açana kadar kapalıdır.
tip-story-bible-entry = Bir nota “{ settings-tags-discoverable }” seçeneği açık olan bir etiket verdiğinizde, not bir hikâye rehberi kaydına dönüşür.
tip-go-to = Herhangi bir öğeye atlamak için { $keys } kısayoluna basın, birkaç harf yazın ve Enter tuşuna basın.
tip-backup-folder = Yedekler Skribisto'nun kendi klasörüne gider; başka bir diskte konum eklemek için { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup } sayfasına gidin.
tip-scratchpad = “{ scratchpad-title }” paneli ({ $keys }) her öğe için özel notlar tutar; bu notlar asla dışa aktarılmaz ve sayılmaz.
tip-convert-to = Bir sahneyi metnini kaybetmeden başka bir türe çevirmek için ona sağ tıklayıp “Dönüştür” komutunu seçin.
tip-versions = “{ versions-title }” paneli ({ $keys }), “{ versions-restore-button }” düğmesiyle bir metnin eski bir hâlini geri getirir.
tip-fade = { $keys } kısayolu, yazdığınız cümlenin çevresindeki metni soldurur.
tip-add-as-note = Metninizde bir adı seçin, sağ tıklayın ve hikâye rehberinize kaydetmek için “Not olarak ekle…” komutunu seçin.
tip-next-scene = Yazarken { $next } sonraki sahneyi, { $previous } önceki sahneyi açar.
tip-tips-off = Bunun gibi ipuçlarını { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } sayfasında kapatabilirsiniz.
tip-backup-now = Proje ▸ Şimdi yedekle, projenizin hemen bir yedeğini alır.
tip-open-beside = Metninizin yanında okumak için { binder } panelinde bir öğeye sağ tıklayıp “Yanda aç” komutunu seçin.
tip-scene-break = Sahne arası için { $scene }, büyük sahne arası için { $major } kısayoluna basın.
tip-tabs-kept = Kaç sekmenin açık kalacağını { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } sayfasındaki “{ settings-tab-limit }” ayarı belirler.
tip-names-italics = Bir etiket için “{ settings-tags-write-in-italics }” seçeneğini açın; kayıtlarının adları siz yazarken italik olur.
tip-deleted-back = Kalıcı olarak silinen bir sahne geri gelebilir: “{ timeline-title }” penceresini ({ $keys }) açıp “{ versions-recreate-button }” düğmesine basın.
tip-comment = Kenar boşluğuna yorum yazmak için sözcükleri seçip { $keys } kısayoluna basın.
tip-picture-external = Bir resme sağ tıklayıp “Başka bir uygulamada aç” komutunu seçin: orada kaydettiğiniz her şey metninize geri gelir.
tip-unnumber = Bir prologu bölüm numaralarının dışında bırakmak için ona sağ tıklayıp “Bu bölümü numaralama” komutunu seçin.
tip-text-replacements = “{ settings-page-text-replacements }” kısaltmaları siz yazarken açar; hemen ardından Backspace tuşu bunu geri alır.
tip-keymap = Her kısayol { settings-title } ▸ { settings-page-keymap } sayfasında değiştirilebilir.
tip-insert-name = Hikâye rehberinizden bir ad seçmek için metninize sağ tıklayıp “{ name-picker-menu-row }” komutunu seçin.
tip-distribute = Bir kitabın ya da bölümün sözcük hedefini içindeki öğeler arasında paylaştırmak için “{ goal-distribute-action }” düğmesine tıklayın.
tip-typewriter = “{ settings-typewriter }” satırınızı hep aynı yükseklikte tutar; { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } sayfasındaki “{ settings-typewriter-position }” ayarı bu yüksekliği değiştirir.
tip-pin-tab = Bir sekmeyi { $keys } ile sabitleyin: “Diğerlerini kapat” ve “Tümünü kapat” artık onu açık bırakır.
tip-bell = Çok çabuk kaybolan bir ileti, durum çubuğundaki zilin altında saklanır.
tip-always-forward = “{ games-forward-name }” siz taslak yazarken Backspace, Delete, Kes ve Geri al işlemlerini kapatır; onu { games-title } bölümünden başlatın.
tip-import-here = Word, Markdown ya da metin dosyalarını almak için { binder } panelinde bir öğeye sağ tıklayıp “Buraya içe aktar…” komutunu seçin.
tip-suggest-names = { settings-title } içinde “{ settings-suggest-names }” seçeneğini açın, sonra bir adı tamamlamak için Tab tuşuna basın.
tip-search-settings = “{ settings-search }” bir ayarı adından bulur ve onun sayfasına gider.
tip-no-break-space = İki sözcüğü aynı satırda tutan bölünmez bir boşluk için { $keys } kısayoluna basın.
tip-target = { inspector } panelinde bir sahneye ya da bölüme bir “{ inspector-goal }” verin, durum çubuğu ilerlemenizi göstersin.
tip-picture-drop = Bir resim dosyasını oraya koymak için metninizin üzerine bırakın ya da yapıştırın.
tip-new-window = Aynı projeyi ikinci bir pencerede açıp iki bölümü yan yana görmek için { $keys } kısayoluna basın.
tip-export-comments = Dışa aktarma biçeminde “{ settings-styles-field-comments }” seçeneğini kapatmadığınız sürece Word ve LibreOffice dışa aktarmaları yorumlarınızı içerir.
tip-other-names = Bir hikâye rehberi kaydında “{ note-details-aliases }” alanına lakaplar ekleyin, Skribisto onları sahnelerinizde de bulsun.
tip-highlight-caret = { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } sayfasındaki “{ settings-highlight-scope }” ayarı, yazdığınız cümleyi ya da paragrafı gölgelendirir.
tip-multi-select = { binder } panelinde birkaç öğe seçin, sonra hepsine birden açıklama koymak, onları çoğaltmak ya da çöpe atmak için sağ tıklayın.
tip-replace = { $keys } kısayolu proje aramasını “{ search-replace-label }” alanı hazır olarak açar; “{ search-replace-all }” tek adımda geri alınabilir.
tip-user-name = Yazdığınız yorumların imzalı olması için { settings-title } içinde { settings-page-user } sayfasındaki “{ settings-field-user-name }” alanını doldurun.
tip-statuses = Yazım aşamalarınızı bu projenin ayarlarında, { settings-page-statuses } sayfasında yeniden adlandırabilir, sıralayabilir ya da yenilerini ekleyebilirsiniz.
tip-footnote = İmlecin olduğu yere dipnot koymak için { $keys } kısayoluna basın.
tip-distraction-free-gear = Dikkat dağıtmayan modda alttaki dişli simgesi, moddan çıkmadan yazı tipini, metin boyutunu ve temayı değiştirir.
tip-french-spacing = Fransızca mı yazıyorsunuz? { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation } sayfasında “{ settings-punctuation-spacing }” ayarını açın.
tip-scene-language = Bir sahnenin kendi yazım denetimi dili olabilir: { inspector } panelinde “{ inspector-dict-language }” alanını ayarlayın.
tip-save-as-template = Bir karakter kartını bir kez yazın, sonra yeniden kullanmak için Belge menüsünde “Şablon olarak kaydet…” komutunu seçin.
tip-parts-only = Kitabınızı bir ana hat gibi okumak için { full-book } görünümünde “{ stream-show-parts-only }” ya da “{ stream-show-down-to-chapters }” seçeneğini seçin.
tip-read-as-exported = Kitabı okurunuzun alacağı biçimde görmek için { full-book } görünümünde “{ stream-read-as-exported }” seçeneğini açın.
tip-corkboard-drop = Mantar panoda bir kartı bir bölüm kartının üzerine bırakarak o bölümün içine taşıyın.
tip-book-stands = Proje ▸ { status-completion-open } kaç sahnenin bittiğini gösterir.
tip-resource-drag = Bir kaynağı oraya da iliştirmek için { resources-title } panelinden { binder } panelindeki bir öğenin üzerine sürükleyin.
tip-text-scale = { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } sayfasındaki “{ settings-field-text-scale }” ayarı uygulamanın tüm metnini büyütür.
tip-theme-duplicate = Kendi temanızı yapmak için { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } sayfasında bir temayı “{ settings-themes-duplicate }” düğmesiyle çoğaltın.
tip-show-a-tip = Yardım ▸ Bir ipucu göster, istediğiniz an başka bir ipucu gösterir.
tip-trash = Silinen öğeler, siz boşaltana kadar { trash-title } bölümünde ({ $keys }) bekler.
tip-panels = { $keys } kısayolu { binder } tarafındaki panelleri gösterir ya da gizler; Görünüm ▸ Paneller her paneli kısayoluyla birlikte listeler.
tip-import-read-only = Bir Scrivener ya da Manuskript projesini içe aktarmak onu yalnızca okur; özgün projeniz olduğu gibi kalır.
tip-move-tab-window = Bir sekmeyi başka bir ekrana koymak için ona sağ tıklayıp “Yeni pencereye taşı” komutunu seçin.
tip-point-of-view = Bir sahnenin kimin gözünden anlatıldığını belirtmek için { inspector } panelindeki “{ pov-add }” düğmesini kullanın.
tip-line-break = { $keys } kısayolu aynı paragrafın içinde yeni bir satır başlatır; şiirlere, şarkılara ve mektuplara uygundur.
tip-binder-move = { binder } panelinde { $up } ve { $down } seçili öğeyi fare kullanmadan taşır.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Durum çubuğunda bir ipucu
