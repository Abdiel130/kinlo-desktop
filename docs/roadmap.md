# Roadmap de Kinlo

> Nació de la idea documentada el 2026-11-11 y se aterrizó el 2026-12-01: nombre,
> repositorios y tecnología decididos. El detalle técnico está en
> [architecture.md](architecture.md).

## Motivación

KDE Connect sincroniza el celular con Windows y Linux, pero en música solo da
control genérico: no permite dar "me gusta", cambiar de playlist ni manejar la
cola. Además, en la PC del trabajo no quiero Spotify abierto ni nada que funcione
por internet. Kinlo es un hub propio que **solo funciona en la red local y con el
celular físicamente cerca**.

## Decisiones tomadas

| Tema | Decisión |
|---|---|
| Nombre | **Kinlo** (binario `kinlo`) |
| Repositorios | `kinlo-android` y `kinlo-desktop`, clonados juntos en `Kinlo/` |
| Android | Kotlin + Jetpack Compose |
| Escritorio | Rust + Slint, un solo ejecutable para Windows y Linux |
| Roles | Celular = servidor; PC = cliente (sin abrir puertos en la PC) |
| Presencia | Wi-Fi siempre (SSID/BSSID permitidos); BLE como capa extra si la PC lo tiene |
| Bluetooth | Opcional en todo: emparejar, sincronizar y enviar datos funciona solo con Wi-Fi |
| Credenciales | El token de Spotify vive solo en el celular |
| WhatsApp | Solo "lite" por notificaciones; nada de librerías no oficiales |

## Fase 0 — Pruebas rápidas (antes de escribir funcionalidades)

- [ ] **Red de la oficina:** comprobar que el celular y la PC se ven (sin client
      isolation) y si pasa mDNS. Es el riesgo más grande.
- [ ] **Bluetooth de la PC del trabajo:** ¿está habilitado? ¿lo permite TI?
- [ ] **Windows Enterprise:** ¿deja ejecutar un `.exe` portable desde la carpeta
      del usuario (AppLocker / SmartScreen)?
- [ ] **Spotify Developer:** revisar la app registrada, su modo y los scopes:
      `user-read-playback-state`, `user-modify-playback-state`,
      `user-read-currently-playing`, `user-library-read`, `user-library-modify`,
      `playlist-read-private` y, para agregar a una playlist,
      `playlist-modify-public` y `playlist-modify-private`. Fuera de eso, no crea ni
      edita playlists (ver «Alcance» en [licensing.md](licensing.md)).
- [ ] Prototipo mínimo: `btleplug` en Windows y Linux detecta un anuncio BLE del
      celular.

## Fase 1 — MVP de música

- [ ] Emparejamiento por QR con certificados fijados.
- [ ] Servidor TLS en Android dentro de un servicio en primer plano, con lista de
      redes Wi-Fi permitidas.
- [ ] Presencia por Wi-Fi: SSID y BSSID permitidos, con latidos.
- [ ] Presencia BLE como capa extra cuando la PC tiene Bluetooth.
- [ ] Descubrimiento: última IP, mDNS, difusión UDP e IP manual.
- [ ] Login de Spotify (PKCE) en el celular.
- [x] Canción actual con portada, progreso, controles, seek y volumen. Llegó
      sin Spotify, desde la sesión de medios de Android: sirve con cualquier
      app que esté sonando.
- [ ] **Me gusta / quitar me gusta** (solo en «Tus me gusta»).
- [ ] Playlists: verlas, ponerlas a sonar y agregarles la canción actual, sin
      crearlas, renombrarlas ni reordenarlas.
- [ ] Cola: verla y agregar canciones.
- [ ] Búsqueda y reproducción.
- [ ] Ícono en la bandeja y comandos `kinlo like|next|prev|play-pause`.
- [ ] Binarios de Windows y Linux generados en CI.

## Reproductor completo

El reproductor flotante crece al centro del tablero con un clic y suma
herramientas para lo que suena, sin navegar. No es la sección de Spotify:
funciona con cualquier app. Plan completo en [full-player.md](full-player.md).

- [x] Extraer las piezas del flotante a componentes y motores compartidos,
      sin cambios visibles.
- [x] Abrir y cerrar: crece desde el flotante con la portada en grande y el
      degradado de sus colores; vuelve con ESC.
- [x] Acciones rápidas de cualquier app: las propias de la app, aleatorio,
      repetir, saltos de 15/30 s, velocidad, temporizador para pausar,
      copiar, abrir en el celular, salida de audio y atajos de teclado.
- [x] Modo letra con seguimiento en la columna izquierda, solo bajo demanda
      (nada se descarga sin el panel abierto): LRCLIB desde el
      celular; si no está sincronizada, avance proporcional.
- [x] Investigar Musixmatch como respaldo de letras sincronizadas: plan sin
      costo, términos y atribución (descartado; ver [full-player.md](full-player.md)).
- [x] «Sigue» (próximas de la cola) y cambiar entre apps con sesión.
- [ ] Con Spotify: agregar a playlist, su cola en «Sigue», «Buscar en
      Spotify» y atribución.

## Fase 2 — Hub general

- [x] Notificaciones del celular en la PC: las mismas que tiene el celular,
      avisos del sistema solo para lo nuevo y nada visible sin sesión.
- [x] «Mensajes»: responder chats desde la PC y escribir a cualquier contacto
      por SMS, WhatsApp, Telegram o Signal, eligiendo el canal al enviar.
- [ ] Filtro de notificaciones por app.
- [ ] Portapapeles compartido (manual o automático).
- [ ] Envío de archivos en ambas direcciones.
- [ ] Batería y estado del celular.
- [ ] Accesos rápidos desde la PC: modo de sonido, No molestar y hacer sonar el
      celular para encontrarlo.
- [ ] Fotos recientes de la cámara y mandar un enlace o texto para abrirlo en
      el celular.
- [ ] Llamadas: aviso en la Isla, contestar y ver las recientes.
- [ ] Descubrimiento de respaldo por BLE GATT (PCs con Bluetooth).

## Fase 3 — Extras

- [x] WhatsApp lite: ver mensajes y responder con la respuesta rápida (llegó
      en la fase 2, con «Mensajes»).
- [ ] "Moods": accesos rápidos a playlists favoritas.
- [ ] Comandos remotos: bloquear la PC, silenciar.
- [ ] «Al llegar o irte»: qué hace la PC según estés cerca (bloquearse al
      alejarte, pausar la música, poner No molestar).
- [ ] Control remoto: el celular como mouse, teclado y presentador.
- [ ] Modo solo Bluetooth (control básico sin Wi-Fi compartido).
- [ ] Confirmación en el celular en cada conexión, por PC.

## Antes de la versión final

- [x] Escritorio: pantalla «Acerca de» con avisos legales, `AboutSlint` y el
      listado de licencias de terceros embebido.
- [x] Android: pantalla «Acerca de» con avisos legales, créditos y licencias
      de terceros generadas desde Gradle.
- [x] Términos y marca de Spotify revisados. Detalle en
      [licensing.md](licensing.md).
- [ ] Decidir cómo obtiene cada persona su Client ID de Spotify: el modo
      desarrollo admite 5 usuarios y la cuota extendida solo se da a empresas.

## Plan B

KDE Connect es open source: si el proyecto se vuelve demasiado grande, se puede
escribir un plugin o fork que agregue "me gusta" y playlists por la Spotify Web
API.
