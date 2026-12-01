export type Page = 'home' | 'manifest' | 'depot' | 'fixes' | 'admin' | 'api' | 'auth';

export const PAGE_PATHS: Record<Page, string> = {
  home: '/',
  manifest: '/manifest',
  depot: '/depot',
  fixes: '/fixes',
  admin: '/admin',
  api: '/api',
  auth: '/auth/callback',
};

export function getPageFromPath(path: string): Page {
  if (path === '/manifest') return 'manifest';
  if (path === '/depot') return 'depot';
  if (path === '/fixes') return 'fixes';
  if (path === '/admin') return 'admin';
  if (path === '/api') return 'api';
  if (path === '/auth/callback') return 'auth';
  return 'home';
}

export function getPathFromPage(page: Page): string {
  return PAGE_PATHS[page];
}

export const NAV_EVENT = 'router-navigate';

export function navigate(page: Page) {
  const path = getPathFromPage(page);
  window.history.pushState({}, '', path);
  window.dispatchEvent(new Event(NAV_EVENT));
  window.scrollTo({ top: 0, behavior: 'smooth' });
}

export function subscribeToRouter(onStoreChange: () => void) {
  window.addEventListener('popstate', onStoreChange);
  window.addEventListener(NAV_EVENT, onStoreChange);
  return () => {
    window.removeEventListener('popstate', onStoreChange);
    window.removeEventListener(NAV_EVENT, onStoreChange);
  };
}
