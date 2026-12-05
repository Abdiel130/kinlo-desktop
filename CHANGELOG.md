# Changelog

Todos los cambios notables en este proyecto serán documentados en este archivo.

El formato está basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/),
y este proyecto se adhiere a [Semantic Versioning](https://semver.org/lang/es/).

## [Unreleased]

En Windows, la PC ya distingue al instante un celular con Kinlo cerrado de
uno que no está en la red, en vez de esperar y decir que no lo encontró.
Para quien contribuye, revisar un cambio antes de abrir el PR es un solo
comando que hace exactamente lo mismo que CI, y CI tarda varias veces
menos, así que los PRs ya no se quedan horas esperando ni fallan por
sorpresa.

### Added
- **Una sola revisión antes del PR**: `./scripts/check.sh` corre formato,
  clippy, pruebas y la sintaxis de los scripts, igual que CI. Si pasa en tu
  equipo, pasa en el PR; solo lo exclusivo de Windows se revisa allá.

### Changed
- **CI mucho más rápido**: las revisiones de cada PR compilan sin optimizar
  y sin símbolos de depuración, con las mismas pruebas y las mismas
  aserciones. Además, la caché se guarda aunque una corrida falle, así que
  el siguiente push no vuelve a empezar de cero.
- **Checks con nombres estables**: los checks se llaman «Linux» y
  «Windows» sin importar la versión del runner, para que un cambio de
  imagen no deje los PRs sin poder integrarse. Se sigue compilando para
  Ubuntu 22.04+, Debian 12+ y Windows 10+.

### Fixed
- **Celular con Kinlo cerrado en Windows**: Windows reintentaba la
  conexión aunque el celular la rechazara, se agotaba la espera y la
  ventana decía que no lo encontraba. Ahora el rechazo se nota al instante
  y el aviso es el correcto.
- **Listado de licencias en Windows**: las pruebas ya no fallan sin motivo
  cuando Git cambia los saltos de línea de `Cargo.lock` al descargar el
  código en Windows.

## [0.1.0] - 2026-12-03

Kinlo escritorio ya se une con tu celular. La PC muestra un código de un
solo uso; lo escaneas con la app de Android y quedan vinculados, sin
cuentas, sin contraseñas y sin salir de tu red. Desde entonces la PC busca
a tu celular sola, se conecta cifrada y sabe si estás cerca. La ventana
estrena la identidad visual «Latido», compartida con Android: abre con una
animación de arranque y tiene una pantalla «Acerca de» que explica qué es
Kinlo y da crédito a todo lo que lo hace posible.

### Added
- **Vincular con un código**: la PC muestra un QR que cambia solo cada poco
  tiempo. Al escanearlo, los dos equipos se verifican entre sí y la
  conexión queda cifrada con TLS 1.3. Esta PC nunca guarda contraseñas ni
  tokens.
- **Identidad propia de la PC**: cada PC tiene una huella única que tu
  celular reconoce. Si cambia sin que la hayas desvinculado, el celular no
  se conecta.
- **Reconexión automática**: la PC encuentra sola a tus celulares
  vinculados en la red local y muestra en todo momento si está buscando,
  conectando o conectada. Si no aparece, puedes buscar en toda la red.
- **Saber que estás cerca**: cada celular elige cómo comprobarlo, por Wi-Fi,
  por Bluetooth o con el código en cada sesión. Con Bluetooth, la sesión se
  cierra en cuanto te alejas aunque sigas en la red.
- **Celulares vinculados y sus ajustes**: ves tus celulares, cambias sus
  ajustes uno por uno y puedes desvincular cualquiera.
- **Avisos claros**: si falta red, si el celular pide el código, si debe
  acercarse o si alguno de los dos necesita actualizarse, la ventana dice
  qué hacer.
- **Arranque animado**: al abrir, los dos anillos de Kinlo llegan desde los
  lados, se unen con un latido y la tinta se recoge en la Isla para dejarte
  en la pantalla. Dura poco más de dos segundos y un clic lo salta.
- **Pantalla «Acerca de»**: se abre desde el botón junto a la Isla con la
  misma expansión que el resto de la app, y se cierra con Escape. Cuenta qué
  es Kinlo y sus principios, y trae tres pestañas:
  - **Esta PC**: versión, protocolo, sistema, redes, con qué se compiló,
    dónde guarda sus datos y la huella de la PC, con un botón para copiar
    todo al reportar un problema.
  - **Créditos**: Slint, Rust, Tokio, rustls, btleplug y las fuentes, entre
    otros, con lo que aporta cada uno.
  - **Licencias**: un buscador con la licencia y el texto completo de cada
    uno de los más de 300 componentes que viajan dentro del programa,
    incluida la biblioteca estándar de Rust, libdbus y las fuentes.
- **Avisos legales completos**: el copyright, que Kinlo se ofrece sin
  garantía, el texto íntegro de la GPL v3 y el enlace al código fuente están
  siempre a dos clics, como pide la licencia.
- **Licencias documentadas**: una guía explica por qué Kinlo sigue bajo GPL
  v3, cómo cumple con lo que usa y qué reglas de Spotify seguirá la música.

### Changed
- **Identidad visual «Latido»**: colores, tipografías, íconos y animaciones
  propios, con una Isla arriba que muestra el estado del enlace.
- **Ventana sin Qt**: Kinlo ya no puede terminar enlazado a Qt aunque la PC
  donde se compila lo tenga instalado. Siempre dibuja igual, con su propio
  motor, y no depende de bibliotecas de Qt en el sistema.
- **Spotify como control remoto**: el plan de la música queda acotado a lo
  que hace Spotify en el auto: reproducir, elegir playlist, la cola, la
  búsqueda y «me gusta». Crear y editar playlists se queda en la app de
  Spotify.
- **Protocolo y arquitectura al día**: la documentación describe cómo se
  vinculan, se encuentran y se comprueban la PC y el celular.

## [0.0.2] - 2026-12-02

Kinlo escritorio deja claro en qué PCs funciona y llegará más fácil de usar
en Linux. El binario de Linux ahora corre también en distribuciones que no
son las más nuevas, como Ubuntu 22.04 y Debian 12, y viene listo para
abrirse sin pasos extra. La documentación explica qué sistemas son
compatibles y cómo se publica cada versión.

### Added
- **Sistemas compatibles a la vista**: el README indica que Kinlo corre en
  Windows 10 u 11, en Ubuntu 22.04 o superior y en Debian 12 o superior, y
  que el celular necesita Android 12 o superior.
- **Guía para publicar versiones**: la guía para contribuir explica cómo se
  libera una versión, qué archivos se publican y que las versiones 0.x se
  prueban pero todavía no se publican.

### Changed
- **Linux compatible con más distribuciones**: el binario se compila sobre
  una base más antigua, así que ya no exige el sistema más reciente y abre
  en Ubuntu 22.04+ y Debian 12+. Las pruebas automáticas corren en ese mismo
  sistema para revisar exactamente lo que se publica.
- **Linux listo para ejecutar**: el binario se entrega en un `.tar.gz` que
  conserva el permiso de ejecución; basta con descomprimirlo y abrir
  `./kinlo`, sin tener que darle permisos a mano.
- **Releases más estrictos**: antes de publicar una versión también se
  revisa el formato del código, igual que en cada cambio.

## [0.0.1] - 2026-12-02

Primera versión de Kinlo para escritorio: la base sobre la que se construirá
el hub que conecta tu PC con Windows o Linux con tu celular Android, solo en
tu red local y solo mientras el celular está cerca. Por ahora es una ventana
que espera a tu celular; ya quedaron definidos la arquitectura, el protocolo
entre los dos dispositivos y el plan de trabajo. Es software libre bajo la
GPL v3 y está listo para recibir aportes.

### Added
- **Ventana de Kinlo**: un solo ejecutable para Windows y Linux, sin
  instalador ni permisos de administrador, que muestra que está buscando tu
  celular cerca.
- **Arquitectura y protocolo documentados**: cómo se emparejan la PC y el
  celular, cómo se comprueba que el celular está cerca y qué se dicen entre
  ellos, con el token de Spotify viviendo solo en el celular.
- **Roadmap**: las fases del proyecto, desde las pruebas de red y Bluetooth
  hasta el control completo de Spotify y el hub de notificaciones,
  portapapeles y archivos.
- **Guías de comunidad**: guía para contribuir, acuerdo de contribución
  (CLA), código de conducta y política de seguridad con reportes privados por
  GitHub.
- **Pruebas automáticas**: cada cambio se revisa con formato, lint y pruebas
  en Windows y Linux.
- **Releases desde la 1.0**: al etiquetar una versión se verifica, se prueba
  y se compila para Windows y Linux; las versiones 0.x no se publican, y a
  partir de la 1.0 se publican solas con sus sumas de verificación y estas
  notas.

