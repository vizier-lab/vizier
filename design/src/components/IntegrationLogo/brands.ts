/**
 * Integration logos: the tile colour and glyph of each integration kind, from
 * vizier's assets/integrations/*.svg (64-unit grid, 14-unit corner). Brand
 * colours are the one exception to "tokens only" and live only here.
 */

export type IntegrationBrand = {
  name: string;
  bg: string;
  /** Inner SVG markup (without the tile), drawn in white on the 64-unit grid. */
  glyph: string;
};

export const integrationBrands: Record<string, IntegrationBrand> = {
  discord: { name: "Discord", bg: "#5865f2", glyph: `<path d="M18 22c4-3 8-4 9-4l1 2c3-.5 5-.5 8 0l1-2c1 0 5 1 9 4 3 6 4 12 4 18-3 3-7 4-9 4l-2-3c1-.4 2-1 3-1.6-6 3-14 3-20 0 1 .6 2 1.2 3 1.6l-2 3c-2 0-6-1-9-4 0-6 1-12 4-18z" fill="#fff"/><circle cx="26" cy="34" r="3.2" fill="#5865f2"/><circle cx="38" cy="34" r="3.2" fill="#5865f2"/>` },
  telegram: { name: "Telegram", bg: "#2aabee", glyph: `<path d="M14 31.5 47 18.5c1.6-.6 3 .4 2.5 2.8l-5.6 26.4c-.4 1.9-1.6 2.3-3.2 1.4l-8.6-6.3-4.2 4c-.5.5-.9.9-1.8.9l.6-8.8 16-14.5c.7-.6-.2-1-1.1-.4L21.8 36.4l-8.5-2.7c-1.8-.6-1.9-1.8.7-2.2z" fill="#fff"/>` },
  whatsapp: { name: "WhatsApp", bg: "#25d366", glyph: `<path transform="translate(14 14) scale(1.5)" d="M17.472 14.382c-.297-.149-1.758-.867-2.03-.967-.273-.099-.471-.148-.67.15-.197.297-.767.966-.94 1.164-.173.199-.347.223-.644.075-.297-.15-1.255-.463-2.39-1.475-.883-.788-1.48-1.761-1.653-2.059-.173-.297-.018-.458.13-.606.134-.133.298-.347.446-.52.149-.174.198-.298.298-.497.099-.198.05-.371-.025-.52-.075-.149-.669-1.612-.916-2.207-.242-.579-.487-.5-.669-.51-.173-.008-.371-.01-.57-.01-.198 0-.52.074-.792.372-.272.297-1.04 1.016-1.04 2.479 0 1.462 1.065 2.875 1.213 3.074.149.198 2.096 3.2 5.077 4.487.709.306 1.262.489 1.694.625.712.227 1.36.195 1.871.118.571-.085 1.758-.719 2.006-1.413.248-.694.248-1.289.173-1.413-.074-.124-.272-.198-.57-.347m-5.421 7.403h-.004a9.87 9.87 0 01-5.031-1.378l-.361-.214-3.741.982.998-3.648-.235-.374a9.86 9.86 0 01-1.51-5.26c.001-5.45 4.436-9.884 9.888-9.884 2.64 0 5.122 1.03 6.988 2.898a9.825 9.825 0 012.893 6.994c-.003 5.45-4.437 9.884-9.885 9.884m8.413-18.297A11.815 11.815 0 0012.05 0C5.495 0 .16 5.335.157 11.892c0 2.096.547 4.142 1.588 5.945L.057 24l6.305-1.654a11.882 11.882 0 005.683 1.448h.005c6.554 0 11.89-5.335 11.893-11.893a11.821 11.821 0 00-3.48-8.413Z" fill="#fff"/>` },
  brave_search: { name: "Brave Search", bg: "#fb542b", glyph: `<circle cx="28" cy="28" r="13" fill="none" stroke="#fff" stroke-width="5"/><path d="M37.5 37.5 50 50" stroke="#fff" stroke-width="6" stroke-linecap="round"/>` },
  searxng: { name: "SearXNG", bg: "#3050ff", glyph: `<circle cx="28" cy="28" r="13" fill="none" stroke="#fff" stroke-width="5"/><circle cx="28" cy="28" r="5" fill="#fff"/><path d="M37.5 37.5 50 50" stroke="#fff" stroke-width="6" stroke-linecap="round"/>` },
  office: { name: "Office", bg: "#2b579a", glyph: `<path d="M20 14h17l9 9v27a2 2 0 0 1-2 2H20a2 2 0 0 1-2-2V16a2 2 0 0 1 2-2z" fill="#fff"/><path d="M37 14v9h9" fill="#a9c1e8"/><path d="M24 32h16M24 38h16M24 44h10" stroke="#2b579a" stroke-width="3" stroke-linecap="round"/>` },
  shell: { name: "Shell", bg: "#52525b", glyph: `<path d="M18 23l9 9-9 9" fill="none" stroke="#fff" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M32 44h14" stroke="#fff" stroke-width="4.5" stroke-linecap="round"/>` },
  http: { name: "HTTP", bg: "#5b7be8", glyph: `<circle cx="32" cy="32" r="15" fill="none" stroke="#fff" stroke-width="4"/><path d="M17 32h30M32 17c5 5 7 10 7 15s-2 10-7 15c-5-5-7-10-7-15s2-10 7-15z" fill="none" stroke="#fff" stroke-width="3.5" stroke-linecap="round"/>` },
  web_browser: { name: "Web browser", bg: "#0f766e", glyph: `<rect x="13" y="15" width="38" height="34" rx="5" fill="none" stroke="#fff" stroke-width="4"/><path d="M13 25h38" stroke="#fff" stroke-width="4"/><circle cx="20" cy="20" r="1.8" fill="#fff"/><circle cx="26" cy="20" r="1.8" fill="#fff"/>` },
  computer_use: { name: "Companion", bg: "#4338ca", glyph: `<path d="M51 27V19a5 5 0 0 0-5-5H18a5 5 0 0 0-5 5v26a5 5 0 0 0 5 5h11" fill="none" stroke="#fff" stroke-width="4" stroke-linecap="round"/><path d="M31 31l21 8-9 3.6L39.4 52z" fill="#fff" stroke="#fff" stroke-width="3" stroke-linejoin="round"/>` },
  metavizier: { name: "Metavizier", bg: "#27272a", glyph: `<g fill="none" stroke="#fff" stroke-width="4.5" stroke-linecap="round"><circle cx="32" cy="19" r="5.5"/><circle cx="19" cy="44" r="5.5"/><circle cx="45" cy="44" r="5.5"/><path d="M29.4 24 22 38.8M34.6 24 42 38.8M24.8 44h14.4"/></g>` },
  mcp: { name: "MCP", bg: "#1f2937", glyph: `<path d="M20 38 36 22a5.7 5.7 0 0 1 8 8L30 44M26 32l10-10a5.7 5.7 0 0 1 8 8M28 46l14-14a5.7 5.7 0 0 0-8-8" fill="none" stroke="#fff" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"/>` },
};
