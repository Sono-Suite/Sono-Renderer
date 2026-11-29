import type { Reroute } from '@sveltejs/kit';
import { base } from '$app/paths';
import { publicSetting } from './lib/config.ts';
import { resolveSitePath } from './lib/routing/site.ts';

export const reroute: Reroute = ({ url }) => {
  const localSite = publicSetting('PUBLIC_LOCAL_SITE') ?? 'personal';
  if (localSite !== 'personal' && localSite !== 'sonolus') {
    throw new Error('PUBLIC_LOCAL_SITE must be personal or sonolus.');
  }
  return resolveSitePath(url, {
    personalHosts: publicSetting('PUBLIC_PERSONAL_HOSTS') ?? 'nexint.ca,www.nexint.ca',
    sonolusHosts: publicSetting('PUBLIC_SONOLUS_HOSTS') ?? 'sono.nexint.ca',
    localSite,
    basePath: base
  });
};
