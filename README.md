# SerpVista

Monitor experimental de posiciones de Google para macOS. El panel nativo está escrito en Rust con [GPUI Kit](https://github.com/longbridge/gpui-kit), la biblioteca visual que también usa [midulive](https://github.com/midudev/midulive). Un proceso auxiliar en Swift usa WebKit de macOS. No requiere Chrome, cuentas de pago, Search Console ni un servidor propio.

## Instalación desde el código

Requiere macOS 14 o superior. Probado en Apple Silicon. Necesitas Xcode con sus herramientas de línea de comandos y rustup. El archivo rust-toolchain fija la versión de Rust.

```sh
cargo test --locked
./mac/test-browser.sh
./mac/build.sh
./mac/install.sh
```

El último paso instala la aplicación con firma local en `~/Applications/SerpVista.app` y registra dos agentes de usuario de launchd, uno para el monitor y otro para el menú. No usa sudo. Para abrir solo el panel, usa `open dist/SerpVista.app` después de compilar y omite la instalación.

## Resumen y dominios

Selecciona una web en la barra lateral para ver solo sus palabras, historial y exportación. La cifra junto al dominio cuenta palabras distintas. **Resumen** compara las últimas mediciones automáticas de EE. UU. y Canadá en escritorio y móvil. Haz clic en una posición para abrir los enlaces leídos. Los otros mercados se consultan en **Seguimiento**.

Con **+ Palabra clave** se abre el formulario del dominio seleccionado. Usa **+ US y CA × 2** para crear las cuatro combinaciones con el idioma del campo seleccionado. Se omiten las combinaciones que ya existen.

La línea de actividad muestra la cola global, aunque el panel esté filtrado por dominio. El icono de gráfica de la barra superior abre un resumen independiente con selector de dominio. El menú sigue disponible al cerrar el panel y solo actualiza su vista mientras está desplegado.

## Uso

1. Introduce un dominio y una palabra clave. Elige idioma y país con códigos como `en-US`, `en-CA`, `fr-CA` o `es-ES`. La ciudad opcional se añade al texto.
2. Cambia entre escritorio y móvil. **Buscar ahora** realiza una consulta. **+ Seguir** la añade a la cola. Cada mercado y dispositivo tiene su propio historial.
3. **Ver** muestra los enlaces detectados en el orden de la primera página. Una posición como `>8` indica que el dominio no aparece entre los ocho enlaces extraídos. Se incluyen subdominios. Cuando Google oculta la URL de destino, «Solo dominio» indica que se ha leído el dominio visible y el enlace abre su portada. Los diseños de Google pueden cambiar y la detección de anuncios, módulos y enlaces secundarios es aproximada.
4. Si Google pide consentimiento o verificación, el monitor se pausa. Usa **Abrir verificación** o **Abrir sesión**, completa el paso personalmente, cierra la ventana y pulsa **Reanudar**. No se resuelven verificaciones automáticamente. También puedes copiar las URL en orden, una por línea, y pulsar **Pegar URLs**. El CSV distingue las mediciones manuales.
5. **Ideas** consulta el autocompletado de Google. No mide volúmenes de búsqueda. **Exportar CSV** guarda las posiciones y muestra el archivo en Finder.

## Frecuencia y privacidad

La frecuencia inicial es 60 minutos. El control de frecuencia recorre 120, 360, 15, 30 y 60 minutos. El agente comprueba la cola cada cinco minutos y sale cuando no hay trabajo. Procesa hasta ocho consultas por ciclo, una a la vez. Un error interrumpe el lote. El reposo del Mac, las verificaciones y una cola grande pueden retrasar las mediciones. Cerrar el panel mantiene la programación. Los avisos de cambio y error dependen de los permisos de notificación de macOS para el script del sistema.

El historial conserva las últimas 5000 mediciones en `~/Library/Application Support/SerpVista/monitor.json`. La vista de historial muestra las últimas 200. No publiques este archivo ni los CSV. WebKit conserva su propia sesión. Las búsquedas envían términos y preferencias a Google por Internet desde tu IP. El país es una preferencia, sin proxy ni GPS. Móvil simula el tamaño de pantalla y el agente de usuario de un iPhone.

[Google restringe las consultas automáticas para medir posiciones](https://developers.google.com/search/docs/essentials/spam-policies#machine-generated-traffic). Usa la programación solo con autorización del proveedor. No hay garantía de disponibilidad, de resultados idénticos a los de un dispositivo físico ni de una frecuencia exacta.

## Desactivar los agentes

```sh
launchctl bootout "gui/$(id -u)/com.dovaldev.serpvista.menu"
mv "$HOME/Library/LaunchAgents/com.dovaldev.serpvista.menu.plist" "$HOME/Library/Application Support/SerpVista/menu.disabled.plist"
launchctl bootout "gui/$(id -u)/com.dovaldev.serpvista.monitor"
mv "$HOME/Library/LaunchAgents/com.dovaldev.serpvista.monitor.plist" "$HOME/Library/Application Support/SerpVista/monitor.disabled.plist"
```

Puedes retirar la aplicación desde Finder. El historial local se conserva. Al reinstalar, el instalador guarda la aplicación y el agente anteriores en una carpeta de respaldo dentro del directorio de datos.

## Licencia

MIT para el código propio. GPUI Kit y sus dependencias conservan sus licencias. Los iconos del panel proceden del catálogo Lucide incluido en GPUI Kit. Este proyecto es independiente de Google, midulive y WhatsMySerp.
