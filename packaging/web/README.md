# Hosting MathCraft for the web

`mathcraft-web-<version>.zip` holds a self-contained static site in `mathcraft-web-<version>/`.
Upload its contents to any static file host. All URLs are relative, so it works at a domain root
or under a path prefix.

Requirements: serve `.wasm` as `application/wasm` and `.js` as `text/javascript`, and enable gzip
or Brotli for `.wasm`, `.js` and `.html`. `_headers` and `.htaccess` are sample rules for
Netlify/Cloudflare Pages and Apache.

Preferences and the notebook library are kept in browser `localStorage`. Import/export uses the
browser file picker and downloads. WebGPU is used where available, with WebGL2 fallback.
