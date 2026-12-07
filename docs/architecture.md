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
            TLS 1.3 mutuo con certificados fijados
            (Wi-Fi, misma red local)

  [Celular] --(Spotify Web API, token propio)--> Spotify
```

- El **celular escucha** en el puerto TCP 47820 (o uno aleatorio si está
  ocupado), solo en su interfaz Wi-Fi, y responde sondeos UDP en el 47820.
- La **PC solo hace conexiones salientes**. En la PC del trabajo (Windows
  Enterprise) no hay que abrir puertos ni pedir permisos de administrador.
- El celular solo abre su servidor en una **red Wi-Fi permitida para alguna de
  sus PCs**, o mientras se escanea un QR.
- **Varios dispositivos:** un celular atiende a varias PCs a la vez y una PC
  puede tener varios celulares. En Android la primera pantalla es la lista de
  PCs; en escritorio la interfaz se centra en un celular activo con un selector
  arriba.

## 3. Presencia: "solo si el celular está cerca"

Es la regla central. La PC elige el modo automáticamente según su hardware, y
puedes forzarlo por cada PC emparejada.

### Modo Wi-Fi (base, siempre disponible)

No necesita Bluetooth. La presencia se demuestra con la propia red:

- Cada PC tiene en el celular su **lista de redes Wi-Fi permitidas** (SSID). La
  red donde se vinculó se agrega sola; la PC de la oficina solo se conecta en la
  red de la oficina. Nunca hay una lista global.
- **Más estricto, opcional:** fijar además el **punto de acceso** (BSSID), por
  ejemplo el del piso de tu escritorio.
- Leer el nombre del Wi-Fi exige el permiso de **ubicación** (incluida en segundo
  plano) y la ubicación encendida. Sin él, el celular no puede saber dónde está y
  solo acepta sesiones abiertas escaneando el QR.
- La sesión vive mientras el celular responde a los latidos (`sys.ping`). Si
  sales de la red o del punto de acceso, la PC pierde la conexión en 30 s como
  máximo y borra de memoria el estado mostrado.

### Modo Bluetooth (capa extra, si la PC tiene Bluetooth)

Se **suma** al modo Wi-Fi; no lo reemplaza. Los datos siguen viajando por Wi-Fi.

- El celular emite un anuncio BLE de bajo consumo con un **token de presencia**:
  `HMAC-SHA256(llave_presencia, ventana_30s)` recortado a 8 bytes. La
  `llave_presencia` es del celular y cada PC vinculada la recibe al conectarse.
- El token se renueva cuando el celular despierta por un latido: sin alarmas ni
  wakelocks propios.
- La PC acepta el token de la ventana actual o de la anterior. Un tercero no
  puede falsificarlo, y copiar un anuncio viejo no sirve.
- **Sin un token fresco** (20 s al abrir la sesión; después, entre 30 y 60 s sin
  ver uno nuevo), la PC cierra la sesión aunque el Wi-Fi siga conectado, y no
  reintenta hasta volver a ver el anuncio del celular: el alcance del Bluetooth
  (unos metros) es más corto que el de la red.

El modo es un ajuste **de cada celular en la PC**:

| Modo | Comportamiento |
|---|---|
| Automático (por defecto) | Wi-Fi + Bluetooth si la PC tiene Bluetooth y el celular lo emite; si no, Wi-Fi |
| Wi-Fi | Solo red y latidos |
| Wi-Fi + Bluetooth | Exige el token BLE siempre; sin él no hay sesión |

## 4. Descubrimiento

En orden, y ninguno necesita Bluetooth ni abrir puertos en la PC:

1. **Última IP y puerto** conocidos del celular, guardados en la PC.
2. **Sondeo UDP** por difusión en cada interfaz; el celular responde por
   unicast, que el firewall de Windows deja pasar como respuesta.
3. **Barrido de la subred** como último recurso (ajuste por celular, activado
   por defecto): un solo puerto, máximo 1024 IPs y como mucho cada 3 minutos.
4. Con Bluetooth, reconocer el anuncio del celular dispara un reintento
   inmediato.

Se descartó mDNS en la PC: escuchar el puerto 5353 en Windows exige una regla de
firewall, justo lo que Kinlo promete no pedir. El detalle de los paquetes está en
[PROTOCOL.md](../protocol/PROTOCOL.md#7-descubrimiento).

## 5. Emparejamiento y reconexión

Funciona solo con Wi-Fi: la PC muestra un QR y el celular lo lee con la cámara.

1. En la PC: «Vincular celular». La PC muestra un **QR** con la huella de su
   certificado y un secreto de un solo uso que vive 60 s.
2. En el celular: «Agregar PC» escanea el QR. Durante 60 s solo acepta esa
   huella.
3. La PC encuentra al celular (§4) y abre TLS. Los dos prueban que conocen el
   secreto con un HMAC atado a ambas huellas: un intermediario no puede pasar.
4. Ambos guardan la huella del otro: **certificado fijado**. Desde ahí, cualquier
   certificado distinto se rechaza.

**Reconexión, por PC (en el celular):**

| Ajuste | Comportamiento |
|---|---|
| Automática (por defecto) | En una red permitida, la PC se reconecta sola, sin QR |
| Pedir QR | Cada sesión exige escanear el código de la PC otra vez |

Con «Pedir QR», el celular no abre su puerto por esa PC: solo lo abre si otra
PC tiene permitida la red o si hay un QR recién escaneado. La PC lo sabe por el
último `sys.welcome` y no lo busca: se queda en «pide código» hasta que el
usuario muestre el código o pida reintentar.

## 6. Escritorio: piezas del binario

Un solo ejecutable `kinlo` (`kinlo.exe` en Windows) con:

| Módulo | Qué hace | Crates candidatos |
|---|---|---|
| UI | Ventana principal: reproductor, playlists, cola, búsqueda | `slint` |
| Bandeja | Ícono, menú rápido y "me gusta" | `tray-icon` |
| Transporte | Cliente TLS 1.3 mutuo con certificado fijado | `tokio`, `rustls` (ring), `rcgen` |
| Descubrimiento | Última IP, sondeo UDP y barrido de subred | `tokio`, `if-addrs` |
| Presencia | Escaneo BLE y validación del token | `btleplug`, `hmac`, `sha2` |
| Enlace | Sesión, latidos, reconexión y órdenes por celular | `tokio` |
| CLI / IPC | `kinlo like`, `kinlo next`… hablan con la instancia abierta | `clap`, `interprocess` |
| Notificaciones | Bandeja de cada celular y avisos del sistema: freedesktop por D-Bus en Linux (respuesta en el aviso en KDE), centro de notificaciones de Windows | `dbus`, `windows`, `png` |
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
| Descubrimiento | Socket UDP que responde sondeos de sus PCs |
| Presencia | `BluetoothLeAdvertiser` en bajo consumo |
| Escaneo del QR | CameraX + ZXing |
| Spotify | Web API con OAuth PKCE; token en Keystore |
| Notificaciones / WhatsApp lite | `NotificationListenerService` + `RemoteInput` |
| Mensajes nuevos | `ContactsContract`, `SmsManager`, intents de cada app |
| Redes permitidas | `ConnectivityManager` + SSID/BSSID del Wi-Fi actual |

## 8. Riesgos abiertos

- **Red de la oficina:** si hay aislamiento entre clientes (client isolation),
  **no hay conexión LAN posible**. La salida sería el modo solo Bluetooth
  (fase 3), que requiere que esa PC tenga Bluetooth. Si solo se bloquea la
  difusión, la última IP y el barrido de subred lo resuelven.
- **Bluetooth en la PC del trabajo:** puede no existir o estar bloqueado. En ese
  caso queda el modo Wi-Fi, idealmente con BSSID.
- **Spotify Web API:** Spotify ha restringido las apps nuevas en modo
  desarrollo. Hay que verificar qué permite hoy la app ya registrada.
- **Batería de Android:** un servicio en primer plano conserva la red en Doze,
  así que no hace falta pedir la exención de optimización de batería. Si algún
  fabricante lo mata igual, se agregará esa petición.

## 9. Decisiones de comunicación

### ¿Celular servidor o cliente? Servidor, y no cuesta batería extra

En reposo, un socket que escucha no consume nada: el radio Wi-Fi ya despierta
para los *beacons* del punto de acceso y el CPU solo se levanta cuando llega un
paquete para el celular. Lo que sí gasta es **despertar por cuenta propia**:
alarmas, wakelocks, escuchar multicast. Por eso:

- **La PC manda los latidos** y el celular solo responde. El celular no programa
  ni un temporizador; detecta conexiones muertas con el tiempo de espera de la
  lectura (45 s), que no despierta a nadie.
- **Nada de multicast en el celular.** El descubrimiento usa unicast (última IP
  y barrido), y la difusión UDP solo se atiende mientras hay un QR en curso o
  la pantalla está encendida.
- **BLE en modo de bajo consumo** y renovado al ritmo de los latidos.

Si el celular fuera cliente, tendría que buscar a la PC él mismo (escaneos y
reintentos periódicos: eso sí gasta), y la PC tendría que abrir un puerto, cosa
que en Windows Enterprise pide administrador. Ser servidor es mejor en los dos
lados.

### TCP + TLS 1.3, no QUIC ni WebSocket

- **TLS 1.3** viene en Android (Conscrypt) sin dependencias, firma con la llave
  del Keystore y en escritorio es `rustls`: probado, auditado y sin OpenSSL.
- **QUIC** aportaría migración de conexión y flujos múltiples, pero obliga a
  meter una biblioteca nativa en Android, el UDP se bloquea más en redes
  corporativas y la reconexión de TLS 1.3 en LAN tarda milisegundos.
- **JSON con prefijo de longitud** en lugar de un formato binario: los mensajes
  son de cientos de bytes y pocos por minuto. El costo está en despertar el
  radio, no en los bytes, y JSON permite que cualquiera implemente el protocolo.

### Consumo en escritorio

Toda la red corre en **un solo hilo** con un runtime `tokio` de un hilo,
separado del de la UI. En reposo hay un latido cada 10 s por celular y, si hay
Bluetooth, un escaneo BLE pasivo filtrado por el UUID de Kinlo.

Los avisos del sistema tienen su propio hilo, dormido hasta que hay algo que
mostrar o retirar; en Linux, otro más espera bloqueado los clics y respuestas.
Las imágenes del celular (íconos y fotos de 64 px) se decodifican una sola vez
en el hilo de red y la UI las convierte una sola vez para Slint.

### Notificaciones: el celular manda, la PC refleja

- El celular comparte solo lo que se puede descartar (nada fijo ni de Kinlo) y
  manda una foto completa al conectar y luego solo cambios. Cada notificación
  viaja con cuánto hace que llegó (`ageMs`), así no importa si los relojes no
  coinciden.
- Solo avisa (`alert`) lo que el celular avisó con sonido o vibración, y nunca
  dos veces lo mismo; la PC además recuerda, mientras está abierta, qué ya avisó.
  Reconectar muestra todo otra vez sin volver a avisar nada.
- Al perder la sesión, la PC borra todo de memoria y retira sus avisos del
  sistema. Al cerrar Kinlo también, y si se cerró de golpe, lo que quedó se
  retira al volver a abrir (Windows por su historial; Linux por los números
  anotados en la carpeta de la sesión, sin contenido).
- Con la ventana al frente basta la Isla: no se duplica con un aviso del
  sistema.
