export interface SiteRoutingConfig {
  personalHosts: string;
  sonolusHosts: string;
  localSite: 'personal' | 'sonolus';
  basePath?: string;
}

const LOCAL_HOSTNAMES = ['localhost', '127.0.0.1', '[::1]', 'sono.localhost'];

const hostList = (hosts: string) => hosts.split(',').map((host) => host.trim().toLowerCase()).filter(Boolean);

// Pure helper shared by universal rerouting and its tests. URL.hostname excludes ports.
export function resolveSitePath(url: URL, config: SiteRoutingConfig): string | undefined {
  const hostname = url.hostname.toLowerCase();
  const personal = hostList(config.personalHosts);
  const sonolus = hostList(config.sonolusHosts);
  if (personal.some((host) => sonolus.includes(host))) {
    throw new Error('Personal and Sonolus hostname lists must not overlap.');
  }
  let site: SiteRoutingConfig['localSite'];
  // `sono.localhost` is the host WebView2 (Windows) assigns to the desktop shell's
  // `sono://localhost` custom protocol; it is local, never a public site host.
  if (LOCAL_HOSTNAMES.includes(hostname)) {
    site = config.localSite;
  } else if (personal.includes(hostname)) {
    site = 'personal';
  } else if (sonolus.includes(hostname)) {
    site = 'sonolus';
  } else {
    const basePath = config.basePath?.replace(/\/+$/, '') ?? '';
    return `${basePath}/_site/unknown-host`;
  }

  // Reroute receives the public path including SvelteKit's configured base.
  // Keep that prefix on the internal path so the router can strip it again,
  // while leaving the address bar on the original public URL.
  const basePath = config.basePath?.replace(/\/+$/, '') ?? '';
  let publicPath = url.pathname;
  if (basePath) {
    if (publicPath === basePath || publicPath === `${basePath}/`) publicPath = '/';
    else if (publicPath.startsWith(`${basePath}/`)) publicPath = publicPath.slice(basePath.length);
    else return undefined;
  }

  // const internalPath = `${site === 'personal' ? '/_site' : '/_sonolus'}${publicPath === '/' ? '' : publicPath}`;
  const internalPath = `/_site${publicPath === '/' ? '' : publicPath}`;
  return `${basePath}${internalPath}`;
}
