import { createServer } from 'node:http';
import { createReadStream, existsSync, readFileSync, statSync } from 'node:fs';
import { dirname, extname, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const publicKeys = ['PUBLIC_SONO_SERVER_URL', 'PUBLIC_PERSONAL_HOSTS', 'PUBLIC_SONOLUS_HOSTS', 'PUBLIC_LOCAL_SITE'];
const mime = { '.wasm': 'application/wasm', '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.json': 'application/json', '.png': 'image/png', '.jpg': 'image/jpeg', '.svg': 'image/svg+xml', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.webp': 'image/webp', '.txt': 'text/plain; charset=utf-8' };

export function createFrontendServer({ directory = resolve(dirname(fileURLToPath(import.meta.url)), 'build'), env = process.env } = {}) {
  const { base } = JSON.parse(readFileSync(resolve(directory, 'service.json'), 'utf8'));
  for (const name of ['index.html', '200.html', '_app']) {
    if (!existsSync(resolve(directory, name))) throw new Error('Frontend is not built. Run npm run build in web/.');
  }
  // Explicit public allowlist: never serialize the process environment.
  const settings = Object.fromEntries(publicKeys.filter(key => env[key] !== undefined).map(key => [key, env[key]]));
  const config = `globalThis.__SONO_CONFIG__=${JSON.stringify(settings)};`;
  return createServer((req, res) => {
    const send = (status, body, type = 'text/plain; charset=utf-8') => {
      res.writeHead(status, { 'Content-Type': type, 'Cache-Control': 'no-store' });
      res.end(req.method === 'HEAD' ? undefined : body);
    };
    if (!['GET', 'HEAD'].includes(req.method)) {
      res.setHeader('Allow', 'GET, HEAD');
      return send(405, 'Method Not Allowed');
    }
    let pathname;
    try { pathname = decodeURIComponent(new URL(req.url, 'http://localhost').pathname); }
    catch { return send(400, 'Bad Request'); }
    if (pathname === '/health') return send(200, '{"status":"healthy"}', 'application/json');
    if (base && pathname === base) {
      res.writeHead(308, { Location: `${base}/${new URL(req.url, 'http://localhost').search}` });
      return res.end();
    }
    if (base && !pathname.startsWith(`${base}/`)) return send(404, 'Not Found');
    pathname = pathname.slice(base.length);
    if (pathname === '/frontend-config.js') return send(200, config, mime['.js']);
    if (pathname.includes('\\') || pathname.includes('\0') || pathname.split('/').some(part => part.startsWith('.'))) return send(404, 'Not Found');
    let file = resolve(directory, `.${pathname === '/' ? '/index.html' : pathname}`);
    if (!file.startsWith(`${resolve(directory)}${sep}`)) return send(404, 'Not Found');
    // Protocol/API paths never resolve to the HTML fallback.
    if (/^\/(?:sonolus|api)(?:\/|$)/.test(pathname) || pathname === '/service.json') return send(404, 'Not Found');
    try {
      if (!statSync(file).isFile()) throw new Error('not a file');
    } catch {
      if (extname(pathname) || pathname.startsWith('/_app/') || !(req.headers.accept ?? '').includes('text/html')) return send(404, 'Not Found');
      file = resolve(directory, '200.html');
    }
    res.writeHead(200, {
      'Content-Type': mime[extname(file)] ?? 'application/octet-stream',
      'Content-Length': statSync(file).size,
      'X-Content-Type-Options': 'nosniff',
      'Cache-Control': pathname.startsWith('/_app/immutable/') || /^\/(?:nse|presentation)\/.*\.(?:zip|scp)$/.test(pathname)
        ? 'public, max-age=31536000, immutable'
        : 'no-cache'
    });
    if (req.method === 'HEAD') return res.end();
    const stream = createReadStream(file);
    stream.on('error', () => res.destroy());
    stream.pipe(res);
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const server = createFrontendServer();
  const port = Number(process.env.PORT ?? 3000);
  server.listen(port, process.env.HOST ?? '0.0.0.0', () => console.log(`Frontend listening on port ${port}`));
  for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => server.close());
}
