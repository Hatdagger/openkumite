// The uncompressed game exceeds the 25 MiB static asset limit. Keep the URL used
// by the loader and offline cache, and stream the release bytes without re-encoding.
export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname !== '/pkg/openkumite_bg.wasm' || !['GET', 'HEAD'].includes(request.method)) {
      return env.ASSETS.fetch(request);
    }
    url.pathname += '.gz';
    const asset = await env.ASSETS.fetch(url, { method: request.method });
    if (!asset.ok) return asset;
    const headers = new Headers(asset.headers);
    headers.set('Content-Type', 'application/wasm');
    headers.set('Content-Encoding', 'gzip');
    return new Response(asset.body, { headers, encodeBody: 'manual' });
  },
};
