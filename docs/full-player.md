# Reproductor completo

> Planeado el 2026-12-13. Todavía no hay código: este documento fija qué es,
> cómo se ve y cómo se construye, para trabajarlo por partes. Sigue la
> identidad de [design.md](design.md) y el protocolo de
> [PROTOCOL.md](../protocol/PROTOCOL.md). Se sigue en el
> [roadmap](roadmap.md#reproductor-completo).

## 1. Qué es y qué no es

Hoy el tablero tiene un **reproductor flotante** abajo: portada pequeña,
título, controles, barra de avance, volumen y corazón. El reproductor completo
es ese mismo reproductor **en grande**, con más herramientas a la mano, para
resolver lo de la canción que suena sin navegar.

| | Reproductor completo | Sección de Spotify (fase 1) |
|---|---|---|
| Pregunta que responde | «¿Qué hago con lo que suena ahora?» | «¿Qué quiero poner?» |
| Fuente | Cualquier app, por la sesión de medios de Android | Solo Spotify, por su Web API |
| Contenido | La canción actual, su letra, lo que sigue y acciones rápidas | Playlists, búsqueda, biblioteca, cola completa |
| Navegación | Ninguna: una sola pantalla, todo a un clic | Listas, páginas, búsqueda |
| Se abre | Con un clic en el reproductor flotante | Como acción desde la cuadrícula |

**Regla para no mezclarlos:** el reproductor completo nunca muestra un
catálogo. Lo más que abre es una hoja corta para elegir (por ejemplo, a qué
playlist agregar). Si algo pide explorar, lleva a la sección de Spotify.

## 2. Abrir y cerrar

- **Qué lo abre.** Un clic en cualquier parte del reproductor flotante que no
  sea un control: la portada, el título, el artista o el espacio libre. Los
  botones, la barra de avance y el volumen siguen haciendo lo suyo.
- **Cómo crece.** Usa el mismo `Morph` que las acciones: la forma sale del
  rectángulo del reproductor flotante y crece al centro del tablero (la
  columna de la cuadrícula). Mientras crece, el flotante se desvanece en su
  lugar, así no hay dos reproductores a la vez.
- **La portada viaja.** La portada pequeña (64 px) crece hasta su lugar en el
  completo con la curva `expand` (720 ms), por encima de la forma. Es la pieza
  que el ojo sigue, así que llega primero; el resto entra cuando la forma se
  asentó: título, controles, barra y acciones suben 8 px escalonados 50 ms,
  como manda design.md.
- **El color.** El degradado de la portada (`tint` → `tint-2`) que hoy pinta el
  flotante pasa a ser el fondo del completo: desde la esquina de la portada
  hacia el fondo del tablero, más amplio y suave. Al cambiar de canción, el
  degradado se funde al nuevo en `medium`, igual que ahora.
- **Cerrar.** ESC, el botón de bajar (chevron) arriba a la derecha, o un clic
  en la portada. Vuelve al rectángulo del flotante (salida al 70 % de la
  duración, sin escalonar) y el flotante reaparece.
- **Si se va la música o la sesión.** Se cierra solo, con la misma animación
  de vuelta, y la Isla cuenta por qué.
- **Una sola pantalla al centro.** Si hay una acción abierta, abrir el
  reproductor la cierra primero (y al revés), como entre acciones.

## 3. Distribución

```
┌─ columna izquierda ─┐ ┌──────────── centro (Morph) ────────────────┐
│ celular de un       │ │  [chevron]                         [app]   │
│ vistazo             │ │                                            │
│                     │ │   ┌──────────┐   Título                    │
│ notificaciones      │ │   │ portada  │   Artista · Álbum           │
│                     │ │   │ 280 px   │   ──────●──────── 1:23 3:41  │
│ (con modo letra:    │ │   └──────────┘   ⇄  ⏮  ⏯  ⏭  ↻    ♡       │
│  la letra)          │ │                                            │
│                     │ │   acciones: letra · agregar · salida ·     │
│                     │ │   velocidad · temporizador · copiar · …    │
│                     │ │                                            │
│                     │ │   «Sigue»: las próximas 3 de la cola       │
└─────────────────────┘ └────────────────────────────────────────────┘
```

- **Portada** de 240 a 320 px según el alto de la ventana, esquinas de 8 px.
  Sin nada encima (ver §8, reglas de Spotify): las barras de música que el
  flotante pone sobre la portada aquí van junto al nombre de la app.
- **Cabecera.** Nombre e ícono de la app que suena y, si hay varias sesiones,
  la flecha para cambiar cuál se controla (§5).
- **Controles grandes.** Reproducir es la acción principal y se pinta papel
  sobre tinta. Aleatorio y repetir solo aparecen si la app los permite.
- **Fila de acciones** en píldoras con ícono (§5). Lo que la app no permite no
  se muestra; nunca hay botones grises que no hacen nada.
- **«Sigue».** Las próximas canciones, si la app publica su cola.
- **Ventana angosta.** Si no cabe en dos columnas, la portada se encoge y todo
  queda en una columna; las acciones pasan a una fila desplazable.

## 4. Modo letra

- **Dónde.** Al activarlo, la **columna izquierda del tablero** (celular de un
  vistazo y notificaciones) se cambia por la letra. El reproductor sigue al
  centro. Al apagarlo o cerrar el reproductor, la columna vuelve.
- **Transición.** La tarjeta del celular y las notificaciones salen hacia la
  izquierda sin escalonar; la letra entra con la forma primero (una tarjeta
  teñida con el degradado de la portada) y las líneas después. Las
  notificaciones nuevas siguen avisando por la Isla mientras tanto.
- **Con seguimiento.** La línea actual va en `text-hi` y peso 600; las ya
  cantadas en `text-mid`; las que vienen en `text-lo`. Al cambiar de línea, la
  lista se desliza para dejar la actual en el primer tercio (`medium`, curva
  `out`). Un clic en una línea salta a ese momento de la canción. La rueda del
  mouse suelta el seguimiento y un botón «Volver a la línea» lo retoma.
- **Sin sincronizar.** Si solo hay letra simple, se muestra completa y avanza
  sola en proporción a la duración de la canción. Lo dice con una etiqueta
  pequeña («Sin sincronizar»). No hay ajuste a mano.
- **Sin letra.** Una línea clara: «No encontramos la letra de esta canción».
  Instrumentales marcadas como tales dicen «Instrumental».
- **Recordado.** Si estaba activo, queda activo para la siguiente canción y la
  siguiente vez que se abra el reproductor. Recordar es solo una preferencia:
  no descarga nada mientras el panel no esté a la vista.
- **Solo bajo demanda.** La letra se pide, descarga y manda **solo mientras el
  panel de letra está en pantalla**. Con el reproductor cerrado o el modo
  letra apagado, el celular no la busca, no la descarga y no la manda, aunque
  cambie la canción. Sin adelantar la de la siguiente canción. Si la canción
  cambia con el panel abierto, se pide la nueva en ese momento; si se cierra a
  media petición, se cancela y la respuesta tardía se descarta.
- **Cualquier app.** Funciona con lo que suene, sin Spotify: la búsqueda usa
  título, artista, álbum y duración de la sesión de medios.

### De dónde sale la letra

El escritorio no sale a internet ([CLAUDE.md](../CLAUDE.md), regla 1): **la
busca el celular** y la manda una vez por canción.

| Fuente | Qué da | Estado |
|---|---|---|
| **LRCLIB** (`lrclib.net`) | Letra sincronizada por línea (LRC) o simple. Gratis, sin llave ni cuenta | **Principal** |
| Musixmatch | El plan gratis de su API es solo de evaluación, trunca la letra (~30 %) y restringe las sincronizadas (`track.subtitle.get`, `richsync`) a planes de pago | **Descartado** |
| Spotify | Sus letras salen de un endpoint privado, no de la Web API pública | Descartado (va contra sus términos) |
| Sesión de medios de Android | No tiene campo de letra | No aplica |

**Investigación de Musixmatch (resuelta el 2026-12-17 — descartado):**
1. **Plan sin costo:** es solo para evaluación y pruebas; devuelve únicamente un
   fragmento (~30 %) de la letra simple y bloquea las letras sincronizadas
   completas (`track.subtitle.get` / `richsync`) detrás de planes comerciales.
2. **Términos y GPL:** prohíbe el uso comercial en el nivel gratis y sus
   condiciones de redistribución y llaves de API no son compatibles con una app
   GPL distribuida abiertamente sin contrato comercial.
3. **Atribución:** exige logotipo/crédito obligatorio («Powered by Musixmatch»)
   y script de rastreo de vistas, lo que además choca con la filosofía local de
   Kinlo.

Por eso LRCLIB queda como único proveedor inicial, detrás de la interfaz
`LyricsProvider` + `LyricsResolver` por si más adelante aparece otra fuente
libre compatible.

**Riesgo legal.** Las letras tienen derechos de autor. LRCLIB es una base
comunitaria: se anota en [licensing.md](licensing.md) antes de publicar, con
la fuente visible en el panel («Letra: LRCLIB»).

## 5. Acciones del reproductor completo

Lo pedido más lo propuesto. Todo sale de lo que ya publica la app en su sesión
de medios, salvo lo marcado como Spotify. **Cada acción se muestra solo si la
app la permite.**

| Acción | Qué hace | Fuente | Costo en el celular |
|---|---|---|---|
| **Letra** | Modo letra (§4) | LRCLIB desde el celular | Una petición por canción, solo con el modo activo |
| **Agregar a playlist** | Hoja corta con las playlists propias y colaborativas; un clic agrega la canción actual. Sin crear, renombrar ni reordenar | Spotify Web API (fase de Spotify) | Una petición al abrir la hoja |
| **Acciones de la app** | Los botones extra que la app publica (guardar en biblioteca, pulgar abajo, +30 s en un podcast, etc.), con su propio ícono | `PlaybackState.customActions` | Ninguno: ya viajan con el estado |
| **Aleatorio y repetir** | Encender o cambiar el modo | Controles de transporte de la sesión, si los acepta | Ninguno |
| **Saltar ±15 s / ±30 s** | Para podcasts y audiolibros: aparece cuando la duración pasa de 20 min o la app es de podcasts | `media.seek` que ya existe | Ninguno |
| **Velocidad** | 0.75×, 1×, 1.25×, 1.5×, 2× | `setPlaybackSpeed` (Android 10+), si la app la acepta | Ninguno |
| **«Sigue»** | Las próximas 3 de la cola y saltar a una | `MediaController.queue` / `skipToQueueItem`; con Spotify conectado, su cola | Solo mientras el reproductor está abierto |
| **Cambiar de app** | Si suenan o están pausadas varias (un podcast y Spotify), elegir cuál se controla | Sesiones activas de `MediaSessionManager` | Ya se escuchan hoy |
| **Salida de audio** | Dónde suena: bocina, audífonos Bluetooth (con nombre) o transmisión | `PlaybackInfo` y `AudioManager`; cambiarla queda para después | Ninguno |
| **Temporizador** | Pausar en 15/30/60 min o al terminar la canción | **Lo cuenta la PC** y manda `media.pause` | Ninguno |
| **Copiar** | «Título — Artista» al portapapeles de la PC | Local | Ninguno |
| **Abrir en el celular** | Abre la app que suena en el celular | El mismo mecanismo con que «Mensajes» abre apps | Ninguno |
| **Buscar en Spotify** | Lleva a la sección de Spotify buscando el artista o el álbum | Sección de Spotify (fase de Spotify) | El de la búsqueda |

**Atajos de teclado** con el reproductor abierto: espacio (reproducir o
pausar), ← → (5 s atrás o adelante), ↑ ↓ (volumen de 5 en 5), `L` (me gusta),
`Y` (letra), `N` / `P` (siguiente / anterior), ESC (cerrar). Se muestran en
un tooltip al pasar el mouse por cada botón.

**Ideas para después** (no entran en la primera versión): la línea actual de
la letra en la Isla con el reproductor cerrado; cambiar la salida de audio
desde la PC; ecualizador del celular.

## 6. Arquitectura

### Principios

1. **Cero costo cerrado.** Mientras el reproductor completo no está abierto,
   no existe: ni componentes de Slint cargados (`if`), ni temporizadores, ni
   peticiones extra al celular. Lo único que sigue corriendo es lo que ya
   corre hoy para el flotante.
2. **Pedir, no empujar.** Lo pesado (letra, portada grande, cola) solo existe
   mientras se ve: la PC lo pide cuando su panel aparece y lo suelta cuando
   desaparece. El celular nunca lo manda por su cuenta ni lo adelanta: ni en
   `media.state`, ni al conectar, ni al cambiar de canción. La letra, en
   particular, solo se pide con el panel de letra visible (§4).
3. **Nada por cuadro.** Igual que el flotante: el tiempo avanza con un
   temporizador que despierta justo cuando cambia algo visible (el segundo o
   la línea de la letra), nunca a 60 Hz.
4. **Un solo lugar para cada cosa.** Las piezas del flotante se extraen a
   componentes y motores compartidos; el completo los reutiliza a otro
   tamaño, no los copia.

### Escritorio (Rust + Slint)

**Componentes compartidos** (de `ui/home/now-playing.slint` a
`ui/components/player/`), parametrizados por tamaño:

| Componente | Lo usan |
|---|---|
| `Artwork` (portada con fundido y degradado de respaldo) | Flotante, completo |
| `Scrubber` (barra de avance arrastrable) | Flotante, completo |
| `Volume` (bocina, riel y rueda) | Flotante, completo |
| `Transport` (anterior, reproducir, siguiente y, si caben, aleatorio y repetir) | Flotante, completo |
| `ActionPill` (píldora con ícono, encendida = papel sobre tinta) | Completo, y disponible para otras pantallas |
| `LyricsPanel` (lista con seguimiento) | Columna izquierda |
| `PickerSheet` (hoja corta de elegir: playlists, velocidad, temporizador, app) | Completo |

**Motores en Rust**, sin Slint dentro, con pruebas propias:

| Motor | Qué hace |
|---|---|
| `media::clock` | Generaliza `until_next_second`: dada la posición y una lista ordenada de instantes, dice cuándo despertar. Lo usan el segundo del flotante y la línea de la letra, con **un solo** temporizador |
| `media::lyrics` | Interpreta LRC, busca la línea actual por búsqueda binaria y calcula el avance proporcional cuando no está sincronizada |
| `media::tint` | La extracción de colores de la portada que hoy vive en `ui/player.rs`, para reutilizarla en el fondo grande |
| `ui::player` | Sigue siendo el dueño del estado de música; suma `open`/`close` del completo, que piden y sueltan lo extra |
| `ui::sleep_timer` | El temporizador de pausa: un `slint::Timer` de una sola vez, cancelable |

### Android (Kotlin)

| Pieza | Capa | Qué hace |
|---|---|---|
| `LyricsProvider` | dominio (interfaz) | `suspend fun find(track): Lyrics?` |
| `LrclibProvider` | datos | Una petición a `/api/get` con título, artista, álbum y duración; si no hay, `/api/search`. User-Agent genérico de Kinlo |
| `MusixmatchProvider` | datos | Solo si la investigación de §4 sale bien |
| `LyricsResolver` | dominio | Recorre la cadena de proveedores en orden, prefiere la sincronizada y guarda el resultado (incluido «no hay») en caché |
| `LyricsCache` | datos | Caché en disco pequeña (LRU, unas 200 canciones, solo texto) para no repetir la petición |
| `MediaExtras` | datos | Lee lo que ya trae la sesión: acciones de la app (con su ícono rasterizado una sola vez por app, cacheado como las portadas), aleatorio, repetir, velocidad, cola y salida |

- El `LyricsResolver` solo se ejecuta al responder `media.lyrics`; nada en el
  celular lo dispara por su cuenta (ni un cambio de canción ni la conexión).
- La letra se manda **en crudo** (texto LRC o simple): el escritorio la
  interpreta. Así el celular no gasta en procesarla.
- Sin temporizadores nuevos en el celular: todo responde a una orden de la PC
  o a un aviso de Android, como hoy.
- La petición de letra respeta el servicio en primer plano que ya existe; si no
  hay internet, responde «no hay» sin reintentar hasta la siguiente canción.

### Protocolo (propuesta)

Se documenta en `PROTOCOL.md` **antes** de implementarlo. Lo nuevo:

| Tipo | Dirección | Body |
|---|---|---|
| `media.lyrics` | PC → cel | `{}` (canción actual) → `{ kind: "synced" \| "plain" \| "instrumental" \| "none", text?, source? }`. Solo con el panel de letra visible; el celular nunca la empuja |
| `media.cover` | PC → cel | Pedido nuevo: `{ id, size: "large" }` → JPEG de hasta 640 px, solo con el completo abierto |
| `media.queue` | PC → cel | Ya existe para Spotify; sin Spotify responde con la cola de la sesión de medios |
| `media.skipTo` | PC → cel | `{ queueId }` |
| `media.action` | PC → cel | `{ id }`: una acción de la app |
| `media.shuffle` / `media.repeat` | PC → cel | `{ on }` / `{ mode: "off" \| "one" \| "all" }` |
| `media.speed` | PC → cel | `{ rate }` |
| `media.sessions` / `media.use` | PC → cel | Lista de apps con sesión / elegir cuál se controla |
| `media.addToPlaylist` | PC → cel | `{ playlistId }` (canción actual). Solo con Spotify |
| `media.actionIcon` | cel → PC | `{ id, image }`: ícono de una acción, una vez por sesión, como `media.cover` |

Campos nuevos en `media.state` (pesan poco y solo cambian con la app):
`shuffle`, `repeat`, `speed`, `canSpeed`, `actions[] { id, name, icon }`,
`output { kind, name }`, `hasQueue`, `sessions` (cuántas hay).

## 7. Consumo

| Dónde | Cerrado | Abierto |
|---|---|---|
| PC, CPU | Lo de hoy | Un temporizador que despierta por segundo o por línea, nunca por cuadro |
| PC, memoria | Lo de hoy | Portada grande (una sola, se suelta al cerrar), letra en texto, 3 canciones de la cola |
| Red local | Lo de hoy | Una portada grande y la cola al abrir; la letra solo con su panel visible |
| Celular, CPU y red | Lo de hoy | Una portada de 640 px por canción; una petición de letra por canción **solo con el panel de letra visible** (en caché después) |

La meta: **con el reproductor completo cerrado, el consumo es idéntico al de
hoy**, y abierto no hay trabajo continuo nuevo en el celular.

## 8. Reglas que hay que respetar

- **Spotify (cuando los datos vienen de su Web API):** portada intacta (se
  puede agrandar y redondear 8 px; nada encima, ni difuminada ni animada salvo
  el cambio de tamaño), logo de Spotify y enlace «ABRIR SPOTIFY» en el
  completo, metadatos legibles completos. Detalle en
  [licensing.md](licensing.md).
- **Agregar a playlist** pide `playlist-modify-public` y
  `playlist-modify-private`. Es la única edición permitida: agregar la canción
  actual a una playlist existente. Decidido el 2026-12-13.
- **Identidad «Latido»:** tokens de color, espacio, radio y movimiento; nada de
  colores ni tiempos sueltos; iconos de trazo de 1.6 px en `ui/icons/`; textos
  con `@tr(...)`.
- **Linux y Windows:** probar el crecimiento y la letra en los dos; cuidar la
  fuente de la letra en Windows (acentos y caracteres de otros idiomas).

## 9. Orden de trabajo

Cada paso se puede entregar por separado.

1. **Extraer** los componentes del flotante a `ui/components/player/` y los
   motores `media::clock` y `media::tint`, sin cambiar nada visible.
2. **Abrir y cerrar:** el completo con portada grande, degradado, controles,
   barra y volumen, creciendo desde el flotante. Portada grande por pedido.
3. **Acciones sin costo nuevo:** acciones de la app, aleatorio, repetir,
   saltos, velocidad, copiar, temporizador, abrir en el celular, salida (solo
   verla) y atajos de teclado.
4. **Modo letra:** proveedor LRCLIB con caché en el celular, `media.lyrics`,
   motor de letra y el panel en la columna izquierda.
5. **«Sigue» y cambiar de app.**
6. **Investigación de Musixmatch** (§4) y, si procede, su proveedor.
7. **Fase de Spotify:** agregar a playlist, cola de Spotify en «Sigue»,
   «Buscar en Spotify» y atribución.
