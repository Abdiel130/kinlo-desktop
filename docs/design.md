# Identidad visual de Kinlo — «Latido»

Lenguaje visual compartido por **Kinlo escritorio** (Rust + Slint) y **Kinlo
Android** (Kotlin + Compose). Cada pantalla nueva parte de aquí. Si algo no
está cubierto, se decide con estos principios y se anota en este documento.

Kinlo solo funciona con el celular **cerca**. La identidad cuenta eso: dos
dispositivos que se acercan, se enlazan y, mientras siguen cerca, **laten**.

## 1. Las cuatro piezas

### La Isla

Una cápsula de tinta, centrada arriba, que es **la voz de la app**. Todo cambio
de estado se narra ahí, cambiando de forma; nunca con diálogos, toasts ni
banners.

- Solo hay **una** Isla en pantalla.
- Es de tinta en modo claro y en modo oscuro, como si fuera parte del hardware.
- Cambia de tamaño con resorte (`morph`) y su contenido entra **después** de
  que la forma se asentó: la forma manda, el texto la sigue.
- Tamaños: compacta (estado en una línea), extendida (dispositivo + estado) y
  **expansión**: la Isla crece hasta ocupar la ventana para llevarte a la
  siguiente pantalla. Es la única transición entre pantallas grandes.
- En Android se ancla debajo de la barra de estado, centrada.

### El Latido

El ritmo de la presencia: **dos golpes** (lub-dub) y una pausa, cada 1.4 s.
Es el mismo «latido» del protocolo (`sys.ping`) hecho visible.

- Golpe 1 al 0 %, golpe 2 a 200 ms con 60 % de fuerza; luego reposo.
- Solo late lo que está **vivo**: el punto de presencia, las ondas mientras se
  espera al otro dispositivo y los anillos mientras se vinculan. Nada decorativo
  late.
- Todo lo que late en una pantalla late **sincronizado** con el mismo reloj.

### El Eslabón

Dos anillos: **menta = celular**, **papel = PC**. Es el logo y también el
estado de la vinculación.

- Separados: buscándose. Cerca y respirando: vinculando. **Entrelazados**:
  vinculados. El éxito nunca es una palomita genérica: son los anillos que se
  entrelazan, con el cruce por arriba y por abajo (con un pequeño corte del
  color del fondo en cada cruce).
- Los ojos del código QR son anillos redondeados de la misma familia.

### La Menta

`#7CF5C4` está reservada para **conexión y presencia**: el punto que late, el
celular, lo que está vinculado. No se usa para decorar ni para botones
genéricos. Si en una pantalla no hay nada conectado, casi no hay menta.

## 2. Color

| Token | Oscuro | Claro | Uso |
|---|---|---|---|
| `bg` | `#0B0C10` | `#F3F1EC` | Fondo de la ventana |
| `surface` | `#14161C` | `#FBFAF7` | Tarjetas |
| `surface-raised` | `#1C1F27` | `#FFFFFF` | Elementos sobre tarjetas |
| `hairline` | blanco 7 % | tinta 8 % | Bordes de 1 px |
| `lip` | blanco 6 % | blanco 90 % | Brillo de 1 px en el borde superior |
| `text-hi` | `#F2EFE8` | `#121318` | Texto principal |
| `text-mid` | `#9A9DA8` | `#5F626C` | Texto secundario |
| `text-lo` | `#5C606B` | `#9A9CA4` | Etiquetas y datos técnicos |
| `mint` | `#7CF5C4` | `#0E9A6E` | Presencia y conexión |
| `coral` | `#FF7A66` | `#D9442E` | Problemas |
| `island` | `#050608` | `#050608` | La Isla (igual en ambos modos) |
| `paper` | `#F2EFE8` | `#F2EFE8` | Anillo de la PC y fondo del QR |

- El blanco nunca es `#FFFFFF` puro sobre tinta: es papel, cálido.
- La profundidad no se hace con sombras grandes, sino con un **hairline** y un
  **lip**: una línea de luz de 1 px en el borde superior de las tarjetas.

## 3. Tipografía

| Rol | Fuente | Uso |
|---|---|---|
| Interfaz | **Geist** 400/500/600 | Todo el texto |
| Acento | **Instrument Serif** itálica | **Una sola palabra** emotiva por pantalla, en menta (p. ej. «Acerca tu *celular*») |
| Datos | **Geist Mono** 500 | Nombres de equipos, IP, contadores y etiquetas en mayúsculas con 1.2 px de espaciado |

| Estilo | Escritorio | Android |
|---|---|---|
| `display` | 44 / 600 / −1.2 | 34 / 600 / −0.9 |
| `accent` | 60 (serif) | 46 (serif) |
| `headline` | 34 / 600 / −0.8 | — |
| `title` | 17 / 500 | 17 / 500 |
| `body` | 15 / 400 | 15 / 400 |
| `label` (mono) | 11 / 500 / +1.2, mayúsculas | 11 / 500 / +0.11 em, mayúsculas |

Las fuentes van embebidas (licencia OFL): el binario sigue siendo un solo
archivo.

## 4. Espacio y forma

- Escala de espacio: 4, 8, 12, 16, 20, 24, 32, 40, 56, 72.
- Radios: 10 (chips), 13 (fichas de ícono), 18 (tarjetas dentro de tarjetas),
  20 (mosaicos), 28 (tarjetas), 999 (Isla y píldoras).
- Iconos de trazo de 1.6 px, con extremos redondeados, en `ui/icons/`
  (escritorio) y `res/drawable/ic_*.xml` (Android). Nada de emoji.

## 5. Movimiento

| Token | Duración | Curva | Uso |
|---|---|---|---|
| `micro` | 120 ms | `ease-out` | Hover, presión |
| `short` | 220 ms | `out` | Aparecer y desaparecer contenido |
| `medium` | 380 ms | `out` | Cambios de estado dentro de una tarjeta |
| `morph` | 560 ms | `spring` | La Isla cambiando de forma |
| `expand` | 720 ms | `out` | La Isla ocupando la pantalla |

- `out` = `cubic-bezier(0.2, 0.9, 0.1, 1)`; `spring` =
  `cubic-bezier(0.34, 1.36, 0.5, 1)` (se pasa un poco y regresa).
- Al entrar, los elementos suben 8 px mientras aparecen, **escalonados 50 ms**.
  Al salir, lo hacen más rápido (70 % de la duración) y sin escalonar.
- Nada se mueve sin motivo: cada animación cuenta un cambio de estado.
- **Lo que se mueve sin parar descansa cuando no lo ves.** El Latido, las
  barras de música y el celular sonando comparten un solo reloj (`Ambient`
  en escritorio). Mientras la ventana se ve, aunque otra tenga el foco, todo
  sigue moviéndose. Minimizada o tapada por completo, ese reloj se detiene
  en una pose quieta (el punto en reposo, las barras de pie) y la ventana
  deja de redibujarse; al volver a verse, todo sigue latiendo.

## 6. Interacción

- **Mínimos clics.** Vincular no necesita ningún clic en la PC (solo muestra el
  código) y ningún toque en el celular (la app abre directo en la cámara si no
  hay PCs vinculadas).
- Lo que se puede tocar responde al instante: hover de 120 ms en escritorio y
  vibración ligera en Android al detectar o confirmar algo.
- Los datos técnicos (nombre del equipo, sistema, red) siempre están a la vista,
  pequeños y en mono, para que sepas exactamente con qué te estás vinculando.

## 7. Pantalla de vinculación

| Estado | Isla | Contenido |
|---|---|---|
| Esperando | Compacta: punto que late + «Esperando a tu celular» | QR con ondas que laten detrás; se renueva cada 60 s con un contador en anillo |
| Vinculando | Extendida: celular + «Vinculando» con anillos respirando | El QR se apaga a tinta y los anillos se acercan desde los lados |
| Vinculado | Extendida: anillos entrelazados + «Vinculado» | Los anillos se entrelazan con un destello menta |
| Dentro | Expansión → compacta con «Cerca» | Tablero (sección 10) |

En Android la pantalla es el visor de la cámara con la misma Isla arriba.
Mientras busca, una rejilla de puntos late con ondas desde el centro y los tres
ojos del QR marcan las esquinas. Al detectar el código, los ojos se cierran
sobre él en menta con un resorte y una vibración breve; el centro se abre en
tinta, salen los anillos y, al vincularse, una vibración de confirmación.

En escritorio, el logo del centro del QR es el que se abre: crece hasta cubrir
el código y sus anillos se separan para buscar al celular.

## 8. Arranque

El arranque es la expansión de la Isla **al revés**: la app nace de la Isla y
vincular termina expandiéndola.

| Momento | Qué pasa |
|---|---|
| 0 ms | La ventana abre cubierta de tinta (igual en modo claro y oscuro). |
| 80 ms | Los anillos aparecen en los lados y se buscan. |
| ~520 ms | Se entrelazan con resorte y sale el **primer latido**: dos ondas menta (lub-dub, la segunda a 200 ms y con 60 % de fuerza). |
| ~840 ms | Suben «Kinlo» y una etiqueta mono con la versión. |
| ~1.6 s | Todo sale rápido (140 ms) y, desde ~1.75 s, la tinta se recoge en 640 ms hasta tener la forma y el lugar exactos de la Isla. Las pantallas entran por debajo mientras tanto. |
| ~2.4 s | La Isla real queda en su lugar y la tinta desaparece encima de ella, sin corte. |

- Un clic se salta la presentación, pero la tinta igual se recoge en la Isla.
- No espera a nada: la red arranca por detrás desde el primer cuadro.
- Las ondas son el único latido que no va con el reloj común, porque en ese
  momento no hay nada más en pantalla que lata.

## 9. Plataformas

- **Android** usa estos tokens, no Material You: Kinlo se ve igual en el
  celular y en la PC, sin importar el fondo de pantalla.
- **Escritorio** sigue el modo claro u oscuro del sistema; si el sistema no lo
  indica, usa el oscuro.

## 10. Tablero

Es la pantalla donde se pasa el día: nada compite por la atención y casi todo
está a un clic o a una tecla.

| Zona | Qué hay |
|---|---|
| Arriba a la izquierda | El celular al mando: ícono con su punto de presencia, nombre y flecha. Abre un menú con todos los vinculados, el atajo a sus ajustes y «vincular otro». |
| Arriba al centro | La Isla (ver abajo). |
| Izquierda | Una tarjeta con el celular de un vistazo (batería en grande, su Wi-Fi y cuatro accesos rápidos en píldoras) y debajo sus notificaciones agrupadas por app. |
| Centro | Encabezado, barra de búsqueda y la cuadrícula de acciones. |
| Abajo | El reproductor flotante, solo si algo suena. |

- **Lanzador.** La barra de búsqueda tiene el foco siempre: basta con escribir.
  Los mosaicos que coinciden se deslizan con resorte a su nuevo lugar y los
  demás se encogen donde estaban; ENTER abre el primero y las flechas eligen
  otro. Un mosaico muestra ícono y título; su descripción sube al pasar el
  mouse y la ficha del ícono se invierte (papel sobre tinta).
- **Acciones.** Cada una abre su pantalla creciendo desde su mosaico (la
  misma idea que la expansión de la Isla, a escala de tarjeta) y vuelve a él
  con ESC. La forma manda: el contenido entra cuando ya se asentó.
- **Encendido es invertir.** Un acceso rápido encendido o la acción principal
  (reproducir) se pintan papel sobre tinta. La menta sigue reservada para la
  presencia.
- **Notificaciones.** Cerrado, un grupo muestra la más reciente y las demás
  asoman apiladas detrás; un clic lo abre. Descartar encoge y desliza antes de
  quitar, y «limpiar» se lleva las tarjetas escalonadas, así la lista nunca
  salta.
- **Reproductor.** Se tiñe con los dos colores de la portada (degradado
  desde la izquierda) y pasa de una canción a otra con un fundido. El tiempo
  avanza solo entre un aviso del celular y el siguiente; la barra se engrosa
  al acercarse y se arrastra. La bocina silencia con un clic, abre su barra al
  acercarse y responde a la rueda del mouse. El corazón solo aparece si la
  app del celular acepta «me gusta» desde fuera.
- **Sin sesión.** El encabezado cambia a los anillos buscándose con lo que pasa
  y el botón que lo arregla; lo que necesita al celular se atenúa.

**La Isla en el tablero** narra lo que pasa de paso y vuelve sola a su estado:

| Momento | Isla |
|---|---|
| Cerca | Compacta: punto que late, nombre y «CERCA» |
| Algo suena | Se estira para dejar entrar barras de música del color de la portada |
| Llega una notificación | Extendida: la foto de quien escribe (o el ícono de la app) con un anillo del color de la app, app y texto. Varias se cuentan por turnos; otra del mismo chat reemplaza a la que se ve |
| Sale un mensaje desde la PC | Extendida: «ENVIADO · WHATSAPP» y para quién; si quedó listo en el celular, «LISTO EN TU CELULAR»; si falló, en coral |
| Llega un archivo | Extendida: nombre y un anillo que se llena; al terminar, «RECIBIDO» |
| Algo copiado en el celular | Extendida: lo copiado |
| Buscando el celular | Extendida: «Sonando en…» mientras suena |

Un clic en la Isla lleva a donde se atiende lo que cuenta: un chat se abre con
el cursor listo para responder; también los recibidos y el portapapeles.

- **Notificaciones reales.** Son las mismas del celular, con la foto de quien
  escribe. Lo que se quita en el celular se va con la misma animación que lo
  que se descarta aquí. Un chat muestra «RESPONDER» al pasar el mouse y abre
  «Mensajes». Sin sesión, la lista se vacía; sin permiso en el celular, lo dice
  y explica dónde darlo.
- **Avisos del sistema.** Solo lo nuevo que el celular avisó y solo con la
  ventana en segundo plano. Dicen de qué app y de qué celular vienen; en KDE se
  responden en el propio aviso y en los demás «Responder» abre el chat.

**Mensajes** es una acción como las demás, con dos columnas:

| Zona | Qué hay |
|---|---|
| Izquierda | Las conversaciones con notificación en el celular: cara (foto o ícono) con la app mordiendo la esquina, nombre, hace cuánto y la última línea. La abierta lleva una línea del color de su app que crece con resorte. El `+` empieza un mensaje nuevo. |
| Derecha, chat | Encabezado con la cara y la app; globos que suben al llegar (los propios, papel sobre tinta; los de un grupo, con el nombre en el color de la app; lo enviado desde aquí, un poco más tenue hasta que el chat lo muestra) y el campo para responder. ENTER envía; el botón se enciende cuando hay texto y late mientras sale. |
| Derecha, mensaje nuevo | «Para»: busca en la libreta del celular por nombre o número (sin acentos, con flechas y ENTER) o escribe un número suelto. Elegido el contacto, sus números y «Enviar por»: fichas con el ícono de cada app, primero las de un chat ya abierto. Una línea dice antes de enviar qué va a pasar en el celular. |

Lo que se manda **directo** (SMS o un chat abierto) no toca el celular. Si no,
la app se abre en el celular con el mensaje listo y basta tocar enviar: Android
no deja mandar por otra app sin ese toque.

Por ahora los accesos rápidos y la Wi-Fi del tablero son de muestra
(`src/ui/demo.rs`). Los celulares, su estado, su batería, las notificaciones,
los mensajes y la música son reales.

