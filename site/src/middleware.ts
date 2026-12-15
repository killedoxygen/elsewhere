import { defineMiddleware } from 'astro:middleware';

export const onRequest = defineMiddleware(async ({ url }, next) => {
  const response = await next();
  // Only the production build fingerprints images when their contents change.
  if (import.meta.env.DEV && url.pathname === '/_image') {
    response.headers.set('Cache-Control', 'no-cache');
  }
  return response;
});
