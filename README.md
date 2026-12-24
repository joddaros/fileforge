# FileForge

Herramienta de escritorio para Windows que convierte documentos e imágenes y organiza PDF. La interfaz está hecha en **Electron** y todo el procesamiento pesado corre en un núcleo **Rust** (`fileforge-core.exe`) que se comunica por línea de comandos con respuestas JSON.

La ventana incluye un panel lateral de **vista previa** que muestra el archivo de entrada y el resultado (Antes / Después): miniaturas de PDF, imágenes y datos de los archivos generados.

También incluye un panel de **historial de operaciones** que registra cada conversión con fecha, herramienta usada, archivo de salida y estado (éxito/error).

## Funciones

- **Convertir**
  - Word / Excel / PowerPoint → PDF (usa Microsoft Office instalado; si no, LibreOffice si está disponible).
  - Imágenes (PNG, JPG, ICO, WEBP, BMP, GIF, TIFF…) → PDF o entre formatos.
  - PDF → imágenes (PNG/JPG por página, ancho configurable) o texto (TXT).
- **Organizar PDF**: miniaturas de cada página; reordenar arrastrando, girar 90° y eliminar. Se abre con el botón o arrastrando un PDF.
- **Unir PDF**: varios PDF en uno, con orden configurable.
- **Dividir PDF**: por rangos (`1-3;4-6;7`) o una página por archivo.
- **Extras PDF**
  - **OCR**: convierte PDF escaneados en PDF buscables (usa el motor OCR nativo de Windows, sin instalar nada).
  - **Comprimir**: ligera (limpia objetos) o media/fuerte (rasteriza a JPEG con DPI y calidad ajustables).
  - **Marca de agua**: texto con ángulo, tamaño, color, opacidad y páginas.
  - **Firma / Imagen**: inserta un PNG/JPG (firma, sello o logo) en la posición y tamaño que quieras.
  - **Proteger / Desproteger**: cifrado RC4 128 bits con contraseña (estándar PDF 1.7, compatible con lectores de PDF). ⚠️ RC4 está debilitado: no usar para documentos altamente sensibles. Opciones para bloquear impresión, copia o edición.
- **PDF → Office**
  - **PDF → Word**: genera un `.docx` editable conservando líneas y saltos de página (con OCR opcional para escaneados).
  - **PDF → Excel**: extrae tablas a `.xlsx` (o `.csv`) por página, con OCR opcional.
  - **Matemáticas**: opción Unicode (∫, α, x²), LaTeX (`\int`, `\alpha`, `x^{2}`) o sin cambios. También se limpian ligaduras y caracteres invisibles, y los superíndices/subíndices del PDF se convierten a su forma Unicode.

## Estructura

```
fileforge/
├─ core/              núcleo Rust (fileforge-core.exe)
│  ├─ src/            main.rs, pdf.rs, images.rs, office.rs, util.rs
│  ├─ build.bat       compila con MSVC 14.29 (vcvars64 -vcvars_ver=14.29)
│  └─ target/release/ fileforge-core.exe + pdfium.dll
└─ app/               interfaz Electron
   ├─ main.js         proceso principal: IPC, diálogos, ejecución del núcleo
   ├─ preload.js      puente seguro (contextBridge)
   ├─ renderer/       index.html, styles.css, app.js
   ├─ smoke.js        prueba de humo de la UI y el núcleo
   └─ dist/           EXEs empaquetados
```

## Compilar

Requisitos: Rust (MSVC), Node.js, Microsoft Office (para Word/Excel/PowerPoint) y `pdfium.dll` junto al núcleo.

```powershell
# 1. Núcleo Rust
cd core
.\build.bat

# 2. Interfaz
cd ..\app
npm install

# 3. Desarrollar
npm start

# 4. Empaquetar
npm run pack:portable   # dist\FileForge-<version>-portable.exe
npm run pack:setup      # dist\FileForge-<version>-setup.exe (instalador)
```

## Pruebas

- **Tests unitarios de Rust**: `cd core && cargo test --release` (25 tests: math, secure, pdf, util, main)
- **Tests E2E de Electron**: `cd app && npm run test:e2e` (8 tests con Playwright)
- **Prueba de humo**: `cd app && npm run test:smoke` (verifica puente IPC, UI y conversión real)

## Accesibilidad

- Etiquetas `aria-label` en todos los botones de navegación y herramientas
- Navegación por teclado: Tab ciclo entre elementos, Enter/Space para activar botones
- Contraste adecuado en todos los estados (fondo oscuro, texto claro, acentos de color)

## Estructura

```
fileforge/
├─ core/              núcleo Rust (fileforge-core.exe)
│  ├─ src/            main.rs, pdf.rs, images.rs, office.rs, util.rs, math.rs, secure.rs, tables.rs, docx.rs, ocr.rs, annotate.rs, optimize.rs
│  ├─ build.bat       compila con MSVC 14.29 (vcvars64 -vcvars_ver=14.29)
│  └─ target/release/ fileforge-core.exe + pdfium.dll
└─ app/               interfaz Electron
   ├─ main.js         proceso principal: IPC, diálogos, ejecución del núcleo, historial
   ├─ preload.js      puente seguro (contextBridge)
   ├─ renderer/       index.html, styles.css, app.js
   ├─ e2e/            tests E2E (Playwright)
   ├─ smoke.js        prueba de humo de la UI y el núcleo
   └─ dist/           EXEs empaquetados
```

## CLI del núcleo

`fileforge-core.exe` también se puede usar solo; siempre responde JSON:

```powershell
fileforge-core.exe ping
fileforge-core.exe pdf info --input documento.pdf
fileforge-core.exe pdf delete --input documento.pdf --output nuevo.pdf --pages 2,5-7
fileforge-core.exe pdf reorder --input documento.pdf --output nuevo.pdf --order 3,1,2
fileforge-core.exe pdf arrange --input documento.pdf --output nuevo.pdf --spec 3:90,1:0
fileforge-core.exe pdf rotate --input documento.pdf --output nuevo.pdf --pages 1 --angle 90
fileforge-core.exe pdf merge --input a.pdf --input b.pdf --output unido.pdf
fileforge-core.exe pdf split --input documento.pdf --outdir salida --ranges "1-3;4-6"
fileforge-core.exe pdf images --input documento.pdf --outdir paginas --format png --width 1600
fileforge-core.exe pdf text --input documento.pdf --output texto.txt
fileforge-core.exe pdf ocr --input escaneado.pdf --output buscable.pdf --lang es-MX
fileforge-core.exe pdf compress --input grande.pdf --output pequeno.pdf --level medium --dpi 150 --quality 75
fileforge-core.exe pdf watermark --input documento.pdf --output marcado.pdf --text CONFIDENCIAL --angle 45 --opacity 0.25
fileforge-core.exe pdf stamp --input documento.pdf --output firmado.pdf --image firma.png --x 0.6 --y 0.08 --width 0.25
fileforge-core.exe pdf protect --input documento.pdf --output seguro.pdf --user-pass 1234 --no-copy
fileforge-core.exe pdf unprotect --input seguro.pdf --output libre.pdf --password 1234
fileforge-core.exe pdf to-word --input documento.pdf --output documento.docx --math latex
fileforge-core.exe pdf to-excel --input tabla.pdf --output tabla.xlsx --math unicode
fileforge-core.exe img to-pdf --input foto.jpg --output foto.pdf
fileforge-core.exe img convert --input logo.png --output logo.ico --format ico
fileforge-core.exe office to-pdf --input informe.docx --output informe.pdf
```

## ⚠️ Seguridad y limitaciones conocidas

| Área | Detalle |
|------|---------|
| **Firma de código** | Los ejecutables `.exe` no están firmados digitalmente. Windows SmartScreen puede mostrar una advertencia la primera vez que se ejecuta. Es comportamiento normal de aplicaciones sin certificado EV. |
| **Protección de PDF** | El cifrado usa RC4 128 bits (estándar PDF 1.7 / lopdf), compatible con lectores de PDF (Adobe, etc.). RC4 está criptológicamente debilitado: **no use esta protección para documentos altamente sensibles**. Para confidencialidad real, cifre el archivo con una herramienta dedicada (ej. 7-Zip AES-256) antes de compartirlo. |
| **Sanitización de rutas** | El núcleo rechaza rutas con traversal de directorios (`..`) y caracteres de control. |
| **Conversión de Office** | La automatización de Word/Excel/PowerPoint vía COM puede colgarse si hay diálogos modales ocultos. Si ocurre, cierre los procesos `WINWORD.EXE`, `EXCEL.EXE` o `POWERPNT.EXE` desde el Administrador de tareas. |
| **Extracción de tablas** | Es heurística (basada en coordenadas de texto). Columnas numéricas alineadas a la derecha pueden agruparse incorrectamente. Revise siempre el CSV/XLSX generado. |
| **PDFs muy grandes** | Las operaciones cargan el PDF entero en memoria. Documentos de cientos de páginas o escaneados de alta resolución pueden consumir mucha RAM. |

## Licencia

MIT

