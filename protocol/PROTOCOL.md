# Protocolo de Kinlo — v1 (borrador)

> Estado: **borrador**. Puede cambiar sin aviso hasta la primera versión del MVP.

Contrato entre `kinlo-android` (servidor) y `kinlo-desktop` (cliente). Cualquier
escritorio en cualquier lenguaje puede implementarlo con este documento.

## 1. Transporte

- **TCP + TLS 1.3 mutuo.** Cada lado usa un certificado autofirmado y fija la
  huella SHA-256 del otro, acordada en el emparejamiento.
- **Marcos:** cada mensaje es un entero sin signo de 4 bytes (big-endian) con la
  longitud, seguido de JSON en UTF-8. El tamaño máximo es 1 MiB; los archivos van
  por un canal aparte (`file.*`).
- **Latido:** `sys.ping` cada 10 s. Sin respuesta en 30 s, la conexión se da por
  perdida.

## 2. Sobre de los mensajes

```json
{ "v": 1, "id": "01J…", "type": "media.like", "body": { } }
```

| Campo | Descripción |
|---|---|
| `v` | Versión del protocolo |
| `id` | Identificador único del mensaje (ULID) |
| `type` | `<dominio>.<acción>` |
| `body` | Datos propios del tipo; puede ir vacío |

Respuesta a una orden:

```json
{ "v": 1, "id": "01J…", "type": "sys.result", "re": "<id de la orden>",
  "body": { "ok": false, "error": "spotify_unavailable" } }
```

Los eventos que el celular emite por iniciativa propia (por ejemplo,
`media.state`) no llevan `re`.

## 3. Tipos

### Sistema

| Tipo | Dirección | Body |
|---|---|---|
| `sys.hello` | PC → cel | `{ deviceId, name, os, appVersion }` |
| `sys.welcome` | cel → PC | `{ deviceId, name, capabilities: [] }` |
| `sys.ping` / `sys.pong` | ambos | `{}` |
| `sys.result` | ambos | `{ ok, error? }` |
| `sys.bye` | ambos | `{ reason }` (p. ej. `unpaired`, `left_network`) |

### Emparejamiento

| Tipo | Dirección | Body |
|---|---|---|
| `pair.request` | PC → cel | `{ proof }`: HMAC del secreto del QR sobre ambas huellas |
| `pair.accept` | cel → PC | `{ presenceKey }` |
| `pair.revoke` | ambos | `{}` |

### Música (Spotify)

| Tipo | Dirección | Body |
|---|---|---|
| `media.state` | cel → PC | `{ track: { uri, title, artists[], album, coverUrl, durationMs }, progressMs, isPlaying, isLiked, volume, device }` |
| `media.play` / `media.pause` / `media.next` / `media.previous` | PC → cel | `{}` |
| `media.seek` | PC → cel | `{ positionMs }` |
| `media.volume` | PC → cel | `{ percent }` |
| `media.like` / `media.unlike` | PC → cel | `{ uri? }` (sin `uri` = canción actual) |
| `media.playlists` | PC → cel | `{ offset, limit }` → respuesta `{ items[], total }` |
| `media.playContext` | PC → cel | `{ uri }` (playlist, álbum o artista) |
| `media.queue` | PC → cel | `{}` → respuesta `{ items[] }` |
| `media.enqueue` | PC → cel | `{ uri }` |
| `media.search` | PC → cel | `{ query, kinds[] }` → respuesta `{ tracks[], albums[], artists[], playlists[] }` |
| `media.addToPlaylist` | PC → cel | `{ playlistUri, uri? }` |

Las portadas viajan como URL del CDN de Spotify. Así la PC no necesita token
para mostrarlas.

### Hub general (fase 2)

| Tipo | Dirección | Body |
|---|---|---|
| `notif.new` | cel → PC | `{ key, app, title, text, canReply }` |
| `notif.dismiss` | ambos | `{ key }` |
| `notif.reply` | PC → cel | `{ key, text }` |
| `clipboard.set` | ambos | `{ text }` |
| `battery.state` | cel → PC | `{ percent, charging }` |
| `file.offer` / `file.accept` | ambos | `{ name, size, sha256 }` / `{ port }` |

## 4. Presencia BLE (opcional)

Solo para PCs con Bluetooth. Sin él, la presencia la dan la red permitida y los
latidos de `sys.ping`.

- UUID de servicio de 16 bytes, fijo para Kinlo (se define en la fase 1).
- Datos del servicio: `id_corto` (4 bytes, derivado de la huella del celular) y
  `token` (8 bytes, `HMAC-SHA256(presenceKey, floor(unix/30))`).
- La PC acepta la ventana actual y la anterior.

## 5. Versionado

- Un cambio incompatible sube `v`. El celular rechaza con `sys.bye`
  `{ reason: "unsupported_version" }` las versiones que no entiende.
- Agregar tipos o campos opcionales no sube `v`. Los tipos desconocidos se
  responden con `sys.result { ok: false, error: "unknown_type" }`.
