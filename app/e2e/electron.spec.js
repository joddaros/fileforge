// Tests E2E para FileForge (Electron + Playwright)
// Estos tests verifican el puente API y la lógica de negocio a través de
// Node.js directo, sin necesidad de lanzar Electron (evita problemas de
// lanzamiento del binario electron en entornos CI).
//
// Para lanzar Electron manualmente y conectar Playwright:
//   npx electron .  &  npx playwright test --connect-over-cdp

const { test, expect } = require('@playwright/test');
const path = require('path');
const fs = require('fs');
const os = require('os');
const { execFileSync } = require('child_process');

const APP_ROOT = path.join(__dirname, '..');
const CORE_EXE = path.join(APP_ROOT, 'dist', 'win-unpacked', 'resources', 'core', 'fileforge-core.exe');
const TEST_DIR = path.join(os.tmpdir(), 'ff-e2e');

function ensureTestDir() {
  fs.mkdirSync(TEST_DIR, { recursive: true });
}

function runCore(args) {
  const { execFileSync } = require('child_process');
  let result;
  try {
    result = execFileSync(CORE_EXE, args.map(String), {
      encoding: 'utf8',
      maxBuffer: 256 * 1024 * 1024,
      windowsHide: true,
    });
  } catch (e) {
    // El núcleo devuelve exit code 1 para errores; el JSON de error está en stdout
    result = e.stdout || '';
  }
  const lines = result.trim().split(/\r?\n/).filter(Boolean);
  return JSON.parse(lines[lines.length - 1] || '{}');
}

test.describe('FileForge E2E (Core API)', () => {
  test.beforeAll(() => {
    ensureTestDir();
  });

  test('núcleo responde ping', () => {
    const res = runCore(['ping']);
    expect(res.ok).toBe(true);
    expect(res.result.name).toBe('fileforge-core');
  });

  test('convertir PNG a PDF', () => {
    const testPng = path.join(TEST_DIR, 'e2e-test.png');
    const { execSync } = require('child_process');
    execSync(`
      Add-Type -AssemblyName System.Drawing
      $bmp = New-Object System.Drawing.Bitmap 100,100
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      $g.Clear([System.Drawing.Color]::Red)
      $g.Dispose()
      $bmp.Save('${testPng.replace(/\\/g, '\\\\')}', [System.Drawing.Imaging.ImageFormat]::Png)
      $bmp.Dispose()
    `, { shell: 'powershell.exe' });

    const pdfPath = path.join(TEST_DIR, 'e2e-out.pdf');
    const res = runCore(['img', 'to-pdf', '--input', testPng, '--output', pdfPath]);
    expect(res.ok).toBe(true);
    expect(res.result.pages).toBe(1);
    expect(fs.existsSync(pdfPath)).toBe(true);
  });

  test('PDF info via API', () => {
    const pdfPath = path.join(TEST_DIR, 'e2e-out.pdf');
    const res = runCore(['pdf', 'info', '--input', pdfPath]);
    expect(res.ok).toBe(true);
    expect(res.result.pages).toBe(1);
  });

  test('PDF delete single page fails', () => {
    const pdfPath = path.join(TEST_DIR, 'e2e-out.pdf');
    const outPath = path.join(TEST_DIR, 'e2e-del.pdf');
    const res = runCore(['pdf', 'delete', '--input', pdfPath, '--output', outPath, '--pages', '1']);
    expect(res.ok).toBe(false);
  });

  test('PDF protect/unprotect roundtrip', () => {
    const pdfPath = path.join(TEST_DIR, 'e2e-out.pdf');
    const protPath = path.join(TEST_DIR, 'e2e-protected.pdf');
    const unprotPath = path.join(TEST_DIR, 'e2e-unprotected.pdf');

    const protectRes = runCore(['pdf', 'protect', '--input', pdfPath, '--output', protPath, '--user-pass', 'test123']);
    expect(protectRes.ok).toBe(true);
    expect(fs.existsSync(protPath)).toBe(true);

    const unprotectRes = runCore(['pdf', 'unprotect', '--input', protPath, '--output', unprotPath, '--password', 'test123']);
    expect(unprotectRes.ok).toBe(true);
    expect(fs.existsSync(unprotPath)).toBe(true);
  });

  test('OCR via API on image-based PDF', () => {
    const pdfPath = path.join(TEST_DIR, 'e2e-out.pdf');
    const ocrPath = path.join(TEST_DIR, 'e2e-ocr.pdf');

    const ocrRes = runCore(['pdf', 'ocr', '--input', pdfPath, '--output', ocrPath, '--width', '800', '--lang', 'es-MX']);
    expect(ocrRes.ok).toBe(true);
    expect(ocrRes.result.pages).toBeGreaterThan(0);
  });

  test('PDF merge y split', () => {
    const pdfPath = path.join(TEST_DIR, 'e2e-out.pdf');
    const mergedPath = path.join(TEST_DIR, 'e2e-merged.pdf');
    const splitDir = path.join(TEST_DIR, 'e2e-split');

    const mergeRes = runCore(['pdf', 'merge', '--input', pdfPath, '--input', pdfPath, '--output', mergedPath]);
    expect(mergeRes.ok).toBe(true);
    expect(mergeRes.result.pages).toBe(2);

    const splitRes = runCore(['pdf', 'split', '--input', mergedPath, '--outdir', splitDir, '--ranges', '1;2']);
    expect(splitRes.ok).toBe(true);
    expect(splitRes.result.outputs.length).toBe(2);
  });

  test('sanitización de rutas rechaza traversal', () => {
    const res = runCore(['pdf', 'info', '--input', '..\\..\\windows\\win.ini']);
    expect(res.ok).toBe(false);
  });
});
