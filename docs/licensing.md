# Licencias: la de Kinlo y las de terceros

Kinlo es **GPL-3.0-only** con [CLA](../CLA.md). Este documento dice qué exige
eso, qué exigen las licencias de lo que viaja dentro del binario y cómo lo
cumplimos. Se revisa antes de cada versión estable.

*No es asesoría legal: es el criterio con el que trabaja el proyecto.*

## 1. La licencia de Kinlo: se queda como está

Se evaluó cambiar a una licencia más restrictiva (por ejemplo, sin uso
comercial) y se descartó:

- **La GPL-3.0 ya exige lo que buscamos**: cualquiera puede redistribuir Kinlo,
  pero solo bajo GPL-3.0 y con su código fuente.
- **La mención no se puede quitar.** Por la sección 5 d) de la GPL-3.0, si un
  programa muestra «avisos legales apropiados» en su interfaz, toda versión
  modificada que se distribuya tiene que seguir mostrándolos. La pantalla
  «Acerca de» los muestra, así que un fork no puede borrar el crédito.
- Una licencia propia dejaría de ser software libre, rompería el compromiso de
  la sección 6 del CLA, sacaría a Slint de su opción GPL y la rechazarían
  distribuciones y tiendas.

El CLA se mantiene: deja abierta la puerta a otras licencias y, como ya
cumplimos la atribución de Slint (punto 3), abrirla no costaría trabajo extra.

## 2. Avisos legales de Kinlo (GPL-3.0, sección 5 d)

La pantalla **«Acerca de»** (botón de la esquina superior derecha, en todas las
pantallas) muestra:

- el copyright: «© 2026 Abdiel Chávez»;
- que Kinlo es software libre bajo GPL-3.0 y que se ofrece **sin garantía**;
- el **texto completo de la licencia**, embebido en el binario;
- un enlace al código fuente.

Quien modifique Kinlo debe conservar esa pantalla con esos avisos.

## 3. Slint

Slint 1.13 se ofrece bajo tres licencias a elegir (`GPL-3.0-only OR
LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`; los textos
vienen en la carpeta `LICENSES` del crate).

| Licencia | Cuándo aplica | Qué exige |
| --- | --- | --- |
| GPL-3.0-only | Mientras Kinlo sea GPL-3.0-only, que es hoy. | Lo mismo que la GPL: código fuente, texto de la licencia y avisos intactos. **No pide splash ni mención visible.** |
| Royalty-free 2.0 | Si algún día se distribuye una versión no GPL (el CLA lo permite). | El widget `AboutSlint` en una pantalla «Acerca de» accesible desde el menú principal, **o** el distintivo «Made with Slint» en la página de descarga. No vale en sistemas embebidos. |
| Comercial (Software 3.0) | Solo si ninguna de las anteriores sirve. | Contrato de pago con SixtyFPS. |

**Cómo lo cumplimos:** Kinlo usa Slint bajo GPL-3.0-only, y además «Acerca de →
Créditos» muestra el widget `AboutSlint` **sin modificar**. Así la opción
royalty-free ya está cubierta. El splash no menciona a Slint porque ninguna de
sus licencias lo pide.

**Qt, fuera.** Las features por defecto de Slint incluyen `backend-qt`: si el
equipo que compila tiene Qt instalado, Qt (LGPL-3.0) entra al binario sin
avisar. Por eso `Cargo.toml` pide Slint con `default-features = false` y solo
`std`, `backend-winit`, `renderer-femtovg`, `renderer-software`,
`accessibility` y `compat-1-2`. Kinlo dibuja con winit + femtovg, y los builds
quedan iguales sin importar en qué máquina se compile.

## 4. Terceros dentro del binario

Al distribuir binarios, las licencias MIT, Apache-2.0, BSD, ISC, Zlib, BSL,
MPL, Unicode y OFL exigen incluir su aviso de copyright y su texto.

**Cómo lo cumplimos:** `scripts/third-party.py` genera
`assets/third-party.json`, que se embebe en el binario y se ve en «Acerca de →
Licencias», con buscador y el texto completo de cada licencia. Incluye:

- los crates que se enlazan en Linux y en Windows (sin macros procedurales ni
  dependencias de compilación, que no quedan en el binario);
- la **biblioteca estándar de Rust** (MIT OR Apache-2.0), que también va dentro.
  Rust no tiene nada GPL: la GPL-3.0 es la de Kinlo;
- **libdbus** (ver abajo);
- las fuentes **Geist**, **Geist Mono** e **Instrument Serif** (OFL-1.1).

Cuando cambia `Cargo.lock` hay que correr `python3 scripts/third-party.py`; la
prueba `about::tests::listing_matches_the_lock_file` falla si se olvida.

### Casos que piden atención

| Componente | Plataforma | Qué pasa |
| --- | --- | --- |
| **libdbus** (C, compilado dentro por `dbus` con `vendored`) | Linux | El crate dice MIT/Apache, pero el C de libdbus es **AFL-2.1 OR GPL-2.0-or-later**. Bajo GPL-3.0 elegimos GPL-2.0-or-later. Las herramientas que leen solo `Cargo.toml` no lo ven: el script lo agrega a mano con su `COPYING`. |
| `option-ext` (por `directories`), `dwrote` | Ambas / Windows | **MPL-2.0**: copyleft por archivo. Sin modificarlos basta con el aviso. Compatible con GPL-3.0. |
| `icu_*` (texto en Slint) | Ambas | **Unicode-3.0**: aviso y texto. |
| `clipboard-win`, `error-code` | Windows | **BSL-1.0**: aviso y texto. |
| `ring` | Ambas | **Apache-2.0 AND ISC** (las dos a la vez), más el aviso de BoringSSL. |
| `libfuzzer-sys` (NCSA), `cfg_aliases` (NOTICE) | — | Solo se usan al compilar: no viajan en el binario. |
| DejaVuSans (dentro de `i-slint-common`) | — | Solo se embebe para WebAssembly; no está en nuestro binario. |
| `libgcc_s`, glibc / runtime de MSVC | Linux / Windows | Los pone el sistema. Cubiertos por la excepción de bibliotecas del sistema de la GPL y la excepción de runtime de GCC. |

No hay dependencias GPL-2.0-only ni otras incompatibles con GPL-3.0-only.

### Íconos

Los íconos de `ui/icons/` son propios del proyecto (trazo de 1.6 px con puntas
redondeadas, ver [design.md](design.md)). Un ícono tomado de un set externo
tiene que agregarse al listado con su licencia.

## 5. Android

Android no usa Slint, así que no lleva mención de Slint. Tiene su propia
pantalla «Acerca de», hermana de la de escritorio: los mismos avisos legales y
la licencia de Kinlo, los créditos y el listado de licencias de terceros. El
listado lo genera `scripts/third-party.py` del repo de Android: lee las
dependencias de `releaseRuntimeClasspath`, toma la licencia del POM de cada una
(subiendo a los POM padre) y se detiene si aparece una licencia que no conoce.
Hoy son 139 bibliotecas, casi todas Apache-2.0; `checker-qual` es MIT y
`camera-core` declara Apache-2.0 y BSD-3-Clause, y se incluyen los dos textos.
Se suman las fuentes (OFL). Una prueba falla si cambian las dependencias y el
listado no se regeneró.

Lo mismo con «Bluetooth»: se puede decir que la app lo usa, pero el logo pide
ser miembro del Bluetooth SIG.

## 6. Spotify

Revisado el 2 de diciembre de 2026 contra los Developer Terms (versión 10,
vigentes desde el 15 de mayo de 2025), la Developer Policy (misma fecha), las
Design Guidelines y la página de modos de cuota. Los términos llaman
*Streaming* también a «controlar una app de Spotify en segundo plano», así que
Kinlo cae en las reglas más estrictas, las de apps de streaming.

**Lo que ya cumplimos por diseño:**

- Gratis y sin anuncios. Una app de streaming no puede venderse, cobrar dentro
  de la app ni llevar publicidad o patrocinios. Las donaciones no aparecen en
  los términos: no asumir que se permiten.
- Uso personal, en celular y PC (dispositivos aprobados), no para empresas.
- El nombre «Kinlo» no se parece a «Spotify» ni empieza con «Spot». Decir que
  es «para Spotify» sí está permitido; insinuar alianza o respaldo, no.
- El ícono no usa nada de Spotify (ni su verde, ni el círculo, ni las ondas).
- El token vive solo en el celular y el login es PKCE: no hay Client Secret que
  esconder. Hay que ofrecer una forma fácil de desconectar la cuenta.
- Las portadas viajan como URL del CDN de Spotify y no se guardan: los términos
  solo permiten caché temporal de metadatos y portadas, y piden borrar lo
  viejo.

**Reglas que la UI de música (fase 1) tiene que seguir:**

- **Atribución siempre.** Donde haya metadatos o portada de Spotify (artista,
  álbum, canción) va el logo completo de Spotify, el oficial, sin recolorear ni
  deformar, nunca encima de la portada. Mínimo 70 px el logo completo; el ícono
  solo (21 px) únicamente si no cabe. Verde solo sobre negro o blanco; en otro
  fondo, monocromo. El logo es marca de Spotify: no entra bajo la GPL y se
  anota como excepción en el listado.
- **Enlace de vuelta.** El contenido enlaza a Spotify con «ABRIR SPOTIFY»,
  «PLAY ON SPOTIFY» o «LISTEN ON SPOTIFY» (o «GET SPOTIFY FREE» si no está
  instalado), y a la app si existe.
- **Portadas intactas.** Ni recortar, ni difuminar, ni animar, ni poner texto o
  controles encima. Se puede cambiar el tamaño y redondear las esquinas a 4 px
  (8 px en pantallas grandes). Esto choca con fondos difuminados de portada:
  el color de fondo puede *extraerse* de la portada, o usar `#191414`.
- **Metadatos completos.** Se pueden truncar, pero el usuario debe poder leerlos
  completos.
- **Controles.** Se recomienda solo play/pausa; si damos más, hay que respetar
  las restricciones de reproducción y apagar los que Spotify no permita. La
  barra de progreso es informativa.
- **«Me gusta»** se manda a Spotify; Kinlo no guarda su propia lista.
- **No replicar Spotify.** La política prohíbe productos que imiten o intenten
  reemplazar la experiencia central de Spotify. Por eso el alcance de abajo.

**Alcance decidido:** Kinlo es un control remoto, como el de Spotify en el
auto: reproducir, elegir qué playlist suena, ver y llenar la cola, buscar y dar
«me gusta» (solo a «Tus me gusta»). La única edición es **agregar la canción
actual a una playlist existente** desde el reproductor completo (decidido el
2026-12-13; pide `playlist-modify-public` y `playlist-modify-private`). No crea,
renombra, reordena ni quita canciones de playlists; para eso está la app de
Spotify. Todo esto lo ofrece la Web API pública con permisos de usuario
normales, y quedarse ahí mantiene a Kinlo lejos de «reemplazar» a Spotify.

**Letras:** el celular las busca bajo demanda (solo mientras el panel de letra
está visible en escritorio) en **LRCLIB** (`lrclib.net`), una base comunitaria
y gratuita sin llave ni cuenta. Las letras pueden estar sujetas a derechos de
autor de terceros; el panel muestra siempre la fuente («Letra: LRCLIB») y el
modo letra inicia apagado por defecto. Se evaluó Musixmatch como respaldo y se
descartó porque su plan gratuito trunca las letras (~30 %), restringe las
sincronizadas a planes comerciales y exige script de rastreo incompatible con
Kinlo. Detalle en [full-player.md](full-player.md).

**Riesgos abiertos:**

1. **Cuántas personas pueden usarlo.** En modo desarrollo, una app de Spotify
   funciona para hasta 5 usuarios en una lista permitida, y su dueño necesita
   Premium. Desde el 15 de mayo de 2025, la cuota extendida solo se da a
   organizaciones registradas con servicio lanzado y al menos 250 mil usuarios
   activos al mes. Un Client ID compartido de Kinlo no puede servir a todos.
   **Recomendación:** que cada persona registre su propia app en Spotify
   Developer y pegue su Client ID en Kinlo (una pantalla guiada, una vez), como
   hacen otros clientes libres. Además, controlar la reproducción exige que el
   usuario tenga Premium.
2. **Código abierto y el Client ID.** Los términos piden incrustar las
   credenciales «de forma no accesible a terceros» y prohíben obras derivadas
   de la plataforma de Spotify. Con PKCE y sin SDK de Spotify (solo Web API por
   HTTP) el código de Kinlo no deriva de nada de Spotify, y con el Client ID
   que pone cada usuario no hay credencial que publicar. Si se publica un
   Client ID propio, confirmarlo antes con Spotify.
3. **Datos a la PC.** Los términos prohíben pasar contenido de Spotify a
   terceros. La PC es del mismo usuario, no un tercero, pero no lo dicen
   explícito: mantenerlo transitorio (nada de Spotify se guarda en la PC).
4. Hay una guía de cambios al modo desarrollo de febrero de 2026 que no se
   revisó aquí: leerla antes de empezar la fase 1.

## 7. Lista de cierre antes de la versión final

- [x] Pantalla «Acerca de» en escritorio con avisos legales, `AboutSlint` y
      licencias de terceros.
- [x] Listado de licencias de terceros embebido en escritorio, con libdbus,
      la biblioteca estándar de Rust y las fuentes.
- [x] Apagar `backend-qt` de Slint en `Cargo.toml`.
- [ ] Distintivo «Made with Slint» en el README y en Releases (opcional con
      «Acerca de»; cuesta una línea).
- [x] «Acerca de» y licencias de terceros en Android (incluye OFL).
- [x] Revisar los términos de la API de Spotify y las reglas de su marca.
- [ ] Decidir cómo obtiene cada persona su Client ID de Spotify (sección 6)
      antes de la fase 1.
- [ ] Revisar de nuevo los textos de `LICENSES` del crate de Slint en la versión
      que se publique: las condiciones pueden cambiar entre versiones.
