import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, '..');
const brandDir = path.join(repoRoot, 'assets', 'brand');
const iconsDir = path.join(brandDir, 'icons');
const brand = JSON.parse(fs.readFileSync(path.join(brandDir, 'brand.json'), 'utf8'));

// Icon dùng sẵn trong assets/brand/icons, phục vụ ở /brand/<tên tệp>.
const ICONS = ['favicon.ico', 'favicon-32.png', 'apple-touch-icon.png', 'icon-192.png', 'icon-512.png'];
const MIME = { '.ico': 'image/x-icon', '.png': 'image/png' };

// Tên ngắn trên màn hình chính điện thoại: chữ đầu của tên hiển thị («Lingora»).
const shortName = brand.appName.split(' ')[0];

function manifest() {
  return JSON.stringify(
    {
      name: brand.appName,
      short_name: shortName,
      description: brand.slogan,
      lang: 'vi',
      start_url: '/',
      scope: '/',
      display: 'standalone',
      orientation: 'portrait',
      background_color: brand.colors.background,
      theme_color: brand.colors.theme,
      icons: [
        { src: '/brand/icon-192.png', sizes: '192x192', type: 'image/png', purpose: 'any' },
        { src: '/brand/icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'any' },
      ],
    },
    null,
    2,
  );
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
}

/**
 * Lấy tên, slogan, màu và icon từ assets/brand (không gõ lại ở nơi khác):
 * thay chữ trong index.html, sinh manifest.webmanifest, chép icon vào /brand/.
 */
function lingoraBrand() {
  return {
    name: 'lingora-brand',
    transformIndexHtml: {
      order: 'post',
      handler(html) {
        const out = html
          .replaceAll('{{BRAND_NAME}}', escapeHtml(brand.appName))
          .replaceAll('{{BRAND_SHORT}}', escapeHtml(shortName))
          .replaceAll('{{BRAND_SLOGAN}}', escapeHtml(brand.slogan))
          .replaceAll('{{BRAND_THEME}}', escapeHtml(brand.colors.theme));
        const tags = [
          { tag: 'link', attrs: { rel: 'icon', href: '/brand/favicon.ico', sizes: 'any' }, injectTo: 'head' },
          { tag: 'link', attrs: { rel: 'icon', type: 'image/png', href: '/brand/favicon-32.png' }, injectTo: 'head' },
          { tag: 'link', attrs: { rel: 'apple-touch-icon', href: '/brand/apple-touch-icon.png' }, injectTo: 'head' },
          { tag: 'link', attrs: { rel: 'manifest', href: '/manifest.webmanifest' }, injectTo: 'head' },
        ];
        return { html: out, tags };
      },
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const url = (req.url || '').split('?')[0];
        if (url === '/manifest.webmanifest') {
          res.setHeader('Content-Type', 'application/manifest+json');
          res.end(manifest());
          return;
        }
        const name = url.startsWith('/brand/') ? url.slice('/brand/'.length) : null;
        if (name && ICONS.includes(name)) {
          res.setHeader('Content-Type', MIME[path.extname(name)] || 'application/octet-stream');
          fs.createReadStream(path.join(iconsDir, name)).pipe(res);
          return;
        }
        next();
      });
    },
    generateBundle() {
      for (const name of ICONS) {
        this.emitFile({ type: 'asset', fileName: `brand/${name}`, source: fs.readFileSync(path.join(iconsDir, name)) });
      }
      this.emitFile({ type: 'asset', fileName: 'manifest.webmanifest', source: manifest() });
    },
  };
}

export default defineConfig({
  plugins: [svelte(), lingoraBrand()],
  server: {
    // 16201: cổng dev của giao diện (trong khối 16200–16299), gọi API ở 16200.
    // Bản xem thử (scripts/preview.sh) đổi cổng bằng `--port` và trỏ API qua LINGORA_API_PORT.
    host: '127.0.0.1',
    port: 16201,
    strictPort: true,
    fs: { allow: [repoRoot] },
    proxy: { '/api': `http://127.0.0.1:${process.env.LINGORA_API_PORT || 16200}` },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
});
