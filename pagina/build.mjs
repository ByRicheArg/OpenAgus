// Arma la página web de Open Agus en pagina/dist:  node pagina/build.mjs
// Sin dependencias. Toma las capturas de docs/capturas, las notas de NOVEDADES.md (y CHANGELOG.md
// para el inglés) y la última versión publicada en GitHub, así se actualiza sola con cada release.
//   SIN_RED=1   no le pregunta a GitHub (usa la versión de Cargo.toml)

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";
import { IMG, en, es } from "./textos.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..");
const out = path.join(here, "dist");
const REPO = "agustinrichettajuan-collab/OpenAgus";
const GH = `https://github.com/${REPO}`;
const YT = "https://www.youtube.com/@ElRishe";
const SITE = "https://agustinrichettajuan-collab.github.io/OpenAgus/";

const read = (f) => fs.readFileSync(path.join(root, f), "utf8");
const write = (f, data) => {
  const p = path.join(out, f);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, data);
};
const text = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

fs.rmSync(out, { recursive: true, force: true });

// ---- lo último publicado
let latest = { v: read("Cargo.toml").match(/^version = "(.*)"/m)[1], url: `${GH}/releases/latest`, mb: 0 };
if (!process.env.SIN_RED) {
  const headers = { accept: "application/vnd.github+json", ...(process.env.GITHUB_TOKEN ? { authorization: `Bearer ${process.env.GITHUB_TOKEN}` } : {}) };
  const r = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers }).catch(() => null);
  if (r?.ok) {
    const j = await r.json();
    const zip = j.assets.find((a) => /^OpenAgus-.*windows.*\.zip$/i.test(a.name));
    latest = { v: j.tag_name.replace(/^v/, ""), url: zip?.browser_download_url ?? j.html_url, mb: Math.round((zip?.size ?? 0) / 1e6) };
  } else console.warn("GitHub no contestó: el botón lleva a la última versión");
}

// ---- imágenes: con su medida, para que la página no salte al cargar
const size = (b) => {
  for (let i = 2; i < b.length; ) {
    const [m, n] = [b[i + 1], b.readUInt16BE(i + 2)];
    if (m >= 0xc0 && m <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(m)) return [b.readUInt16BE(i + 7), b.readUInt16BE(i + 5)];
    i += 2 + n;
  }
  throw new Error("no es un jpg");
};
const pics = new Map();
const pic = (file) => {
  if (!pics.has(file)) {
    const data = fs.readFileSync(path.join(root, file));
    const name = `img/${path.basename(file, ".jpg")}-${crypto.createHash("sha1").update(data).digest("hex").slice(0, 8)}.jpg`;
    write(name, data);
    pics.set(file, { name, wh: size(data) });
  }
  return pics.get(file);
};

// ---- las notas: título y puntos con nombre de las últimas versiones
const versions = (file) => {
  const all = read(file).split(/^## (?=\d)/m).slice(1).map((s) => {
    const [head, ...body] = s.split("\n");
    const [v, date] = head.split(" - ");
    return { v: v.trim(), date: date?.trim(), body: body.join("\n") };
  });
  const from = all.findIndex((x) => x.v === latest.v);
  return all.slice(Math.max(from, 0), Math.max(from, 0) + 3);
};
const inline = (s) => text(s).replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>").replace(/`(.+?)`/g, "<code>$1</code>").replace(/\[(.+?)\]\((https:[^)]+)\)/g, '<a href="$2">$1</a>');
const notes = {
  es: (x) => x.body.split(/^### /m).slice(1).map((s) => { const [h, ...b] = s.split("\n"); return { h: h.trim(), li: b.filter((l) => l.startsWith("- ")).map((l) => l.slice(2)) }; }).filter((s) => !/tener en cuenta/i.test(s.h)),
  en: (x) => [{ h: "", li: x.body.split("\n").filter((l) => l.startsWith("- ")).map((l) => l.slice(2)) }],
};

const css = fs.readFileSync(path.join(here, "recursos/estilo.css"), "utf8");
const v = crypto.createHash("sha1").update(css).digest("hex").slice(0, 8);
write(`recursos/estilo-${v}.css`, css);
for (const f of ["archivo.woff2", "archivo-LICENSE.txt"]) write(`recursos/${f}`, fs.readFileSync(path.join(here, "recursos", f)));
write("recursos/logo.svg", read("assets/logos/openmapper-wordmark-mono-dark.svg"));
write("recursos/logo-claro.svg", read("assets/logos/openmapper-wordmark-light.svg"));
write("icono.svg", read("assets/icons/app/openmapper.svg"));
write("icono.png", fs.readFileSync(path.join(root, "assets/icons/app/openmapper-256.png")));
write("tarjeta.png", fs.readFileSync(path.join(root, "assets/logos/social-preview.png")));

const bus = `<svg class="bus" viewBox="0 0 40 104" aria-hidden="true"><rect x="0" y="80" width="40" height="9" rx="3" fill="#14161a"/><rect x="2" y="1" width="36" height="102" rx="7" fill="#fff"/><path d="M2 30h36v44H2z" fill="#6cc0ff"/><path d="M2 26h36v4H2zM2 74h36v4H2z" fill="#ffc94a"/><path d="M6 88h28l-2 10H8z" fill="#2d3138"/><rect x="8" y="5" width="24" height="4" rx="2" fill="#2d3138"/><rect x="12" y="38" width="16" height="22" rx="2" fill="#fff"/><path d="M15 43h10M15 49h10M15 55h10" stroke="#9aa3ad" stroke-width="2"/></svg>`;

function page(t) {
  const up = t.lang === "es" ? "" : "../";
  const img = (key, alt, { eager = false, cls = "" } = {}) => {
    const { name, wh } = pic(IMG[key] ?? key);
    return `<a class="foto ${cls}" href="${up}${name}"><img src="${up}${name}" width="${wh[0]}" height="${wh[1]}" alt="${text(alt)}"${eager ? ' fetchpriority="high"' : ' loading="lazy" decoding="async"'}></a>`;
  };
  const fig = ([key, cap], cls = "", low = []) => `<figure class="${cls}">${img(key, cap, { cls: low.includes(key) ? "baja" : "" })}<figcaption>${text(cap)}</figcaption></figure>`;
  const day = (d) => { const [, m, n] = d.split("-").map(Number); return t.date(n, t.months[m - 1]); };
  const stop = (s) => `
<section class="parada" id="${s.id}">
  <div class="dicho"><h2>${text(s.h)}</h2>${s.p.map((p) => `<p>${text(p)}</p>`).join("")}</div>
  ${s.big ? fig(s.big, "grande", s.low) : ""}
  ${s.wide ? fig(s.wide, "grande", s.low) : ""}
  ${s.side ? fig(s.side, "chica") : ""}
  ${s.pair ? `<div class="par">${s.pair.map((p) => fig(p, "", s.low)).join("")}</div>` : ""}
  ${s.gallery ? `<div class="lugares">${s.gallery.map((p) => fig(p)).join("")}</div>` : ""}
</section>`;
  const news = versions(t.lang === "es" ? "NOVEDADES.md" : "CHANGELOG.md").map((x, i) => `
<details class="version"${i ? "" : " open"}><summary>${text(t.news.ver(x.v, day(x.date)))}</summary>
${notes[t.lang](x).map((s) => `${s.h ? `<h3>${text(s.h)}</h3>` : ""}<ul>${s.li.map((l) => `<li>${inline(l)}</li>`).join("")}</ul>`).join("")}
</details>`).join("");
  const url = SITE + (t.lang === "es" ? "" : "en/");
  const boton = `<a class="boton" href="${latest.url}">${t.download}</a>`;
  return `<!doctype html>
<html lang="${t.lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${text(t.title)}</title>
<meta name="description" content="${text(t.description)}">
<link rel="canonical" href="${url}">
<link rel="alternate" hreflang="es" href="${SITE}"><link rel="alternate" hreflang="en" href="${SITE}en/">
<meta property="og:type" content="website"><meta property="og:url" content="${url}">
<meta property="og:title" content="${text(t.title)}"><meta property="og:description" content="${text(t.description)}">
<meta property="og:image" content="${SITE}tarjeta.png"><meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#6cc0ff">
<link rel="icon" href="${up}icono.svg" type="image/svg+xml"><link rel="apple-touch-icon" href="${up}icono.png">
<link rel="preload" href="${up}recursos/archivo.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${up}recursos/estilo-${v}.css">
</head>
<body>
<a class="saltar" href="#calles">${t.skip}</a>
<div class="recorrido">
<div class="calle" aria-hidden="true">${bus}</div>
<header class="cabeza">
  <div class="barra">
    <a class="logo" href="./"><img src="${up}recursos/logo.svg" alt="Open Agus" width="190" height="40"></a>
    <nav>${t.nav.map(([h, l]) => `<a href="${h}">${l}</a>`).join("")}<a href="${YT}">YouTube</a><a href="${GH}">GitHub</a><a href="${t.other.href}" hreflang="${t.other.lang}" lang="${t.other.lang}">${t.other.label}</a></nav>
  </div>
  <h1>${text(t.h1)}</h1>
  <p class="bajada">${text(t.lead)}</p>
  <p class="bajar">${boton}<span>${text(latest.mb ? t.version(latest.v, latest.mb) : t.versionPlain)}</span></p>
  <p class="autor">${t.by}. <a href="${YT}">${t.channel}</a></p>
</header>
<main>
<figure class="portada">${img("plaza", t.heroAlt, { eager: true })}<figcaption>${text(t.heroCap)}</figcaption></figure>
${t.stops.map(stop).join("")}
<section class="parada" id="novedades"><div class="dicho"><h2>${t.news.h}</h2></div>${news}<p class="mas"><a href="${GH}/releases">${t.news.all}</a></p></section>
<section class="parada" id="preguntas"><div class="dicho"><h2>${t.faq.h}</h2></div>${t.faq.q.map(([q, a]) => `<details class="pregunta"><summary>${text(q)}</summary><p>${a}</p></details>`).join("")}</section>
<section class="parada terminal" id="descargar">
  <h2>${t.get.h}</h2>
  <ol>${t.get.steps.map((s) => `<li>${s}</li>`).join("")}</ol>
  <p class="bajar">${boton}<a class="otro" href="${GH}">${t.source}</a></p>
  <p class="nota">${text(t.get.note)}</p>
</section>
</main>
</div>
<footer class="pie"><img src="${up}recursos/logo-claro.svg" alt="Open Agus" width="150" height="32">${t.foot.map((p) => `<p>${p}</p>`).join("")}</footer>
</body>
</html>
`;
}

write("index.html", page(es));
write("en/index.html", page(en));
write("404.html", page(es).replace(/(href|src)="(?!https?:|#)(\.\/)?/g, `$1="${SITE}`));
write("sitemap.xml", `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"><url><loc>${SITE}</loc></url><url><loc>${SITE}en/</loc></url></urlset>\n`);
write(".nojekyll", "");
console.log(`Página lista: versión ${latest.v}, ${pics.size} imágenes`);
