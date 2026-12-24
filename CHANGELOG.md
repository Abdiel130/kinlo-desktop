# Changelog

Todos los cambios notables en este proyecto serán documentados en este archivo.

El formato está basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/),
y este proyecto se adhiere a [Semantic Versioning](https://semver.org/lang/es/).

## [Unreleased]

Ahora las fotos y stickers que te mandan por chat se ven directo en la
PC, tanto en el aviso de la notificación como en la conversación de
Mensajes. Con un clic abres cualquier foto en grande sin tocar el celular,
y Kinlo solo pide cada imagen cuando de verdad la va a mostrar.

### Added
- **Fotos y stickers en las notificaciones**: al expandir un aviso de chat
  aparece la vista previa de la foto o el sticker más reciente, y las
  notificaciones que traen una imagen propia también la muestran.
- **Imágenes dentro del chat**: en Mensajes, las fotos aparecen enmarcadas
  dentro del globo junto con su pie de foto, y los stickers flotan limpios
  sin caja, como en el celular. Los mensajes que solo traen una imagen ya
  no se pierden.
- **Visor ampliado**: un clic en cualquier foto o sticker lo abre en
  grande al momento con la miniatura y la cambia por la versión en alta
  calidad en cuanto llega del celular. Se cierra con `ESC` o haciendo clic
  fuera.

### Changed
- **Imágenes que no pesan**: cada imagen se pide una sola vez, la versión
  grande solo al ampliarla y se suelta al cerrar el visor. Si el celular
  ya no tiene la imagen, Kinlo deja de pedirla en vez de insistir. Los
  globos del chat se actualizan en su lugar al llegar una miniatura, sin
  parpadeos ni saltos.

## [0.5.0] - 2026-12-23

El reproductor del tablero ahora muestra la música real de tu celular y se
expande a un reproductor completo sin salir de la pantalla. Desde la PC
puedes ver la portada en grande con su degradado ambiental, seguir la letra
sincronizada, ver las próximas canciones en «Sigue», cambiar entre apps de
audio y usar controles rápidos como velocidad, temporizador, aleatorio y
repetir, mientras Kinlo sigue ahorrando recursos cuando no lo ves.

### Added
- **Música real del celular**: el reproductor deja de ser de muestra y
  enseña lo que suena en el celular, sea Spotify, YouTube Music o un
  podcast. Si pausas o cambias de canción en el celular, la PC lo refleja
  al instante; al perder la conexión el reproductor se esconde y deja de
  contar el tiempo.
- **Reproductor completo en el tablero**: un clic en el reproductor
  flotante lo expande al centro del tablero con portada en alta resolución,
  degradado ambiental continuo, barra de avance, volumen siempre accesible,
  metadatos completos y atajos de teclado (espacio, flechas, `L`, `Y`, `N`,
  `P` y `ESC`). Al cerrar vuelve al flotante sin saltos ni parpadeos, y
  todo cabe en la ventana sin necesidad de desplazarse.
- **Modo letra sincronizado**: activa la letra en la columna izquierda con
  un clic o la tecla `Y`, con seguimiento automático línea por línea, salto
  a cualquier verso con un clic y opción para explorar libremente y volver
  a la línea actual. Solo se pide al celular mientras el panel está a la
  vista y recuerda tu preferencia.
- **Controles avanzados y acciones rápidas**: aleatorio y repetir con
  indicador activo, saltos de −15 s / +30 s para podcasts y audiolibros,
  selector de velocidad, temporizador de pausa contado desde la PC, salida
  de audio visible en cabecera, acciones propias de la app, copiar título y
  artista y abrir la app en el celular.
- **Cola «Sigue» y selector de app**: muestra hasta las próximas tres
  canciones en una bandeja horizontal lista para saltar a cualquiera con un
  clic, y si hay varias apps con audio en el celular permite elegir cuál
  controlar desde la cabecera.
- **Volumen del celular desde la PC**: una bocina junto a los controles
  silencia con un clic, abre su barra al acercar el mouse y responde a la
  rueda. Es el volumen del celular de verdad, y si lo mueves allá también
  cambia aquí.
- **Colores de la portada**: tanto el reproductor flotante como el completo
  y el panel de letra se tiñen con los dos colores principales de cada
  portada, con difusión suave sin cortes que acompaña el crecimiento de la
  tarjeta y se funde al cambiar de canción.

### Changed
- **Controles que respetan a la app**: solo se muestran las funciones que
  la app del celular acepta, nunca botones grises sin acción. El corazón de
  «me gusta», aleatorio, repetir, velocidad y la cola aparecen únicamente
  cuando la sesión los ofrece.
- **Animaciones que descansan**: el latido, las barras de música y el aviso
  del celular sonando siguen moviéndose mientras Kinlo se ve, aunque estés
  en otra ventana. Al minimizarlo, o si otra ventana lo tapa por completo,
  se quedan quietos y la ventana deja de redibujarse hasta que vuelve a
  verse.
- **El tiempo y las letras cuestan menos**: un solo reloj despierta justo
  cuando cambia el segundo o la línea de la letra, nunca por cuadro, y con
  el reproductor completo cerrado no queda trabajo ni memoria extra activa.

## [0.4.0] - 2026-12-08

Los avisos de Windows ahora están a la altura de los de Linux: muestran la
foto de quien te escribe, los chats suenan como mensaje y tienen un botón
para abrir Kinlo además del campo para responder. También se arregla la
versión de Windows, que no compilaba con las notificaciones nuevas, y la
revisión local ahora detecta ese tipo de fallas en Windows antes de subir
un cambio.

### Added
- **Foto del remitente en los avisos de Windows**: igual que en Linux, el
  aviso muestra la foto de quien escribe, en círculo en los chats, o el
  ícono de la app si no hay foto. Las imágenes se borran al quitar el
  aviso, al desconectarse y al cerrar Kinlo.
- **Botón «Abrir» en los avisos de Windows**: además del campo para
  responder con «Enviar», cada aviso trae un botón que lleva a Kinlo.
- **Revisión de Windows desde Linux**: `./scripts/check.sh` revisa también
  el código exclusivo de Windows, así que lo que rompería la versión de
  Windows se ve antes de abrir el PR.

### Changed
- **Los chats suenan como mensaje en Windows**: usan el sonido de mensajes
  de Windows en vez del sonido de aviso general, así se distinguen de las
  demás notificaciones.

### Fixed
- **Versión de Windows que no compilaba**: las notificaciones nuevas
  dejaban sin usar en Windows datos que solo aprovechaba Linux, y la
  compilación de Windows fallaba. Ahora Windows los usa de verdad.

## [0.3.0] - 2026-12-06

Las notificaciones del tablero ya son las de tu celular, en el momento en
que llegan, y desaparecen de la PC en cuanto te desconectas. Los chats se
responden sin tomar el celular: desde la tarjeta, desde la Isla o desde el
propio aviso del sistema. Y la nueva sección «Mensajes» te deja escribirle a
cualquier contacto por SMS, WhatsApp, Telegram o Signal, eligiendo por dónde
al momento de enviar. Funciona en Linux y en Windows.

### Added
- **Notificaciones reales del celular**: el tablero muestra las mismas que
  tiene el celular, con la foto de quien escribe y agrupadas por app. Lo que
  se quita en el celular se va también de la PC, y lo que descartas en la PC
  se descarta en el celular. Si el celular no le dio permiso a Kinlo, el
  panel lo dice y explica dónde darlo.
- **Avisos del sistema solo para lo nuevo**: cuando el celular suena o
  vibra por algo, la PC lo avisa al instante con la Isla y, si la ventana no
  está al frente, con un aviso del sistema que dice de qué app y de qué
  celular viene. Nunca avisa dos veces lo mismo, ni siquiera al reconectar.
- **Nada a la vista sin el celular**: al desconectarse, la lista se vacía y
  se retiran los avisos que quedaron en el sistema. Al cerrar Kinlo también,
  y si se cerró de golpe, se retiran al volver a abrirlo. Al reconectar todo
  vuelve a verse sin volver a sonar.
- **Responder chats desde la PC**: «RESPONDER» aparece al pasar el mouse por
  un chat, y un clic en la Isla o en el aviso abre la conversación con el
  cursor listo. En KDE Plasma se puede responder escribiendo en el propio
  aviso, y en Windows también.
- **Sección «Mensajes»**: tus conversaciones a la izquierda y el chat a la
  derecha, con burbujas que llegan animadas, nombres en los grupos y tu
  respuesta visible en cuanto sale. ENTER envía y MAYÚS + ENTER baja de
  línea. Si algo falla, dice qué pasó y te deja intentarlo otra vez.
- **Mensaje nuevo a cualquier contacto**: buscas en la libreta del celular
  por nombre o número, sin importar acentos, o escribes un número suelto.
  Eliges cuál de sus números y por qué app mandarlo; primero aparecen las
  apps donde ya tienes un chat abierto, y antes de enviar se dice qué va a
  pasar en el celular.
- **La Isla cuenta tus envíos**: «ENVIADO», «LISTO EN TU CELULAR» cuando
  falta tocar enviar allá, o «NO SE PUDO ENVIAR», con el nombre de para
  quién era.

### Changed
- **Tablero menos de muestra**: las notificaciones y la sección «Mensajes»
  ya son reales; solo la música, los accesos rápidos y la Wi-Fi siguen
  siendo de ejemplo.

## [0.2.1] - 2026-12-06

En Windows, la PC ya avisa siempre que un celular dejó de reconocerla, en
vez de quedarse buscándolo sin fin. Además, publicar una versión vuelve a
pasar las mismas revisiones que CI justo después de subir el número, así
que una versión nueva ya no puede salir rota por el propio cambio de
versión.

### Fixed
- **Celular que ya no reconoce esta PC, también en Windows**: cuando el
  celular desvinculaba la PC, en Windows a veces su aviso de rechazo se
  perdía en el camino y la PC lo tomaba como un corte de red. Seguía
  reintentando y mostraba «buscando». Ahora la PC espera la respuesta del
  celular antes de hablar, el aviso llega completo en Linux y en Windows,
  y deja de reintentar como corresponde.
- **Versiones que se publican a la primera**: subir de versión ya no rompe
  la revisión de licencias de terceros, que confundía el número nuevo de
  Kinlo con un cambio en sus dependencias. Además, al subir la versión se
  corren en seguida las mismas revisiones que CI, y si algo falla avisa que
  no se haga commit ni tag.

## [0.2.0] - 2026-12-05

El tablero se rehízo para ser el lugar donde pasas el día: tu celular de un
vistazo, sus notificaciones por app, un lanzador al que basta escribirle y
un reproductor flotante, con la Isla contando lo que pasa. Por ahora su
contenido es de muestra, salvo los celulares, su estado y su batería. En
Windows, la PC distingue al instante un celular con Kinlo cerrado, y revisar
un cambio antes del PR es un solo comando, igual que CI y mucho más rápido.

### Added
- **Tablero nuevo**: a la izquierda, el celular de un vistazo con su
  batería, su Wi-Fi y sus notificaciones; al centro, las acciones; abajo,
  lo que suena. Todo cabe en una pantalla sin sentirse cargado.
- **Lanzador de acciones**: la búsqueda siempre tiene el foco, así que basta
  con escribir. Los mosaicos que coinciden se reacomodan al instante, ENTER
  abre el primero y las flechas eligen otro. Cada acción abre su pantalla
  creciendo desde su mosaico y vuelve a él con ESC.
- **Todo lo que hará Kinlo, ya en el lanzador**: Spotify, playlists, enviar
  y recibir archivos, portapapeles, fotos, mandar enlaces, mensajes,
  llamadas, notificaciones, buscar el celular, control remoto, comandos de
  la PC y qué hacer al llegar o irte. Por ahora cada una muestra un aviso
  de «Próximamente», salvo Ajustes.
- **Selector de celular**: arriba a la izquierda siempre sabes qué celular
  está al mando y si está cerca. Un clic cambia a otro, va a sus ajustes o
  vincula uno nuevo.
- **Notificaciones agrupadas por app**: como en Android, cada grupo muestra
  la más reciente con las demás apiladas detrás y se abre con un clic.
  Puedes descartar una, un grupo o todas, y la lista nunca da saltos.
- **Accesos rápidos del celular**: modo de sonido, No molestar, hacerlo
  sonar para encontrarlo y compartir el portapapeles, cada uno a un clic.
- **Reproductor flotante**: lo que suena en tu celular, teñido con el color
  de la portada, con controles, avance que puedes arrastrar y «me gusta».
- **La Isla cuenta lo que pasa**: muestra barras de música mientras algo
  suena y avisa de paso cuando llega una notificación, un archivo o algo
  copiado en el celular. Un clic en ella te lleva a donde se atiende.
- **Una sola revisión antes del PR**: `./scripts/check.sh` corre formato,
  clippy, pruebas y la sintaxis de los scripts, igual que CI. Si pasa en tu
  equipo, pasa en el PR; solo lo exclusivo de Windows se revisa allá.

### Changed
- **Ajustes de cada celular en su propia pantalla**: la presencia, buscar
  en toda la red, vincular otro y desvincular se movieron a la acción
  Ajustes, a un clic desde el lanzador o desde el selector de celular.
- **Ventana más amplia**: Kinlo abre en un tamaño mayor para que el tablero
  respire, y el mínimo creció un poco para que nada se corte.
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

