/* Prueba de humo: abre la ventana real sin mostrarla, comprueba el puente, la UI
   (paneles, vista previa) y una conversión de ida y vuelta por IPC, y sale con 0/1. */
require('./main.js');
const { app, BrowserWindow } = require('electron');
const path = require('path');
const fs = require('fs');
const os = require('os');

const tmp = path.join(os.tmpdir(), 'fileforge-smoke');
fs.mkdirSync(tmp, { recursive: true });
const png = path.join(tmp, 'smoke.png');
const pdf = path.join(tmp, 'smoke.pdf');

const setupPng = `
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap 120,80
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::FromArgb(124,92,255))
$g.Dispose()
$bmp.Save('${png.replace(/\\/g, '\\\\')}', [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
`;

app.whenReady().then(async () => {
  const { execFileSync } = require('child_process');
  execFileSync('powershell', ['-NoProfile', '-Command', setupPng]);

  await new Promise((r) => setTimeout(r, 1200));
  const win = BrowserWindow.getAllWindows()[0];
  const result = await win.webContents.executeJavaScript(`(async () => {
    const out = { checks: [] };
    const check = (name, cond) => out.checks.push({ name, ok: !!cond });
    check('puente api', !!window.api && typeof window.api.runCore === 'function');
    check('6 paneles', document.querySelectorAll('.panel').length === 6);
    check('6 pestañas', document.querySelectorAll('#nav .nav-item').length === 6);
    document.querySelector('[data-tool="extras"]').click();
    check('panel extras', document.querySelector('[data-panel="extras"]').classList.contains('active'));
    check('campos dinámicos', document.querySelectorAll('#extraOptions .field').length > 0);
    document.querySelector('[data-extra="protect"]').click();
    check('campos proteger', document.querySelector('#x-userpass') !== null);
    document.querySelector('[data-tool="pdfoffice"]').click();
    check('panel pdf-office', document.querySelector('[data-panel="pdfoffice"]').classList.contains('active'));
    check('panel vista previa', document.querySelectorAll('.preview-pane').length === 3);
    const ping = await window.api.runCore(['ping']);
    check('ping', ping.ok === true);
    const pdfRes = await window.api.runCore(['img', 'to-pdf', '--input', ${JSON.stringify(png)}, '--output', ${JSON.stringify(pdf)}]);
    check('png a pdf', pdfRes.ok === true && pdfRes.result.pages === 1);
    const info = await window.api.runCore(['pdf', 'info', '--input', ${JSON.stringify(pdf)}]);
    check('pdf info', info.ok === true && info.result.pages === 1);
    const st = await window.api.stat(${JSON.stringify(pdf)});
    check('stat archivo', st !== null && st.size > 0);
    setPreview('before', ${JSON.stringify(pdf)});
    await new Promise((r) => setTimeout(r, 2500));
    check('miniatura pdf', document.querySelector('#previewBefore img') !== null);
    setPreview('after', ${JSON.stringify(png)});
    await new Promise((r) => setTimeout(r, 300));
    check('previsualización imagen', document.querySelector('#previewAfter img') !== null);
    out.ok = out.checks.every((c) => c.ok);
    return out;
  })()`);

  console.log(JSON.stringify(result, null, 2));
  app.exit(result.ok ? 0 : 1);
});
