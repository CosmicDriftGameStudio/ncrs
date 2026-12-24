// Panorama-style Mac App Store stills: one strip, sliced into 2880x1800 images, so windows and
// cutouts cross the seams. Usage: bun panorama.ts [outDir] [screenshotsDir]
// Screenshot files are <screenshotsDir>/<locale>-<shot>.png (2560x1600); crops and cutouts are fractions.
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { chromium } from "playwright";

export const W = 2880;
export const H = 1800;
export const SRC_W = 2560;
export const SRC_H = 1600;
const outRoot = (import.meta.main ? process.argv[2] : undefined) ?? resolve(import.meta.dir, "../../target/store-media");
export const shotsDir = (import.meta.main ? process.argv[3] : undefined) ?? resolve(import.meta.dir, "../../docs/store-screenshots");

export type Locale = "de" | "en";
type Text = { title: string; headline: string; sub: string };
type Cutout = [x: number, y: number, w: number, h: number];
// The window shows a crop of the screenshot with the screenshot's own aspect, so only x, y and width are given.
type Crop = [x: number, y: number, w: number];
export type Slide = { shot: string; crop: Crop; cutout: Cutout; cutPos?: [left: number, top: number]; cutW?: number; text: Record<Locale, Text> };

export const slides: Slide[] = [
  {
    shot: "01-filing",
    crop: [0, 0, 0.58],
    cutout: [0.503, 0.7835, 0.49, 0.1365],
    text: {
      de: {
        title: "ncrs — Einsortieren",
        headline: "Deine Papiere landen im richtigen Ordner.",
        sub: "Du siehst vorher, wohin jede Datei gehört. Verschoben wird erst nach deinem OK.",
      },
      en: {
        title: "ncrs — Filing",
        headline: "Your paperwork lands in the right folder.",
        sub: "See where every file belongs first. Nothing moves until you say OK.",
      },
    },
  },
  {
    shot: "02-search",
    crop: [0, 0, 0.58],
    cutout: [0, 0.273, 0.466, 0.2275],
    cutPos: [0.585, 0.08],
    cutW: 1250,
    text: {
      de: {
        title: "ncrs — Suche",
        headline: "Jede Rechnung wiederfinden, auch gescannte.",
        sub: "Nach Absender, Art und Jahr, mit der Summe der Beträge.",
      },
      en: {
        title: "ncrs — Search",
        headline: "Find every invoice again, scanned ones too.",
        sub: "By sender, kind and year, with the total of the amounts.",
      },
    },
  },
  {
    shot: "03-mail",
    crop: [0, 0, 0.62],
    cutout: [0, 0.786, 0.46, 0.123],
    text: {
      de: {
        title: "ncrs — Mail",
        headline: "Mail-Anhänge landen bei deinen Papieren.",
        sub: "Gmail, Outlook oder IMAP, gelesen auf deinem Rechner.",
      },
      en: {
        title: "ncrs — Mail",
        headline: "Mail attachments join your paperwork.",
        sub: "Gmail, Outlook or IMAP, read on your computer.",
      },
    },
  },
  {
    shot: "04-space",
    crop: [0, 0, 0.6],
    cutout: [0, 0.07, 0.3, 0.15],
    text: {
      de: {
        title: "ncrs — Platz",
        headline: "Sieh, warum die Platte voll ist.",
        sub: "Der sichere Teil geht mit einem Klick, über deine eigenen Dateien entscheidest du.",
      },
      en: {
        title: "ncrs — Free up space",
        headline: "See why your disk is full.",
        sub: "The safe part goes in one click; your own files stay your call.",
      },
    },
  },
  {
    shot: "05-notes",
    crop: [0, 0.04, 0.65],
    cutout: [0.26, 0.125, 0.46, 0.275],
    text: {
      de: {
        title: "ncrs — Notizen",
        headline: "Notizen, die deine Dateien bleiben.",
        sub: "Notizen bleiben deine Dateien: auf Wunsch verschlüsselt, und jede Datei kann eine Notiz haben.",
      },
      en: {
        title: "ncrs — Notes",
        headline: "Notes that stay your files.",
        sub: "Notes stay your own files: encrypted if you like, and any file can have a note.",
      },
    },
  },
  {
    shot: "06-main",
    crop: [0, 0, 0.68],
    cutout: [0, 0, 0.496, 0.209],
    text: {
      de: {
        title: "ncrs — Dateimanager",
        headline: "Archive und Server öffnen wie Ordner.",
        sub: "Links ein ZIP-Archiv, rechts ein SFTP-Server: beide öffnen sich wie normale Ordner.",
      },
      en: {
        title: "ncrs — File manager",
        headline: "Archives and servers open like folders.",
        sub: "A ZIP archive on the left, an SFTP server on the right: both open like ordinary folders.",
      },
    },
  },
  {
    shot: "07-compare",
    crop: [0, 0.04, 0.55],
    cutout: [0, 0.166, 0.5, 0.221],
    text: {
      de: {
        title: "ncrs — Ordnervergleich",
        headline: "Sieh, was zwischen zwei Ordnern abweicht.",
        sub: "Neuer, älter, nur auf einer Seite: ein Klick gleicht beide an.",
      },
      en: {
        title: "ncrs — Compare folders",
        headline: "See what differs between two folders.",
        sub: "Newer, older, only on one side: one click brings both in line.",
      },
    },
  },
  {
    shot: "08-git",
    crop: [0, 0, 0.78],
    cutout: [0.26, 0.2755, 0.472, 0.192],
    cutPos: [0.56, 0.08],
    text: {
      de: {
        title: "ncrs — Git",
        headline: "Dein ganzer Git-Verlauf in einem Fenster.",
        sub: "Commits, Branches und Diffs lesen, ohne das Programm zu wechseln.",
      },
      en: {
        title: "ncrs — Git",
        headline: "Your whole Git history in one window.",
        sub: "Read commits, branches and diffs without switching programs.",
      },
    },
  },
  {
    shot: "10-monitor",
    crop: [0, 0, 0.62],
    cutout: [0, 0.655, 0.49, 0.285],
    text: {
      de: {
        title: "ncrs — Monitor",
        headline: "Sieh, was dein Mac gerade leistet.",
        sub: "Prozessor, Speicher, Netzwerk und Laufwerke, bis zu 24 Stunden zurück.",
      },
      en: {
        title: "ncrs — Monitor",
        headline: "See how hard your Mac is working.",
        sub: "Processor, memory, network and drives, up to 24 hours back.",
      },
    },
  },
  {
    shot: "09-repos",
    crop: [0, 0, 0.9],
    cutout: [0.015, 0.131, 0.97, 0.19],
    cutPos: [0.04, 0.6],
    cutW: 2300,
    text: {
      de: {
        title: "ncrs — Repositories",
        headline: "Alle Repositories auf einen Blick.",
        sub: "Branch, Rückstand und offene Änderungen aller Projekte in einer Liste.",
      },
      en: {
        title: "ncrs — Repositories",
        headline: "All your repositories at a glance.",
        sub: "Branch, commits behind and open changes of every project in one list.",
      },
    },
  },
];

export const FONT = "'SF Pro Display',-apple-system,Inter,system-ui,sans-serif";
export const FOCUS_YELLOW = "#e8c547";
export const WINDOW_TOP = H * 0.33;
const WINDOW_WIDTH = 2000;
const url = (locale: Locale, shot: string) =>
  pathToFileURL(join(shotsDir, `${locale}-${shot}.png`)).href;

function windowFrame(src: string, title: string, [cx, cy, cw]: Crop, width: number, style: string) {
  const bar = 52;
  const imgW = width / cw;
  const contentH = (width * SRC_H) / SRC_W;
  const imgH = (imgW * SRC_H) / SRC_W;
  const dot = (c: string) =>
    `<i style="width:22px;height:22px;border-radius:50%;background:${c};display:block"></i>`;
  return `<div data-window style="position:absolute;width:${width}px;height:${contentH + bar}px;border-radius:26px;overflow:hidden;background:#15131c;box-shadow:0 60px 140px rgba(0,0,0,.65),0 0 0 2px rgba(255,255,255,.14);${style}">
    <div style="position:relative;height:${bar}px;background:#1d1a27;display:flex;align-items:center;gap:14px;padding-left:24px">${dot("#ff5f57")}${dot("#febc2e")}${dot("#28c840")}
      <div style="position:absolute;left:0;right:0;text-align:center;font-size:24px;color:#9a93ad;letter-spacing:.01em">${title}</div></div>
    <div style="position:relative;width:${width}px;height:${contentH}px;overflow:hidden">
      <img src="${src}" style="position:absolute;width:${imgW}px;left:${-cx * imgW}px;top:${-cy * imgH}px"></div>
  </div>`;
}

function cutoutBox(src: string, [x, y, cw, ch]: Cutout, width: number, style: string) {
  const shotW = width / cw;
  const shotH = (shotW * SRC_H) / SRC_W;
  const height = shotH * ch;
  return `<div data-cutout style="position:absolute;width:${width}px;height:${height}px;border-radius:24px;overflow:hidden;box-shadow:0 40px 110px rgba(0,0,0,.7),0 0 0 3px rgba(139,92,246,.55),0 0 0 4px ${FOCUS_YELLOW}55;${style}">
    <img src="${src}" style="position:absolute;width:${shotW}px;left:${-x * shotW}px;top:${-y * shotH}px"></div>`;
}

export function strip(locale: Locale) {
  const total = W * slides.length;
  const glow = H * 1.5;
  const glows = slides
    .map(
      (_, i) =>
        `<div style="position:absolute;left:${(i + 1) * W - glow / 2}px;top:${H * 0.35}px;width:${glow}px;height:${glow}px;background:radial-gradient(closest-side,rgba(139,92,246,.38),transparent)"></div>`,
    )
    .join("");
  const body = slides
    .map((s, i) => {
      const left = i * W;
      const even = i % 2 === 0;
      const last = i === slides.length - 1;
      const src = url(locale, s.shot);
      const t = s.text[locale];
      // Even windows hang ~30% over the right seam; odd ones sit inside, after the tail of the previous window.
      const winLeft = last ? 0.3 * W : even ? 0.514 * W : 0.264 * W;
      const win = windowFrame(
        src,
        t.title,
        s.crop,
        last ? 1800 : WINDOW_WIDTH,
        `left:${left + winLeft}px;top:${WINDOW_TOP}px;transform:rotate(${even ? 1.2 : -1.2}deg)`,
      );
      const cut = even
        ? cutoutBox(src, s.cutout, s.cutW ?? 1350, `left:${left + W * (s.cutPos?.[0] ?? 0.05)}px;top:${H * (s.cutPos?.[1] ?? 0.42)}px;transform:rotate(-2deg)`)
        : cutoutBox(src, s.cutout, s.cutW ?? 1350, `left:${left + W * (s.cutPos?.[0] ?? 0.535)}px;top:${H * (s.cutPos?.[1] ?? 0.08)}px;transform:rotate(2deg)`);
      return `${win.replace("data-window", `data-window data-i="${i}"`)}${cut.replace("data-cutout", `data-cutout data-i="${i}"`)}
      <div data-slot="${i}" style="position:absolute;left:${left + W * 0.05}px;top:${H * 0.045}px;width:${W * 0.5}px">
        <div style="font-size:92px;line-height:1.08;font-weight:750;letter-spacing:-.02em;color:#f4f1fb">${t.headline}</div>
        <div style="width:120px;height:4px;background:${FOCUS_YELLOW};margin:30px 0 24px;border-radius:2px"></div>
        <div style="font-size:48px;line-height:1.25;color:#b9b2cc">${t.sub}</div>
      </div>`;
    })
    .join("");
  return `<body style="margin:0"><div style="position:relative;width:${total}px;height:${H}px;overflow:hidden;font-family:${FONT};background:linear-gradient(135deg,#0c0a13,#171127 50%,#0c0a13)">${glows}${body}</div></body>`;
}

if (import.meta.main) {
// Playwright 1.62.1 may ask for a headless-shell revision that is not installed; CHROMIUM_PATH points at any installed one.
const chromiumPath = process.env["CHROMIUM_PATH"];
const browser = await chromium.launch(chromiumPath ? { executablePath: chromiumPath } : {});
for (const locale of ["de", "en"] as const) {
  const dir = join(outRoot, locale);
  mkdirSync(dir, { recursive: true });
  const file = join(dir, "strip.html");
  await Bun.write(file, strip(locale));
  for (const scale of [1, 0.5]) {
    const page = await browser.newPage({
      viewport: { width: W * slides.length, height: H },
      deviceScaleFactor: scale,
    });
    await page.goto(pathToFileURL(file).href);
    await page.evaluate(() => Promise.all([...document.images].map((i) => i.decode())));
    if (scale === 0.5) {
      await page.screenshot({ path: join(dir, "strip.png") });
    } else {
      const problems = await page.evaluate(
        ({ w, h, maxHeadlineBottom }) => {
          const out: string[] = [];
          for (const el of document.querySelectorAll<HTMLElement>("[data-slot]")) {
            const slot = Number(el.dataset["slot"]);
            const r = el.getBoundingClientRect();
            if (r.left < slot * w || r.right > (slot + 1) * w) out.push(`headline ${slot} crosses a seam`);
            if (r.bottom > maxHeadlineBottom) out.push(`headline ${slot} reaches the window (${Math.round(r.bottom)})`);
          }
          for (const el of document.querySelectorAll<HTMLElement>("[data-cutout]")) {
            const r = el.getBoundingClientRect();
            if (r.top < 0 || r.bottom > h) out.push(`cutout off canvas at ${Math.round(r.left)}`);
          }
          return out;
        },
        { w: W, h: H, maxHeadlineBottom: WINDOW_TOP - 20 },
      );
      if (problems.length > 0) throw new Error(`${locale}: ${problems.join("; ")}`);
      for (let i = 0; i < slides.length; i++)
        await page.screenshot({
          path: join(dir, `${String(i + 1).padStart(2, "0")}.png`),
          clip: { x: i * W, y: 0, width: W, height: H },
        });
    }
    await page.close();
  }
}
await browser.close();
console.log(`store stills: ${outRoot}`);
}
