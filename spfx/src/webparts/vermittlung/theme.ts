/**
 * Design der Konsole: Farbschema (dunkel oder hell), Akzent- und Kopffarbe, Ecken, Schriften
 * und Logo. Ergebnis sind CSS-Variablen für das Wurzelelement und optional @font-face-Regeln.
 *
 * Schriften und Logo dürfen nur von derselben SharePoint-Umgebung kommen (keine externen
 * Quellen). Akzentfarben werden so angepasst, dass Text darauf und daneben lesbar bleibt
 * (Kontrast mindestens 4,5:1).
 */

export interface IDesign {
  /** dark (Vorgabe) oder light */
  scheme?: string;
  /** Akzentfarbe, z. B. #f2c14e */
  accent?: string;
  /** Farbe des Kopfs */
  header?: string;
  /** eckige statt runde Ecken */
  square?: boolean;
  /** Schrift für Text und Titel (Familienname) */
  font?: string;
  headFont?: string;
  /** Schriftdateien (woff2/woff) auf derselben SharePoint-Umgebung */
  fontUrl?: string;
  headFontUrl?: string;
  /** Logo (png, svg, jpg, webp) auf derselben SharePoint-Umgebung */
  logoUrl?: string;
  /** Titel statt «Vermittlung» */
  title?: string;
}

export interface ITheme {
  vars: Record<string, string>;
  /** @font-face-Regeln (leer, wenn keine Schriftdateien angegeben) */
  fontCss: string;
  logoUrl?: string;
  title?: string;
}

const HEX = /^#[0-9a-f]{6}$/i;

const DARK: Record<string, string> = {
  '--bg': '#14181d',
  '--side': '#1a1f26',
  '--card': '#20262f',
  '--line': '#2c3540',
  '--line2': '#3a4552',
  '--text': '#ffffff',
  '--soft': '#d5dde5',
  '--lead': '#c4ced8',
  '--sub': '#a8b4c0',
  '--good': '#9bb7d4',
  '--bad': '#f08a6c',
  '--free': '#6ccb8b',
  '--badBg': '#2a1f1d'
};

const LIGHT: Record<string, string> = {
  '--bg': '#ffffff',
  '--side': '#f4f4f4',
  '--card': '#ffffff',
  '--line': '#e3e3e3',
  '--line2': '#bdbdbd',
  '--text': '#1a1a1a',
  '--soft': '#333333',
  '--lead': '#3d3d3d',
  '--sub': '#555555',
  '--good': '#1f5f8f',
  '--bad': '#b3261e',
  '--free': '#1f7a52',
  '--badBg': '#fdecea'
};

function rgb(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function hex([r, g, b]: [number, number, number]): string {
  const c = (v: number): string => Math.max(0, Math.min(255, Math.round(v))).toString(16);
  const c2 = (v: number): string => `0${c(v)}`.slice(-2);
  return `#${c2(r)}${c2(g)}${c2(b)}`;
}

function luminance(h: string): number {
  const [r, g, b] = rgb(h).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

/** Farbe Richtung Ziel mischen (0 = unverändert, 1 = Ziel) */
function mix(a: string, b: string, k: number): string {
  const [x, y] = [rgb(a), rgb(b)];
  return hex([x[0] + (y[0] - x[0]) * k, x[1] + (y[1] - x[1]) * k, x[2] + (y[2] - x[2]) * k]);
}

/** Farbe aufhellen bzw. abdunkeln, bis sie auf dem Hintergrund 4,5:1 erreicht */
export function readable(color: string, bg: string): string {
  const toward = luminance(bg) > 0.4 ? '#000000' : '#ffffff';
  let c = color;
  for (let i = 1; i <= 20 && contrast(c, bg) < 4.5; i++) c = mix(color, toward, i / 20);
  return c;
}

/** Schwarz oder Weiss, je nachdem was auf der Farbe besser lesbar ist */
function onColor(c: string): string {
  return contrast('#ffffff', c) >= contrast('#1a1a1a', c) ? '#ffffff' : '#1a1a1a';
}

/** Adresse nur, wenn sie auf derselben Umgebung liegt (relativ oder gleicher Host) */
export function sameOrigin(url: string | undefined, origin: string, ext: RegExp): string | undefined {
  const u = (url || '').trim();
  if (!u) return undefined;
  try {
    const parsed = new URL(u, origin);
    if (parsed.origin !== origin || parsed.protocol !== 'https:' || !ext.test(parsed.pathname)) return undefined;
    return parsed.href;
  } catch {
    return undefined;
  }
}

/** Schriftname ohne Zeichen, die CSS sprengen könnten */
function fontName(f: string | undefined): string | undefined {
  const v = (f || '').trim();
  return v && /^[A-Za-zÀ-ÿ0-9 _-]{1,60}$/.test(v) ? v : undefined;
}

export function buildTheme(d: IDesign, origin: string): ITheme {
  const light = d.scheme === 'light';
  const base = light ? LIGHT : DARK;
  const vars: Record<string, string> = { ...base };
  const bg = base['--bg'];

  const accentIn = HEX.test(d.accent || '') ? (d.accent as string) : light ? '#b85f00' : '#f2c14e';
  const accent = readable(accentIn, bg);
  vars['--gold'] = accent;
  vars['--gold2'] = mix(accent, light ? '#000000' : '#ffffff', 0.15);
  vars['--onAccent'] = onColor(accent);
  vars['--onBad'] = onColor(base['--bad']);

  const head = HEX.test(d.header || '') ? (d.header as string) : base['--side'];
  const headText = onColor(head);
  vars['--head'] = head;
  vars['--headText'] = headText;
  vars['--headSub'] = mix(headText, head, 0.3);
  vars['--headLine'] = mix(head, headText, 0.18);
  vars['--round'] = d.square ? '0' : '1';
  vars['--scheme'] = light ? 'light' : 'dark';

  const fallback = "'Segoe UI', system-ui, sans-serif";
  const fontUrl = sameOrigin(d.fontUrl, origin, /\.(woff2?)$/i);
  const headUrl = sameOrigin(d.headFontUrl, origin, /\.(woff2?)$/i);
  const font = fontName(d.font);
  const headFont = fontName(d.headFont);
  let fontCss = '';
  if (fontUrl) {
    fontCss += `@font-face{font-family:'VermittlungText';src:url('${encodeURI(fontUrl)}');font-weight:100 900;font-display:swap}`;
  }
  if (headUrl) {
    fontCss += `@font-face{font-family:'VermittlungTitel';src:url('${encodeURI(headUrl)}');font-weight:100 900;font-display:swap}`;
  }
  const text = fontUrl ? "'VermittlungText'" : font ? `'${font}'` : '';
  const title = headUrl ? "'VermittlungTitel'" : headFont ? `'${headFont}'` : '';
  vars['--font'] = text ? `${text}, ${fallback}` : fallback;
  vars['--fontHead'] = title ? `${title}, ${vars['--font']}` : vars['--font'];

  const titleText = (d.title || '').trim().slice(0, 40);
  return {
    vars,
    fontCss,
    logoUrl: sameOrigin(d.logoUrl, origin, /\.(png|svg|jpe?g|webp)$/i),
    title: titleText || undefined
  };
}
