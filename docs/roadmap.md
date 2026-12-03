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
      `playlist-read-private`, `playlist-modify-private`, `playlist-modify-public`.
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
- [ ] Canción actual con portada, progreso, controles, seek y volumen.
- [ ] **Me gusta / quitar me gusta.**
- [ ] Playlists: verlas y ponerlas a sonar.
- [ ] Cola: verla y agregar canciones.
- [ ] Búsqueda y reproducción.
- [ ] Ícono en la bandeja y comandos `kinlo like|next|prev|play-pause`.
- [ ] Binarios de Windows y Linux generados en CI.

## Fase 2 — Hub general

- [ ] Notificaciones del celular en la PC, con filtro por app.
- [ ] Portapapeles compartido (manual o automático).
- [ ] Envío de archivos en ambas direcciones.
- [ ] Batería y estado del celular.
- [ ] Descubrimiento de respaldo por BLE GATT (PCs con Bluetooth).

## Fase 3 — Extras

- [ ] WhatsApp lite: ver mensajes y responder con la respuesta rápida.
- [ ] "Moods": accesos rápidos a playlists favoritas.
- [ ] Agregar la canción actual a una playlist específica.
- [ ] Comandos remotos: bloquear la PC, silenciar.
- [ ] Modo solo Bluetooth (control básico sin Wi-Fi compartido).
- [ ] Confirmación en el celular en cada conexión, por PC.

## Plan B

KDE Connect es open source: si el proyecto se vuelve demasiado grande, se puede
escribir un plugin o fork que agregue "me gusta" y playlists por la Spotify Web
API.
