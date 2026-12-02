# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Yeni kaydı yapılandır
story-bible-modal-name-label = Ad
story-bible-modal-name-placeholder = Bir kişi, bir yer, kaydetmeye değer herhangi bir şey…
story-bible-modal-no-binders = Bu projede onu kaydedecek bir dizin henüz yok
story-bible-modal-template-label = Bir şablonla başla (isteğe bağlı)
story-bible-modal-template-placeholder = Şablon yok
story-bible-modal-body-label = Gövde
story-bible-modal-cancel = İptal
story-bible-modal-create = Oluştur
story-bible-modal-create-and-open = Oluştur ve aç
story-bible-modal-failed = Kayıt oluşturulamadı

ctx-add-as-note = &Not olarak ekle…
ctx-add-as-note-all-tags = Tüm etiketler…
ctx-add-as-note-untagged = Etiketsiz

story-bible-grid-label = Hikâye rehberi
story-bible-grid-untagged = Henüz etiketlenmemiş
story-bible-grid-empty-title = Burada henüz kayıtlı bir şey yok
story-bible-grid-empty-hint = Bir notu metinde bulunacak biçimde etiketleyin ya da bir seçimden not ekleyin; burada görünür.
story-bible-grid-alias-count = { $count ->
    [0] Henüz diğer adı yok
    [one] { $count } diğer adı
   *[other] { $count } diğer adı
}
story-bible-grid-mention-count = { $count ->
    [0] Henüz hiçbir yerde geçmiyor
    [one] Tüm projede { $count } sahnede geçiyor
   *[other] Tüm projede { $count } sahnede geçiyor
}
story-bible-books-filter-all = Tüm kitaplar
story-bible-grid-not-searched = Henüz aranmadı: bir hikâye rehberi etiketi gerekiyor

note-in-prose-pov = Bakış açısı
note-in-prose-cast = Kadro
note-in-prose-pov-and-cast = Bakış açısı · Kadro
note-in-prose-no-books = Bu projede henüz Kitap yok
# The page lists only scenes where the writer placed the entry in the cast or the point of
# view, never the ones the scan merely found its name in, so an empty page says so: a bare
# "nothing here" read as a search that had failed.
note-in-prose-empty-book = Bu Kitapta henüz kadrosunda ya da bakış açısında bu kayıt bulunan bir sahne yok.
note-in-prose-empty-viewpoint = Bu Kitapta henüz bu kaydın bakış açısından anlatılan bir sahne yok.
note-in-prose-scope = “Metinde” yalnızca onayladığınız sahneleri gösterir. Bu kaydın adının geçtiği bir sahne, kaydı Ayrıntılar'dan ya da Denetçi'den o sahnenin kadrosuna ekleyene dek öneri olarak kalır.
# A switch beside the Book bar: keep only the scenes this entry narrates.
note-in-prose-viewpoint-only = Yalnızca bakış açısı sahneleri
note-in-prose-viewpoint-only-tooltip = Yalnızca bu kaydın bakış açısından anlatılan sahneleri gösterir, kaydın yalnızca geçtiği sahneleri gizler

story-bible-capture-toast = "{ $name }" hikâye rehberine eklendi
story-bible-capture-open = Aç
story-bible-capture-undo = Geri al
story-bible-capture-where-title = Bu notlar nereye gitsin?
story-bible-capture-where-prompt = Yeni notların kaydedileceği klasörü seçin.
story-bible-capture-where-confirm = Buraya kaydet
story-bible-capture-where-needs-folder = Bu notların içine gideceği bir klasör seçin.
story-bible-capture-where-tag = Yalnızca bir kez sorulur. "{ $tag }" etiketli notlar bundan sonra buraya gidecek; bunu daha sonra Ayarlar, Proje, Etiketler'den değiştirebilirsiniz.
story-bible-capture-where-untagged = Yalnızca bir kez sorulur. Etiketsiz notlar bundan sonra buraya gidecek; bunu daha sonra Ayarlar, Proje, Etiketler'den değiştirebilirsiniz.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Hikâye rehberi kaydı
binder-row-story-bible-entry-with-label = Hikâye rehberi kaydı, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Ad ekle…
shortcut-name-story-bible-insert-name = Hikâye rehberinden ad ekle
name-picker-title = Ad ekle
name-picker-field = Eklenecek ad
name-picker-placeholder = Adın bir kısmını yazın
name-picker-alias-of = { $entry } için diğer ad
name-picker-in-italics = İtalik yazılır
name-picker-alias-of-in-italics = { $entry } için diğer ad, italik yazılır
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position }/{ $total }
name-picker-row-detail = { $name }, { $detail }, { $position }/{ $total }
name-picker-no-match = Bu aramayla eşleşen ad yok.
name-picker-empty = Hikâye rehberinizde henüz ad yok. Metninizde bir ad seçip Not olarak ekle komutunu seçin ya da dizine bir Hikâye rehberi kaydı ekleyin.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Öneri: { $name }. Kabul etmek için Tab tuşuna basın.
