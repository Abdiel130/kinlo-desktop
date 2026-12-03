# Arquitectura de Kinlo

Kinlo une un celular Android con PCs Windows y Linux. Tiene dos piezas, cada una
en su propio repositorio:

| Pieza | Repositorio | Tecnología |
|---|---|---|
| App del celular | `kinlo-android` | Kotlin + Jetpack Compose |
| Hub de escritorio | `kinlo-desktop` (este) | Rust + Slint, un solo binario |

El protocolo que hablan entre sí se define en [`protocol/PROTOCOL.md`](../protocol/PROTOCOL.md)
y vive en este repositorio.

## 1. Principios que no se negocian

1. **Solo funciona con el celular cerca.** Sin presencia física del celular, la PC
   no puede hacer nada: ni ver, ni controlar, ni reconectar.
2. **El Bluetooth es opcional.** Emparejamiento, descubrimiento, sincronización y
   envío de datos funcionan **solo con Wi-Fi**. Si la PC tiene Bluetooth, se usa
   como capa extra de presencia; si no lo tiene, no falta nada.
3. **Solo red local.** No hay servidores en internet, cuentas ni relays.
4. **Las credenciales viven solo en el celular.** El token de Spotify nunca sale
   del celular. La PC muestra estado y manda órdenes; nada más.
5. **Emparejamiento explícito y revocable** desde cualquiera de los dos lados.
6. **Un solo archivo para instalar en la PC.** Sin instalador, sin permisos de
   administrador y sin abrir puertos en el firewall.

## 2. Roles: el celular es el servidor

```
            BLE, opcional (presencia extra)
  [Celular] ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~> [PC]
  servidor  <================================  cliente
            TLS mutuo con certificados fijados
            (Wi-Fi, misma red local)

  [Celular] --(Spotify Web API, token propio)--> Spotify
```

- El **celular escucha** (TLS sobre TCP, puerto aleatorio) y se anuncia por mDNS
  y por BLE.
- La **PC solo hace conexiones salientes**. En la PC del trabajo (Windows
  Enterprise) no hay que abrir puertos ni pedir permisos de administrador.
- El celular solo abre su servidor cuando está en una **red Wi-Fi permitida**
  (lista de SSID de casa y de la oficina).

## 3. Presencia: "solo si el celular está cerca"

Es la regla central. La PC elige el modo automáticamente según su hardware, y
puedes forzarlo por cada PC emparejada.

### Modo Wi-Fi (base, siempre disponible)

No necesita Bluetooth. La presencia se demuestra con la propia red:

- El celular solo abre su servidor en **redes Wi-Fi permitidas** (SSID de casa y
  de la oficina).
- **Más estricto, opcional:** permitir solo ciertos **puntos de acceso**
  (BSSID), por ejemplo el del piso de tu escritorio. En otra zona del edificio,
  aunque sea la misma red, el celular no se deja ver.
- La sesión vive mientras el celular responde a los latidos (`sys.ping`). Si
  sales de la red o del punto de acceso, la PC pierde la conexión en 30 s como
  máximo y borra de memoria el estado mostrado.

### Modo Bluetooth (capa extra, si la PC tiene Bluetooth)

Se **suma** al modo Wi-Fi; no lo reemplaza. Los datos siguen viajando por Wi-Fi.

- El celular emite un anuncio BLE con un **token de presencia**:
  `HMAC-SHA256(llave_presencia, ventana_30s)` recortado a 8 bytes. La
  `llave_presencia` se acuerda en el emparejamiento.
- La PC acepta el token de la ventana actual o de la anterior. Un tercero no
  puede falsificarlo, y copiar un anuncio viejo no sirve.
- **Sin un token válido en 20 s**, la PC cierra la sesión aunque el Wi-Fi siga
  conectado: el alcance del Bluetooth (unos metros) es más corto que el de la
  red.
- Opcionalmente, un umbral de RSSI para exigir que el celular esté "muy cerca".

| PC | Modo por defecto |
|---|---|
| Con Bluetooth | Wi-Fi + Bluetooth |
| Sin Bluetooth o bloqueado por TI | Wi-Fi (con BSSID recomendado) |

## 4. Descubrimiento

En orden, y todos menos el último funcionan sin Bluetooth:

1. Última IP y puerto conocidos del celular, guardados en la PC.
2. mDNS / DNS-SD: servicio `_kinlo._tcp.local`.
3. Difusión UDP en la red local, como hace KDE Connect, por si mDNS está
   bloqueado.
4. Dirección escrita a mano en la PC (el celular muestra su IP y puerto).
5. Solo si la PC tiene Bluetooth: una característica GATT entrega la IP y el
   puerto **cifrados con la llave del emparejamiento**.

## 5. Emparejamiento

Funciona solo con Wi-Fi: la PC muestra un QR y el celular lo lee con la cámara.

1. En la PC: «Emparejar celular». La PC genera su certificado autofirmado (si no
   lo tiene) y muestra un **QR** con su huella de certificado y un secreto de un
   solo uso de corta duración.
2. En el celular: «Agregar PC» escanea el QR.
3. La PC encuentra al celular (mDNS o BLE) y abre TLS. El primer mensaje prueba
   que conoce el secreto. El celular responde con la huella de su propio
   certificado y la `llave_presencia`.
4. Ambos guardan la huella del otro: **certificado fijado**. Desde ahí, cualquier
   certificado distinto se rechaza.
5. Opcional por PC: pedir confirmación en el celular en cada conexión.

## 6. Escritorio: piezas del binario

Un solo ejecutable `kinlo` (`kinlo.exe` en Windows) con:

| Módulo | Qué hace | Crates candidatos |
|---|---|---|
| UI | Ventana principal: reproductor, playlists, cola, búsqueda | `slint` |
| Bandeja | Ícono, menú rápido y "me gusta" | `tray-icon` |
| Transporte | Cliente TLS mutuo con certificado fijado | `tokio`, `rustls`, `rcgen` |
| Descubrimiento | mDNS | `mdns-sd` |
| Presencia | Escaneo BLE y validación del token | `btleplug`, `hmac`, `sha2` |
| CLI / IPC | `kinlo like`, `kinlo next`… hablan con la instancia abierta | `clap`, `interprocess` |
| Notificaciones | Notificaciones nativas del sistema | `notify-rust` |
| Datos | Configuración y dispositivos emparejados | `serde`, `directories` |

**Atajos globales:** en lugar de capturar teclas (algo frágil en Wayland), se
asignan desde KDE o Windows al comando `kinlo like`, `kinlo next`, etc. La
instancia abierta recibe la orden por IPC local.

**Distribución:**

- **Windows:** `kinlo.exe` portable, autocontenido.
- **Linux:** binario único (`kinlo`) y además una AppImage. Usa las bibliotecas
  gráficas que ya trae cualquier escritorio: fontconfig, xkbcommon y
  Wayland/X11.
- Compilación para ambos sistemas desde CI (GitHub Actions) al crear un tag.

## 7. Android: piezas de la app

| Pieza | API de Android |
|---|---|
| Servicio en primer plano (`connectedDevice`) | Mantiene servidor, BLE y Spotify vivos |
| Servidor TLS | `SSLServerSocket` con llave en Android Keystore |
| mDNS | `NsdManager` |
| Presencia | `BluetoothLeAdvertiser` |
| Spotify | Web API con OAuth PKCE; token en Keystore |
| Notificaciones / WhatsApp lite | `NotificationListenerService` + `RemoteInput` |
| Redes permitidas | `ConnectivityManager` + SSID actual |

## 8. Riesgos abiertos

- **Red de la oficina:** si hay aislamiento entre clientes (client isolation),
  **no hay conexión LAN posible**. La salida sería el modo solo Bluetooth
  (fase 3), que requiere que esa PC tenga Bluetooth. Si solo se bloquea mDNS, la
  difusión UDP o la IP manual lo resuelven.
- **Bluetooth en la PC del trabajo:** puede no existir o estar bloqueado. En ese
  caso queda el modo Wi-Fi, idealmente con BSSID.
- **Spotify Web API:** Spotify ha restringido las apps nuevas en modo
  desarrollo. Hay que verificar qué permite hoy la app ya registrada.
- **Batería de Android:** el servicio necesita quedar exento de la optimización
  de batería.
