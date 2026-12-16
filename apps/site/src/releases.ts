// Version numbers, sizes and download links come from GitHub when the page opens, so the site never needs an
// update for a release. Each system gets the newest release that has its file: not every version has a Mac build.

export type Kind = 'exe' | 'dmg' | 'deb' | 'appimage';
export interface Asset { url: string; version: string; bytes: number }
export type Assets = Partial<Record<Kind, Asset>>;
interface Release { tag_name: string; draft: boolean; prerelease: boolean; assets: { name: string; size: number; browser_download_url: string }[] }

const FILE: Record<Kind, RegExp> = { exe: /_x64-setup\.exe$/, dmg: /\.dmg$/, deb: /_amd64\.deb$/, appimage: /_amd64\.AppImage$/ };

/** Picks the published release with the highest version that holds each kind of file. */
export function pickAssets(releases: Release[]): Assets {
  const out: Assets = {};
  const newest = [...releases].sort((p, q) => q.tag_name.localeCompare(p.tag_name, 'en', { numeric: true }));
  for (const kind of Object.keys(FILE) as Kind[]) {
    for (const r of newest) {
      const a = !r.draft && !r.prerelease && r.assets.find((x) => FILE[kind].test(x.name));
      if (a) { out[kind] = { url: a.browser_download_url, version: r.tag_name.replace(/^v/, ''), bytes: a.size }; break; }
    }
  }
  return out;
}

/** Empty when GitHub does not answer: the page then shows no version and links to the release page. */
export async function latestAssets(): Promise<Assets> {
  try {
    const r = await fetch('https://api.github.com/repos/Kasnak/Kasnak/releases?per_page=30');
    return r.ok ? pickAssets((await r.json()) as Release[]) : {};
  } catch {
    return {};
  }
}

export type Os = 'win' | 'mac' | 'linux' | 'phone';
export function osOf(ua: string, touchPoints = 0): Os {
  if (/Android|iPhone|iPad|iPod/i.test(ua) || (/Mac/.test(ua) && touchPoints > 1)) return 'phone';
  if (/Mac/.test(ua)) return 'mac';
  return /Linux|X11/.test(ua) ? 'linux' : 'win';
}
