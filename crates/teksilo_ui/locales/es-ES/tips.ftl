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
tips-announcement = Consejo: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Leer este consejo completo
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Mostrármelo
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Consejo siguiente
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Ocultar este consejo

## Settings and the Help menu

settings-show-tips = Mostrar un consejo al iniciar
settings-show-tips-tip = Al abrir un proyecto aparece un consejo breve en la barra de estado, que desaparece al cabo de un minuto. Ayuda ▸ Mostrar un consejo muestra uno en cualquier momento, incluso con esta opción desactivada.
menu-help-tip = &Mostrar un consejo
shortcut-name-help-tip = Mostrar un consejo

## The tips

tip-work-settings = Las opciones propias de este proyecto están en { settings-title }, en la sección que lleva su título.
tip-command-palette = Pulse { $keys } y escriba parte del nombre de un comando para ejecutarlo sin pasar por los menús.
tip-autosave-off = El guardado automático está desactivado hasta que lo active en { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Una nota pasa a ser una entrada de la biblia narrativa cuando le pone una etiqueta con la opción { settings-tags-discoverable } activada.
tip-go-to = Pulse { $keys }, escriba unas letras y pulse Intro para saltar a cualquier elemento.
tip-backup-folder = Las copias de seguridad van a la carpeta propia de Skribisto; añada otra en otro disco en { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = El { scratchpad-title } ({ $keys }) guarda notas privadas para cada elemento, que nunca se exportan ni se cuentan.
tip-convert-to = Haga clic derecho en una escena y elija Convertir en para cambiar lo que es sin perder su texto.
tip-versions = El panel { versions-title } ({ $keys }) recupera un estado anterior de un texto con { versions-restore-button }.
tip-fade = { $keys } atenúa el texto alrededor de la frase que está escribiendo.
tip-add-as-note = Seleccione un nombre en su texto, haga clic derecho y elija Añadir como nota… para guardarlo en su biblia narrativa.
tip-next-scene = Mientras escribe, { $next } abre la escena siguiente y { $previous } la anterior.
tip-tips-off = Los consejos como este se pueden desactivar en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Proyecto ▸ Crear copia de seguridad ahora hace al instante una copia de seguridad de su proyecto.
tip-open-beside = Haga clic derecho en un elemento del panel { binder } y elija Abrir al lado para leerlo junto a su texto.
tip-scene-break = Pulse { $scene } para marcar un separador de escena, o { $major } para uno mayor.
tip-tabs-kept = La opción { settings-tab-limit }, en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, fija cuántas pestañas quedan abiertas.
tip-names-italics = Active { settings-tags-write-in-italics } en una etiqueta y los nombres de sus entradas pasarán a cursiva mientras los escribe.
tip-deleted-back = Una escena eliminada definitivamente puede volver: abra { timeline-title } ({ $keys }) y elija { versions-recreate-button }.
tip-comment = Seleccione unas palabras y pulse { $keys } para comentarlas en el margen.
tip-picture-external = Haga clic derecho en una imagen y elija Abrir en otra aplicación: lo que guarde allí vuelve a su texto.
tip-unnumber = Para dejar un prólogo fuera de la numeración de capítulos, haga clic derecho en él y elija No numerar este capítulo.
tip-text-replacements = Las { settings-page-text-replacements } expanden abreviaturas mientras escribe; Retroceso justo después lo deshace.
tip-keymap = Cualquier atajo se puede cambiar en { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Haga clic derecho en su texto y elija { name-picker-menu-row } para tomar un nombre de su biblia narrativa.
tip-distribute = Haga clic en { goal-distribute-action } en un libro o capítulo para repartir su objetivo de palabras entre los elementos que contiene.
tip-typewriter = { settings-typewriter } mantiene su línea a una altura fija; { settings-typewriter-position }, en { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, la desplaza.
tip-pin-tab = Fije una pestaña con { $keys }: Cerrar las demás y Cerrar todas la dejarán abierta.
tip-bell = Un mensaje que desapareció demasiado pronto se guarda bajo la campana de la barra de estado.
tip-always-forward = { games-forward-name } desactiva Retroceso, Supr, Cortar y Deshacer mientras redacta; inícielo desde { games-title }.
tip-import-here = Haga clic derecho en un elemento del panel { binder } y elija Importar aquí… para traer archivos de Word, Markdown o texto.
tip-suggest-names = Active { settings-suggest-names } en { settings-title } y pulse Tab para completar un nombre.
tip-search-settings = { settings-search } encuentra una opción por su nombre y salta a su página.
tip-no-break-space = Pulse { $keys } para insertar un espacio de no separación, que mantiene dos palabras juntas en la misma línea.
tip-target = Asigne un { inspector-goal } a una escena o capítulo en el { inspector } y la barra de estado mostrará su progreso.
tip-picture-drop = Suelte un archivo de imagen sobre su texto, o péguelo, para colocarlo ahí.
tip-new-window = Pulse { $keys } para mostrar el mismo proyecto en una segunda ventana, con dos capítulos uno al lado del otro.
tip-export-comments = Las exportaciones a Word y LibreOffice incluyen sus comentarios, salvo que desactive { settings-styles-field-comments } en el estilo de exportación.
tip-other-names = Añada apodos en { note-details-aliases } de una entrada de la biblia narrativa y Skribisto también los encontrará en sus escenas.
tip-highlight-caret = { settings-highlight-scope }, en { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, sombrea la frase o el párrafo que está escribiendo.
tip-multi-select = Seleccione varios elementos en el panel { binder } y haga clic derecho para ponerles rótulo, duplicarlos o enviarlos a la papelera a la vez.
tip-replace = { $keys } abre la búsqueda del proyecto con { search-replace-label } preparado; { search-replace-all } se deshace en un solo paso.
tip-user-name = Rellene { settings-field-user-name } en la página { settings-page-user } de { settings-title } para que sus comentarios vayan firmados.
tip-statuses = Cambie el nombre, el orden o añada etapas de escritura en la configuración de este proyecto, en la página { settings-page-statuses }.
tip-footnote = Pulse { $keys } para poner una nota al pie en el cursor.
tip-distraction-free-gear = En el modo sin distracciones, el engranaje de abajo cambia la fuente, el tamaño del texto y el tema sin salir del modo.
tip-french-spacing = ¿Escribe en francés? Active { settings-punctuation-spacing } en { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Una escena puede tener su propio idioma de revisión ortográfica: defina { inspector-dict-language } en el { inspector }.
tip-save-as-template = Escriba una ficha de personaje una vez y elija Guardar como plantilla… en el menú Documento para reutilizarla.
tip-parts-only = En { full-book }, elija { stream-show-parts-only } o { stream-show-down-to-chapters } para leer su libro como un esquema.
tip-read-as-exported = Active { stream-read-as-exported } en { full-book } para ver el libro tal como lo recibirá su lector.
tip-corkboard-drop = En el tablón de corcho, suelte una tarjeta sobre la tarjeta de un capítulo para moverla dentro de ese capítulo.
tip-book-stands = Proyecto ▸ { status-completion-open } muestra cuántas escenas están terminadas.
tip-resource-drag = Arrastre un recurso del panel { resources-title } a un elemento del panel { binder } para adjuntarlo también allí.
tip-text-scale = { settings-field-text-scale }, en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, agranda todo el texto de la aplicación.
tip-theme-duplicate = Elija un tema en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } y pulse { settings-themes-duplicate } para crear el suyo.
tip-show-a-tip = Ayuda ▸ Mostrar un consejo muestra otro consejo en cualquier momento.
tip-trash = Los elementos eliminados esperan en la { trash-title } ({ $keys }) hasta que la vacíe.
tip-panels = { $keys } muestra u oculta los paneles del lado del { binder }; Ver ▸ Paneles lista todos los paneles con su atajo.
tip-import-read-only = Importar un proyecto de Scrivener o Manuskript solo lo lee; el original queda como estaba.
tip-move-tab-window = Haga clic derecho en una pestaña y elija Mover a una nueva ventana para llevarla a otra pantalla.
tip-point-of-view = Use { pov-add } en el { inspector } para indicar a través de qué ojos se cuenta una escena.
tip-line-break = { $keys } empieza una línea nueva dentro del mismo párrafo, ideal para poemas, canciones y cartas.
tip-binder-move = En el { binder }, { $up } y { $down } mueven el elemento seleccionado sin usar el ratón.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Un consejo en la barra de estado
