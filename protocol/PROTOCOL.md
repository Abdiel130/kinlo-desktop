# Protocolo de Kinlo — v1

> Estado: **borrador estable**. Puede cambiar hasta la primera versión del MVP, pero
> ambas implementaciones (`kinlo-android` y `kinlo-desktop`) ya lo hablan completo.

Contrato entre `kinlo-android` (servidor) y `kinlo-desktop` (cliente). Cualquier
escritorio en cualquier lenguaje puede implementarlo con este documento. Las
decisiones de fondo (por qué el celular es el servidor, por qué TCP + TLS y no
QUIC, cuánto cuesta en batería) están en
[architecture.md](../docs/architecture.md#9-decisiones-de-comunicación).

## 1. Constantes

| Nombre | Valor |
|---|---|
| Puerto TCP preferido del celular | `47820` (si está ocupado, uno aleatorio) |
| Puerto UDP de descubrimiento del celular | `47820` |
| Tamaño máximo de un marco | 1 MiB |
| Latido (PC → celular) | `sys.ping` cada **10 s** |
| Conexión perdida (PC) | sin ningún marco recibido en **30 s** |
| Conexión ociosa (celular) | sin ningún marco recibido en **45 s** |
| Plazo del saludo y del emparejamiento | 10 s cada uno |
| Plazo de una orden | 8 s |
| Ventana del token de presencia | 30 s |
| UUID del servicio BLE | `a6c3f1e2-5b7d-4e9a-8c21-3f6e0d9b4a17` |

## 2. Identidad

- Cada equipo tiene **un certificado X.509 autofirmado** con llave ECDSA P-256.
  En Android la llave vive en el Android Keystore y nunca sale de él.
- La **huella** de un equipo es `SHA-256(certificado DER)`. Se escribe en
  hexadecimal en minúsculas (64 caracteres) en todo el protocolo y en base32 sin
  relleno (52 caracteres) solo dentro del QR.
- La huella es la identidad: no hay otro identificador de dispositivo.
- La validez de fechas del certificado se ignora; lo único que cuenta es la huella
  fijada.

## 3. Transporte

- **TCP + TLS 1.3 mutuo.** El celular exige certificado de cliente. Cada lado
  valida la firma del saludo TLS y compara la huella del otro con la fijada.
- `TCP_NODELAY` en ambos lados: los mensajes son pequeños y la latencia de un
  «me gusta» importa más que el empaquetado.
- **Marcos:** entero sin signo de 4 bytes (big-endian) con la longitud, seguido
  de JSON en UTF-8. Un marco vacío o mayor a 1 MiB cierra la conexión con
  `protocol_error`.
- **Latido:** solo la PC envía `sys.ping`; el celular responde `sys.pong`. Así el
  celular nunca programa temporizadores ni despierta por su cuenta: cada paquete
  que llega lo despierta y nada más.
- **Una conexión por PC.** Si llega una conexión nueva con la huella de una PC
  que ya tenía otra abierta, el celular cierra la vieja con
  `sys.bye { reason: "replaced" }`. Así se limpian conexiones medio abiertas
  tras cambiar de punto de acceso.

## 4. Sobre de los mensajes

```json
{ "id": 7, "type": "sys.result", "re": 3, "body": { "ok": true } }
```

| Campo | Descripción |
|---|---|
| `id` | Número del mensaje. Cada lado cuenta los suyos desde 1 en cada conexión |
| `type` | `<dominio>.<acción>` |
| `re` | Opcional: `id` del mensaje del otro lado al que responde |
| `body` | Objeto con los datos del tipo; puede ir vacío (`{}`) |

- Los campos desconocidos se ignoran. Así se agregan campos sin romper a nadie.
- La versión del protocolo se negocia una sola vez en `sys.hello` /
  `sys.welcome`; no viaja en cada mensaje.

## 5. Sesión

```
PC                                          Celular
 |---- TCP + TLS 1.3 mutuo ------------------->|  (el celular acepta solo huellas
 |                                             |   vinculadas o la del QR en curso)
 |---- sys.hello { protocol, name, os, … } --->|
 |<--- sys.welcome { protocol, paired, … } ----|  o sys.bye { reason }
 |      (si paired = false: emparejamiento, §6) |
 |<--- estado inicial de cada tema (§8) -------|
 |---- sys.ping (cada 10 s) ------------------>|
 |<--- sys.pong ------------------------------|
 |<--- eventos cuando algo cambia ------------|
 |---- órdenes -> sys.result -----------------|
```

### `sys.hello` (PC → celular)

```json
{ "protocol": 1, "name": "abdiel-desktop", "os": "linux", "appVersion": "0.0.3" }
```

### `sys.welcome` (celular → PC)

```json
{ "protocol": 1, "name": "Pixel 8", "os": "android", "appVersion": "0.0.3",
  "paired": true, "autoReconnect": true, "presenceKey": "base64…",
  "presence": { "ble": true }, "topics": ["battery", "notif"] }
```

| Campo | Descripción |
|---|---|
| `paired` | `false` solo durante el emparejamiento (la PC debe seguir con §6) |
| `autoReconnect` | Ajuste de esta PC en el celular. `false`: cada sesión exige escanear el QR. La PC lo guarda y, si es `false`, no busca al celular al perder la sesión: espera a mostrar el código |
| `presenceKey` | Llave de presencia BLE del celular (32 bytes en base64). Solo si `paired` |
| `presence.ble` | Si el celular está emitiendo el token BLE ahora mismo |
| `topics` | Temas de estado que el celular va a sincronizar (§8) |

Antes de `sys.welcome` el celular puede responder `sys.bye` con:

| `reason` | Significado para la PC |
|---|---|
| `unsupported_version` | El celular no habla esta versión del protocolo |
| `scan_required` | Esta PC exige QR en cada sesión: hay que mostrar el código otra vez |
| `network_not_allowed` | La red actual no está permitida para esta PC |

### Cierre: `sys.bye` (ambos)

`{ "reason": "…" }`, y el emisor cierra la conexión. Además de los de arriba:
`unpaired`, `shutting_down`, `left_network`, `replaced`, `timeout`,
`presence_lost`, `protocol_error`.

## 6. Emparejamiento

Funciona solo con Wi-Fi. La misma secuencia sirve para vincular por primera vez y
para abrir una sesión de una PC que exige QR cada vez.

1. **La PC** muestra un QR con `KINLO:1:<huella PC en base32>:<secreto>`. El
   secreto son 128 bits aleatorios en base32 (26 caracteres). Vive 60 s y se usa
   una sola vez.
2. **El celular** lo escanea. Durante 60 s acepta en TLS **solo** el certificado
   cuya huella vino en el QR, y responde los sondeos de emparejamiento (§7).
3. **La PC** busca al celular (§7), conecta y valida el TLS sin huella fijada
   todavía: la anota y sigue.
4. `sys.hello` → `sys.welcome { paired: false }`.
5. PC → `pair.request { proof }`.
6. Celular → `pair.accept { proof }` (con `re`) o `sys.result { ok: false,
   error: "bad_proof" }` y cierra.
7. Ambos fijan la huella del otro. El celular manda un segundo `sys.welcome`,
   ahora con `paired: true` y su `presenceKey`, y la sesión sigue normal (§5).

Las pruebas atan el secreto a las dos huellas que cada lado vio en TLS. Un
intermediario tendría otra huella y la prueba no cuadraría:

```
proof_pc    = HMAC-SHA256(secreto, "kinlo-pair-v1|pc|"    + huellaPC + "|" + huellaCel)
proof_phone = HMAC-SHA256(secreto, "kinlo-pair-v1|phone|" + huellaCel + "|" + huellaPC)
```

Las huellas van en hex minúsculas; las pruebas, en hex minúsculas.

### Desvincular: `pair.revoke` (ambos)

`{}`. Quien lo recibe borra la vinculación y cierra con `sys.bye { reason:
"unpaired" }`. Si un lado desvincula sin conexión, el otro se entera así:

- **La PC desvinculó:** el celular sigue teniéndola, pero nunca la vuelve a ver.
  Se borra a mano en el celular.
- **El celular desvinculó:** rechaza el certificado de la PC en el saludo TLS. La
  PC lo muestra como «el celular ya no reconoce esta PC» y deja de reintentar
  hasta que se vuelva a vincular.

## 7. Descubrimiento

La PC prueba, en orden y sin repetir lo que acaba de fallar:

1. **Última dirección conocida** (IP y puerto de la sesión anterior).
2. **Sondeo UDP** por difusión en cada interfaz de red local. El celular
   responde **por unicast** al puerto de origen: así la PC no escucha en ningún
   puerto fijo y el firewall de Windows lo deja pasar sin reglas nuevas.
3. **Barrido de la subred** (último recurso; ajuste por celular en la PC,
   activado por defecto): conexión TCP al puerto 47820 de cada IP de la subred
   (máximo 1024 direcciones, 64 a la vez, 350 ms cada una), y TLS solo con las
   que respondan. Como mucho una vez cada 3 minutos.

### Paquetes UDP

Un datagrama JSON de máximo 512 bytes.

Sondeo (PC → difusión, puerto 47820):

```json
{ "kinlo": 1, "probe": "<16 primeros hex de la huella del celular>" }
{ "kinlo": 1, "probe": "pair:<16 primeros hex de la huella de la PC>" }
```

Respuesta (celular → PC, unicast):

```json
{ "kinlo": 1, "id": "<16 primeros hex de la huella del celular>", "port": 47820 }
```

El celular solo responde si el sondeo es por **su** huella o por la de la PC cuyo
QR acaba de escanear. Nunca anuncia su nombre ni responde sondeos genéricos.

## 8. Sincronización

El celular es la **fuente de verdad**. La PC no guarda nada en disco del estado
del celular y lo borra de memoria al perder la conexión.

- **Temas de estado** (`battery.state`, `media.state`…): el celular manda el
  estado completo del tema justo después de `sys.welcome` y luego **solo cuando
  cambia**. Gana el último: no hay historial ni números de revisión, porque TCP ya
  entrega en orden y cada reconexión empieza con una foto completa.
- **Agrupación:** si un tema cambia varias veces en menos de 250 ms, se manda
  solo el último valor.
- **Órdenes** (PC → celular): llevan `id` y el celular responde `sys.result` con
  `re`. Si no llega respuesta en 8 s, la PC la da por fallida. **Nunca se
  reintentan solas**: una orden que se cortó con la conexión se reporta como
  fallida (`disconnected`) para no saltar dos canciones por un «siguiente».
- **Progreso de reproducción:** se manda la posición solo al cambiar de estado;
  la PC la interpola con su reloj mientras `isPlaying` sea verdadero. Nada de
  mandar la posición cada segundo.

### `sys.result`

```json
{ "ok": false, "error": "spotify_unavailable", "message": "texto opcional para registro" }
```

Errores comunes: `unknown_type`, `bad_request`, `bad_proof`, `not_paired`,
`unavailable`, `disconnected` (solo local, en la PC).

## 9. Tipos

### Sistema y emparejamiento

| Tipo | Dirección | Body |
|---|---|---|
| `sys.hello` | PC → cel | §5 |
| `sys.welcome` | cel → PC | §5 |
| `sys.ping` / `sys.pong` | PC → cel / cel → PC | `{}` |
| `sys.result` | ambos | §8 |
| `sys.bye` | ambos | `{ reason }` |
| `pair.request` | PC → cel | `{ proof }` |
| `pair.accept` | cel → PC | `{ proof }` |
| `pair.revoke` | ambos | `{}` |
| `presence.state` | cel → PC | `{ ble }`: cambió si el celular emite el token |

### Estado del celular

| Tipo | Dirección | Body |
|---|---|---|
| `battery.state` | cel → PC | `{ percent, charging }` |

### Música

La música es un tema de estado (`media`). El celular la lee de la sesión de
medios de Android, así que funciona con cualquier app que esté sonando (Spotify,
YouTube Music, un podcast…), sin cuentas ni internet. Como las notificaciones,
el celular solo la escucha mientras hay alguna PC conectada y no programa
temporizadores: cada cambio llega cuando Android lo avisa.

| Tipo | Dirección | Body |
|---|---|---|
| `media.state` | cel → PC | La foto completa (ver abajo) |
| `media.cover` | cel → PC | `{ id, image }`: una portada (JPEG hasta 256 px), antes del `media.state` que la usa |
| `media.cover` (orden) | PC → cel | `{ id, size }` (`"large"`) → `{ id, image }`: portada en grande (JPEG hasta 640 px), solo con el reproductor completo abierto |
| `media.actionIcon` | cel → PC | `{ id, image }`: ícono PNG de 64 px en base64 (de la app o de una acción), antes del `media.state` que lo usa |
| `media.play` / `media.pause` / `media.next` / `media.previous` | PC → cel | `{}` → `{}` |
| `media.seek` | PC → cel | `{ positionMs }` → `{}` |
| `media.volume` | PC → cel | `{ percent }` → `{}` |
| `media.like` / `media.unlike` | PC → cel | `{ uri? }` (sin `uri` = canción actual) → `{}` |
| `media.action` | PC → cel | `{ id }` → `{}`: ejecuta una acción propia de la app (`PlaybackState.customActions`) |
| `media.shuffle` | PC → cel | `{ on }` → `{}` |
| `media.repeat` | PC → cel | `{ mode }` (`"off" \| "one" \| "all"`) → `{}` |
| `media.speed` | PC → cel | `{ rate }` → `{}`: velocidad de reproducción (p. ej. `0.75` a `2.0`) |
| `media.queue` | PC → cel | `{}` → `{ items: [ { id, title, artist } ] }`: próximas canciones de la cola |
| `media.skipTo` | PC → cel | `{ queueId }` → `{}`: salta a un elemento de la cola por su `id` |
| `media.sessions` | PC → cel | `{}` → `{ items: [ { app, appName, title, artist, isPlaying, active, icon? } ] }`: apps con sesión activa |
| `media.use` | PC → cel | `{ app }` → `{}`: elige qué app se controla (`""` vuelve a automática) |
| `media.open` | PC → cel | `{}` → `{ delivery }` (`"opened"` \| `"notified"`): abre en el celular la app que suena |
| `media.lyrics` | PC → cel | `{}` → `{ kind, text?, source? }`: letra de la canción actual, solo bajo demanda cuando el panel de letra está visible |

```json
{ "active": true, "app": "com.spotify.music", "appName": "Spotify",
  "appIcon": "app:com.spotify.music",
  "track": { "title": "Luz de neón", "artists": ["Satélite Norte"],
             "album": "Norte", "durationMs": 221000, "cover": "9f2c41d0" },
  "positionMs": 83000, "isPlaying": true, "speed": 1.0, "canSpeed": false,
  "volume": 60, "canSeek": true, "canNext": true, "canPrevious": true,
  "canLike": false, "isLiked": null, "shuffle": null, "repeat": null,
  "actions": [ { "id": "save", "name": "Guardar", "icon": "act:a1b2c3d4" } ],
  "output": { "kind": "bluetooth", "name": "WH-1000XM5" },
  "hasQueue": true, "sessions": 2 }
```

| Campo | Descripción |
|---|---|
| `active` | Hay algo cargado en el celular. `false`: no hay música y el resto se omite |
| `app` / `appName` / `appIcon` | La app que suena y el id opcional de su ícono (enviado por `media.actionIcon`) |
| `track.cover` | Opcional: id de la portada que llegó en `media.cover`. Sin él, la canción no trae portada |
| `track.durationMs` | `0` si no se conoce (una transmisión en vivo) |
| `positionMs` | Posición medida por el celular **al mandar** el mensaje |
| `speed` / `canSpeed` | Velocidad actual de reproducción (por defecto `1.0`) y si la app permite cambiarla |
| `volume` | Volumen de música del celular, de 0 a 100 (el del dispositivo, o el de la bocina si la app transmite a otra) |
| `canSeek`, `canNext`, `canPrevious` | Lo que la app deja hacer ahora |
| `canLike` | La app acepta «me gusta» desde fuera. Hoy solo las que lo publican en su sesión de medios |
| `isLiked` | `null` o ausente si no se sabe |
| `shuffle` / `repeat` | Opcionales: `bool` y `"off" \| "one" \| "all"` si la app los expone; ausentes o `null` si no |
| `actions` | Acciones extra que publica la app (`id`, `name`, `icon?` con id de `media.actionIcon`) |
| `output` | Opcional: salida de audio actual (`kind`: `"speaker" \| "wired" \| "bluetooth" \| "cast" \| "other"`, `name?`) |
| `hasQueue` | Si la app publica cola en su sesión de medios |
| `sessions` | Cuántas apps tienen sesión de medios activa en el celular |

- **El tiempo no viaja cada segundo.** `media.state` sale solo cuando cambia
  algo (canción, pausa, salto, velocidad, volumen). La PC avanza la posición con
  su reloj multiplicado por `speed` mientras `isPlaying` sea verdadero, y deja
  de avanzarla al perder la sesión.
- **Portadas e íconos.** `media.cover` lleva un JPEG de hasta 256 px en base64
  de forma automática; al abrir el reproductor completo, la PC puede pedir la
  versión `"large"` (hasta 640 px) con `media.cover { id, size: "large" }`.
  `media.actionIcon` lleva PNG de 64 px en base64, una sola vez por sesión y por
  `id`. La PC guarda solo la última portada.
- **Letra bajo demanda.** El celular nunca empuja letras por su cuenta. Solo
  busca y responde `media.lyrics` cuando la PC la pide porque el panel de letra
  está visible. `kind` es `"synced"` (texto LRC en crudo), `"plain"` (texto sin
  marcas de tiempo), `"instrumental"` o `"none"`; `source` indica el proveedor
  (p. ej. `"LRCLIB"`).
- **Órdenes.** El resultado de la orden solo dice si el celular se la pasó a
  la app (o los datos solicitados junto a `ok: true`); el efecto se ve en el
  `media.state` siguiente. Errores: `not_found` (ya no hay nada sonando o ese
  elemento ya no existe), `unavailable` (la app no permite esa acción) y
  `no_access` (falta el permiso de notificaciones en el celular).
- **Al perder la sesión** la PC borra la música de la memoria y esconde el
  reproductor.

Spotify más adelante (fase 1 del roadmap) suma lo que la sesión de medios no
tiene, con estas órdenes:

| Tipo | Dirección | Body |
|---|---|---|
| `media.playlists` | PC → cel | `{ offset, limit }` → `{ items[], total }` |
| `media.playContext` | PC → cel | `{ uri }` |
| `media.queue` | PC → cel | `{}` → `{ items[] }` |
| `media.enqueue` | PC → cel | `{ uri }` |
| `media.search` | PC → cel | `{ query, kinds[] }` → `{ tracks[], albums[], artists[], playlists[] }` |

Las respuestas con datos van en el `body` de `sys.result` junto a `ok: true`.
Las portadas viajan como URL del CDN de Spotify.

El alcance es el de un control remoto, como el de Spotify en el auto: reproducir,
elegir playlist, ver y llenar la cola, buscar y dar «me gusta». No hay mensajes
para crear ni editar playlists: eso se hace en la app de Spotify. La única
excepción planeada es agregar la canción actual a una playlist existente, con
los demás mensajes del reproductor completo (propuesta en
[full-player.md](../docs/full-player.md); se documenta aquí al implementarla).

### Notificaciones (fase 2)

Las notificaciones son un tema de estado (`notif`), con eventos para no mandar la
lista completa en cada cambio. El celular solo trabaja en ellas mientras hay
alguna PC conectada.

| Tipo | Dirección | Body |
|---|---|---|
| `notif.state` | cel → PC | `{ access, items[], apps[] }`: la foto completa |
| `notif.posted` | cel → PC | `{ item, alert }`: nueva o actualizada (misma `key`) |
| `notif.removed` | cel → PC | `{ keys[] }`: ya no está en el celular |
| `notif.app` | cel → PC | Una app (ver abajo) |
| `notif.dismiss` | PC → cel | `{ keys[] }` → `{}` |
| `notif.reply` | PC → cel | `{ key, text }` → `{}` |
| `notif.media` | PC → cel | `{ id, size? }` (`"thumb"` \| `"full"`) → `{ id, format, image }` |

- **`notif.state`** llega justo después de `sys.welcome` y cada vez que cambia
  el permiso del celular para leer notificaciones. `access: false` significa
  que el celular no tiene ese permiso: la PC lo dice y no muestra nada.
- **`notif.posted`** con `alert: true` es algo que el celular avisó con sonido
  o vibración: la PC también avisa. Con `alert: false` (una notificación
  silenciosa o que solo se actualizó) se actualiza la lista sin avisar.
- **La PC nunca vuelve a avisar** lo que ya avisó ni lo que llega en
  `notif.state`: reconectar muestra la lista otra vez, sin avisos.
- **Al perder la sesión**, la PC borra las notificaciones de la memoria y
  retira las que mostró en el sistema.
- Descartar desde la PC descarta en el celular; el celular responde con
  `notif.removed` a **todas** sus PCs, así que todas quedan iguales.
- **`notif.app`** presenta una app antes de su primera notificación en la
  sesión, una sola vez: `{ app, name, icon?, tint? }`. `notif.state` trae las
  de sus notificaciones en `apps[]`.
- El celular solo comparte las notificaciones que se pueden descartar: las
  fijas (música, servicios, llamadas en curso) y los resúmenes de grupo se
  quedan fuera. Manda como mucho las 40 más recientes.

Una notificación (`item`):

```json
{ "key": "0|com.whatsapp|1|…", "app": "com.whatsapp", "title": "Ana",
  "text": "¿Vienes?", "ageMs": 4200, "conversation": true, "canReply": true,
  "avatar": "base64…",
  "media": { "id": "9f2c41d0a1b2c3d4", "kind": "image", "width": 1600, "height": 1200 },
  "messages": [ { "sender": "Ana", "text": "¿Vienes?", "ageMs": 4200, "me": false,
                  "media": { "id": "3e7a11b2c4d5e6f7", "kind": "sticker", "width": 512, "height": 512 } } ] }
```

| Campo | Descripción |
|---|---|
| `key` | Identificador de la notificación en el celular; opaco para la PC |
| `app` | Paquete de la app (`com.whatsapp`) |
| `ageMs` | Cuánto hace que llegó, medido por el celular al mandarla. Así no importa si los relojes no coinciden |
| `conversation` | Es un chat (estilo mensajería de Android) |
| `canReply` | Se puede responder con texto |
| `avatar` | Opcional: foto del remitente, PNG de 64 px en base64 |
| `media` | Opcional: adjunto visual de la notificación (`BigPictureStyle`), con `{ id, kind, width, height }`. `kind` es `"image"` o `"sticker"` |
| `messages` | Opcional: los últimos mensajes del chat (hasta 8), del más viejo al más nuevo. `me` marca los propios; cada mensaje puede traer su propio `media` |

- **Adjuntos bajo demanda (`notif.media`).** Las fotos y stickers de las
  notificaciones nunca viajan incrustados en `notif.state` ni `notif.posted`:
  allí solo va su referencia (`media.id`, tipo y dimensiones). La PC pide los
  bytes con `notif.media { id, size }` (`"thumb"` por defecto, hasta 360 px
  para fotos y 256 px para stickers; `"full"` al abrir la vista ampliada, hasta
  1024 px para fotos y 512 px para stickers). El celular responde `sys.result`
  con `{ ok: true, id, format, image }`, donde `format` es `"jpeg"` (fotos) o
  `"png"` (stickers con transparencia) e `image` va en base64. Si la
  notificación ya se fue o el adjunto salió de caché, responde `not_found`.

Una app: `{ "app": "com.whatsapp", "name": "WhatsApp", "icon": "base64…", "tint": "#25D366" }`.
`icon` es su ícono en PNG de 64 px; `tint`, su color de acento.

### Mensajes (fase 2)

| Tipo | Dirección | Body |
|---|---|---|
| `contacts.list` | PC → cel | `{}` → `{ access, channels[], items[] }` |
| `msg.send` | PC → cel | `{ channel, to, text, name? }` → `{ delivery }` |

- **`contacts.list`** devuelve los contactos con número, ordenados con los
  favoritos primero y luego por nombre (hasta 3000). La PC los busca en su
  memoria, sin preguntarle al celular en cada tecla, y los olvida al perder
  la sesión. `access: false`: el celular no tiene permiso de leer contactos.
- Un canal: `{ id, app, name, icon?, tint?, ready }`. `id` es `sms`,
  `whatsapp`, `whatsapp_business`, `telegram` o `signal`. `ready: false`
  dice que falta un permiso en el celular (enviar SMS).
- Un contacto:
  `{ id, name, starred, numbers: [ { number, kind, label? } ], channels[], direct[] }`.
  `kind` es `mobile`, `home`, `work` u `other`. `channels` son los canales
  donde el contacto tiene cuenta; `direct`, los que el celular puede usar
  sin tocar nada (un chat reciente con respuesta directa).
- **`msg.send`** manda `text` a `to` (un número) por `channel`. `delivery`:
  - `sent`: salió sin tocar el celular (SMS o respuesta directa del chat).
  - `opened`: el chat quedó listo en el celular con el texto escrito; falta
    tocar «Enviar» allá. Pasa con WhatsApp cuando no hay un chat reciente.

Errores de estas órdenes: `no_access` (falta un permiso en el celular),
`not_found` (la notificación ya no existe), `cannot_reply`, `unavailable`
(el canal no está instalado) y `failed`.

### Hub general (fase 2)

| Tipo | Dirección | Body |
|---|---|---|
| `clipboard.set` | ambos | `{ text }` |
| `file.offer` / `file.accept` | ambos | `{ name, size, sha256 }`; el archivo viaja en una segunda conexión TLS al mismo puerto |

## 10. Presencia BLE (opcional)

Solo para PCs con Bluetooth. Los datos siguen viajando por Wi-Fi.

- El celular emite un anuncio **no conectable**, en modo de bajo consumo, con
  *service data* del UUID de Kinlo: `token` de 8 bytes.
- `token = HMAC-SHA256(presenceKey, u64 big-endian floor(unix / 30))[0..8]`.
- `presenceKey` es una sola para el celular y llega a cada PC en `sys.welcome`.
  Al desvincular una PC, el celular la renueva y las demás la reciben en su
  siguiente sesión.
- El celular no programa alarmas para rotar el token: lo actualiza cada vez que
  despierta por un mensaje (cada latido, 10 s). Por eso:
  - **Token fresco:** el de la ventana actual o la anterior (±1 por desfase de
    reloj). Solo este mantiene viva la sesión.
  - **Token reconocido:** cualquier ventana de la última hora. Solo sirve para
    saber que el celular está cerca y **reintentar la conexión**, nunca para
    autorizar nada.
- En modo Wi-Fi + Bluetooth, la PC da 20 s desde que abre la sesión para ver un
  token fresco. Después cierra con `sys.bye { reason: "presence_lost" }` en
  cuanto el último token visto deja de ser fresco (entre 30 y 60 s sin ver uno
  nuevo), y no reintenta hasta reconocer el anuncio otra vez.

## 11. Versionado

- Un cambio incompatible sube `protocol`. El celular rechaza con
  `sys.bye { reason: "unsupported_version" }` lo que no entiende.
- Agregar tipos o campos opcionales no sube la versión. Los tipos desconocidos
  se responden con `sys.result { ok: false, error: "unknown_type" }` si traían
  `id` de orden, y se ignoran si eran eventos.
