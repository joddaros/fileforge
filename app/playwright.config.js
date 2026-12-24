// Playwright config for FileForge E2E tests
// Ejecutar: npx playwright test

module.exports = {
  testDir: './e2e',
  timeout: 120000,
  expect: {
    timeout: 10000,
  },
  reporter: 'list',
  use: {
    headless: true,
    launchOptions: {
      args: ['--no-sandbox', '--disable-setuid-sandbox'],
    },
  },
};
