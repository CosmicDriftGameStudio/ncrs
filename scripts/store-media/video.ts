// Store video: the panorama strip as a camera move, with voice and music. Cuts per language into
// target/store-media/video/<lang>/: hero.mp4, social.mp4, appstore.mp4, web/<lang>.{mp4,jpg,vtt}.
// Usage: bun video.ts            (all cuts, de and en)
// Env:   VIDEO_LANGS=en          only these languages
//        VIDEO_FRAME_AT=<ms>[:end|:appstore]   write one PNG (slide strip, or end card) and stop
//        VIDEO_RANGE=<from s>:<to s>           render only that part of the strip as clip.mp4 (silent)
//        CHROMIUM_PATH=<headless shell>        if Playwright wants a revision that is not installed
// Voice lines are cached as PCM in scripts/trailer/voice/ (only a missing file calls the API, needs OPENROUTER_API_KEY).
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { chromium, type Page } from "playwright";
import { FONT, FOCUS_YELLOW, H, slides, SRC_H, SRC_W, strip, W, type Locale } from "./panorama";

const FPS = 30;
const VIEW_W = 1920;
const VIEW_H = 1080;
// Camera start/end per slide as [centre x, centre y, zoom]; even slides keep the cutout bottom-left, odd ones top-right.
const camStates = (i: number): number[][] => {
  if (i === slides.length - 1) return [[730, 0.72], [1400, 900, 0.86]];
  return i % 2 === 0 ? [[730, 0.72], [1250, 850, 0.9]] : [[700, 0.72], [2150, 620, 0.9]];
};
const SLIDE_SECONDS = 4.2;
const PAN_SECONDS = 1.1;
const END_SECONDS = 5.5;
const CROSSFADE = 0.6;
const SOCIAL_SLIDES = 4;
const VOICE_OFFSET = 0.7;
const MUSIC_VOLUME = 0.5;
const DUCKED = 0.55;
const AI_NOTICE = "Voice and music AI-generated (Google Gemini TTS, Google Lyria)";

const TTS_MODEL = "google/gemini-3.8-flash-tts";
const TTS_VOICE = "Kore";
const TTS_INSTRUCTIONS = "Warm, calm, confident narrator for a product film. Clear and unhurried, slight smile, no shouting.";

const root = resolve(import.meta.dir, "../..");
const trailerDir = resolve(import.meta.dir, "../trailer");
const voiceCache = join(trailerDir, "voice");
const music = join(trailerDir, "music.mp3");
const work = join(root, "target/store-media/video");
mkdirSync(voiceCache, { recursive: true });

const isLocale = (value: string): value is Locale => value === "de" || value === "en";
const langs = (process.env["VIDEO_LANGS"] ?? "de,en").split(",").map((lang) => lang.trim());
const unknownLangs = langs.filter((lang) => !isLocale(lang));
if (unknownLangs.length > 0) throw new Error(`VIDEO_LANGS: unknown ${unknownLangs.join(",")}, expected de and/or en`);
const locales = langs.filter(isLocale);

const endTexts: Record<Locale, { tagline: string; channels: string; ai: string }> = {
  en: {
    tagline: "The two-panel file manager with superpowers.",
    channels: "Free and open source · App Store · Homebrew · Linux · Windows",
    ai: "Voice and music AI-generated",
  },
  de: {
    tagline: "Der Dateimanager mit zwei Panels und Superkräften.",
    channels: "Kostenlos und Open Source · App Store · Homebrew · Linux · Windows",
    ai: "Stimme und Musik KI-erzeugt",
  },
};

function ffmpeg(args: string[]) {
  const run = Bun.spawnSync(["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", ...args], { stderr: "inherit" });
  if (run.exitCode !== 0) throw new Error(`ffmpeg ${args.slice(0, 6).join(" ")} failed`);
}

function probeSeconds(file: string): number {
  const run = Bun.spawnSync(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", file]);
  const duration = Number.parseFloat(run.stdout.toString());
  if (run.exitCode !== 0 || Number.isNaN(duration)) throw new Error(`ffprobe could not read the length of ${file}`);
  return duration;
}

/** Voice line as WAV in the work dir; the PCM lives in the shared cache. Returns the file and seconds. */
async function speak(id: string, text: string): Promise<{ wav: string; seconds: number }> {
  const hash = createHash("sha256").update(JSON.stringify([text, TTS_MODEL, TTS_VOICE, TTS_INSTRUCTIONS])).digest("hex").slice(0, 8);
  const pcm = join(voiceCache, `${id}-${hash}.pcm`);
  if (!existsSync(pcm)) {
    const key = process.env["OPENROUTER_API_KEY"];
    if (!key) throw new Error(`voice/${id}-${hash}.pcm is missing and OPENROUTER_API_KEY is not set`);
    const res = await fetch("https://openrouter.ai/api/v1/audio/speech", {
      method: "POST",
      headers: { Authorization: `Bearer ${key}`, "Content-Type": "application/json" },
      body: JSON.stringify({ model: TTS_MODEL, input: text, voice: TTS_VOICE, response_format: "pcm", instructions: TTS_INSTRUCTIONS }),
    });
    if (!res.ok) throw new Error(`tts ${id}: ${res.status} ${await res.text()}`);
    writeFileSync(pcm, new Uint8Array(await res.arrayBuffer()));
  }
  const wav = join(work, "voice", `${id}.wav`);
  mkdirSync(join(work, "voice"), { recursive: true });
  ffmpeg(["-f", "s16le", "-ar", "24000", "-ac", "1", "-i", pcm, wav]);
  return { wav, seconds: readFileSync(pcm).byteLength / 2 / 24000 };
}

// ---- Page side: everything is a pure function of t ----

type StageConfig = {
  crops: [number, number, number][];
  cutouts: [number, number, number, number][];
  w: number;
  h: number;
  viewW: number;
  viewH: number;
  cams: number[][][];
  slide: number;
  pan: number;
  srcW: number;
  srcH: number;
};

function installStage(cfg: StageConfig) {
  const clamp = (x: number) => Math.min(1, Math.max(0, x));
  const easeOut = (x: number) => 1 - (1 - clamp(x)) ** 3;
  const easeInOut = (x: number) => {
    const c = clamp(x);
    return c < 0.5 ? 4 * c * c * c : 1 - (-2 * c + 2) ** 3 / 2;
  };
  const cam = document.getElementById("cam") as HTMLElement;
  const count = cfg.crops.length;
  const pick = (selector: string, i: number) => document.querySelector(`${selector}[data-i="${i}"]`) as HTMLElement;
  const parts = Array.from({ length: count }, (_, i) => {
    const win = pick("[data-window]", i);
    const cut = pick("[data-cutout]", i);
    const slot = document.querySelector(`[data-slot="${i}"]`) as HTMLElement;
    cut.style.background = "#14121a";
    return { win, cut, slot, winBase: win.style.transform, cutBase: cut.style.transform };
  });
  const mix = (a: number[], b: number[], k: number) => a.map((v, n) => v + (b[n] - v) * k);
  // Slide i at progress u of its hold: the left edge stays pinned (headline in view) while the zoom barely moves,
  // then the camera pushes in on the detail once the headline has faded.
  const holdState = (i: number, u: number) => {
    const [[cyA, zA], [bx, by, bz]] = cfg.cams[i];
    const k = easeInOut((u - 0.5) / 0.5);
    const kx = easeInOut((u - 0.72) / 0.28);
    const z = zA + 0.03 * u + (bz - zA - 0.03) * k;
    const pinned = i * cfg.w + 100 + cfg.viewW / (2 * z);
    return [pinned + (i * cfg.w + bx - pinned) * kx, cyA + (by - cyA) * k, z];
  };
  const stateAt = (t: number) => {
    for (let i = 0; i < count - 1; i++) {
      const holdEnd = (i + 1) * cfg.slide - cfg.pan;
      if (t <= holdEnd) return holdState(i, clamp((t - i * cfg.slide) / (holdEnd - i * cfg.slide)));
      if (t < (i + 1) * cfg.slide) return mix(holdState(i, 1), holdState(i + 1, 0), easeInOut((t - holdEnd) / cfg.pan));
    }
    return holdState(count - 1, clamp((t - (count - 1) * cfg.slide) / cfg.slide));
  };
  (globalThis as unknown as { render: (t: number) => void }).render = (t: number) => {
    const [camX, camY, zoom] = stateAt(t);
    const halfW = cfg.viewW / zoom / 2;
    const halfH = cfg.viewH / zoom / 2;
    const cx = Math.min(cfg.w * count - halfW, Math.max(halfW, camX));
    const cy = Math.min(cfg.h - halfH, Math.max(halfH, camY));
    cam.style.transform = `scale(${zoom}) translate(${-(cx - halfW)}px, ${-(cy - halfH)}px)`;
    parts.forEach(({ win, cut, slot, winBase, cutBase }, i) => {
      const start = i === 0 ? 0.15 : i * cfg.slide - 0.3;
      const fadeFrom = (i + 1) * cfg.slide - cfg.pan - 1.2;
      const out = i === count - 1 ? 1 : 1 - clamp((t - fadeFrom) / 0.5);
      Array.from(slot.children).forEach((child, k) => {
        const p = easeOut((t - start - k * 0.18) / 0.7);
        (child as HTMLElement).style.opacity = `${p * out}`;
        (child as HTMLElement).style.transform = `translateY(${(1 - p) * 36}px)`;
      });
      const body = i === 0 ? 0.15 : i * cfg.slide - 0.75;
      const wp = easeOut((t - body - 0.1) / 0.8);
      win.style.opacity = `${wp}`;
      win.style.transform = `translateY(${(1 - wp) * 70}px) ${winBase}`;
      const grow = easeOut((t - body - 0.95) / 0.95);
      const [x, y, cw, ch] = cfg.cutouts[i];
      const [cropX, cropY, cropW] = cfg.crops[i];
      const imgW = win.offsetWidth / cropW;
      const imgH = (imgW * cfg.srcH) / cfg.srcW;
      const srcCx = win.offsetLeft + (x + cw / 2 - cropX) * imgW;
      const srcCy = win.offsetTop + 52 + (y + ch / 2 - cropY) * imgH;
      const from = Math.min(1, Math.max(0.12, (cw * imgW) / cut.offsetWidth));
      const dx = (srcCx - (cut.offsetLeft + cut.offsetWidth / 2)) * (1 - grow);
      const dy = (srcCy - (cut.offsetTop + cut.offsetHeight / 2)) * (1 - grow);
      cut.style.opacity = `${clamp(grow * 4)}`;
      cut.style.transform = `translate(${dx}px, ${dy}px) scale(${from + (1 - from) * grow}) ${cutBase}`;
    });
  };
}

function stripPage(locale: Locale) {
  return strip(locale)
    .replace('<body style="margin:0">', `<body style="margin:0;background:#0c0a13;overflow:hidden"><div id="cam" style="position:absolute;left:0;top:0;transform-origin:0 0">`)
    .replace("</body>", "</div></body>");
}

function endPage(locale: Locale, appstore: boolean) {
  const text = endTexts[locale];
  const channels = appstore ? "" : `<div id="l3" style="font-size:34px;color:#8f88a6;margin-top:46px">${text.channels}</div>`;
  return `<body style="margin:0;width:${VIEW_W}px;height:${VIEW_H}px;overflow:hidden;background:linear-gradient(135deg,#0c0a13,#171127 50%,#0c0a13);font-family:${FONT};color:#f4f1fb">
  <div style="position:absolute;left:560px;top:140px;width:800px;height:800px;background:radial-gradient(closest-side,rgba(139,92,246,.38),transparent)"></div>
  <div style="position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center">
    <div id="l1" style="font-size:210px;font-weight:750;letter-spacing:-.03em">ncrs</div>
    <div style="width:120px;height:4px;background:${FOCUS_YELLOW};margin:26px 0 34px;border-radius:2px" id="bar"></div>
    <div id="l2" style="font-size:52px;color:#d9d3ea;max-width:1500px;line-height:1.25">${text.tagline}</div>
    ${channels}
  </div>
  <div id="ai" style="position:absolute;bottom:34px;left:0;right:0;text-align:center;font-size:22px;color:#6f6884">${text.ai}</div>
  <script>
  const clamp = (x) => Math.min(1, Math.max(0, x));
  const eo = (x) => 1 - (1 - clamp(x)) ** 3;
  window.render = (t) => {
    ["l1", "bar", "l2", "l3", "ai"].forEach((id, k) => {
      const el = document.getElementById(id);
      if (!el) return;
      const p = eo((t - 0.1 - k * 0.22) / 0.7);
      el.style.opacity = p;
      el.style.transform = "translateY(" + (1 - p) * 30 + "px)";
    });
  };
  </script></body>`;
}

// ---- Rendering ----

async function encodeFrames(page: Page, from: number, to: number, target: string) {
  const encoder = Bun.spawn(
    ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-f", "image2pipe", "-framerate", `${FPS}`, "-c:v", "mjpeg", "-i", "-",
      "-vf", "scale=in_range=pc:out_range=tv,format=yuv420p", "-c:v", "libx264", "-crf", "17", "-r", `${FPS}`, target],
    { stdin: "pipe", stderr: "inherit" },
  );
  const frames = Math.ceil((to - from) * FPS);
  for (let frame = 0; frame < frames; frame++) {
    await page.evaluate((time) => (globalThis as unknown as { render: (t: number) => void }).render(time), from + frame / FPS);
    encoder.stdin.write(await page.screenshot({ type: "jpeg", quality: 92 }));
  }
  encoder.stdin.end();
  if ((await encoder.exited) !== 0) throw new Error(`encode ${target} failed`);
}

const chromiumPath = process.env["CHROMIUM_PATH"];
const browser = await chromium.launch(chromiumPath ? { executablePath: chromiumPath } : {});

async function openStrip(locale: Locale) {
  const dir = join(work, locale);
  mkdirSync(dir, { recursive: true });
  const file = join(dir, "stage.html");
  await Bun.write(file, stripPage(locale));
  const page = await browser.newPage({ viewport: { width: VIEW_W, height: VIEW_H }, deviceScaleFactor: 1 });
  await page.goto(pathToFileURL(file).href);
  await page.evaluate(() => Promise.all([...document.images].map((i) => i.decode())));
  await page.evaluate(
    `(${installStage.toString()})(${JSON.stringify({
      crops: slides.map((s) => s.crop),
      cutouts: slides.map((s) => s.cutout),
      w: W,
      h: H,
      viewW: VIEW_W,
      viewH: VIEW_H,
      cams: slides.map((_, i) => camStates(i)),
      slide: SLIDE_SECONDS,
      pan: PAN_SECONDS,
      srcW: SRC_W,
      srcH: SRC_H,
    } satisfies StageConfig)})`,
  );
  return page;
}

async function openEnd(locale: Locale, appstore: boolean) {
  const file = join(work, locale, appstore ? "end-appstore.html" : "end.html");
  await Bun.write(file, endPage(locale, appstore));
  const page = await browser.newPage({ viewport: { width: VIEW_W, height: VIEW_H }, deviceScaleFactor: 1 });
  await page.goto(pathToFileURL(file).href);
  return page;
}

const frameAt = process.env["VIDEO_FRAME_AT"];
const range = process.env["VIDEO_RANGE"];
const mainSeconds = slides.length * SLIDE_SECONDS;

if (frameAt && !Number.isFinite(Number(frameAt.split(":")[0]))) {
  throw new Error(`VIDEO_FRAME_AT=${frameAt}: expected <ms>[:end|:appstore]`);
}
const rangeSeconds = range?.split(":").map(Number);
if (rangeSeconds && !(rangeSeconds.length === 2 && rangeSeconds.every(Number.isFinite) && 0 <= rangeSeconds[0] && rangeSeconds[0] < rangeSeconds[1])) {
  throw new Error(`VIDEO_RANGE=${range}: expected <from s>:<to s> with 0 <= from < to`);
}

for (const locale of locales) {
  const dir = join(work, locale);
  mkdirSync(join(dir, "web"), { recursive: true });

  if (frameAt) {
    const [ms, which] = frameAt.split(":");
    const t = Number(ms) / 1000;
    const page = which ? await openEnd(locale, which === "appstore") : await openStrip(locale);
    await page.evaluate((time) => (globalThis as unknown as { render: (t: number) => void }).render(time), t);
    const target = join(work, `frame-${locale}-${ms}${which ? `-${which}` : ""}.png`);
    await page.screenshot({ path: target });
    console.log(target);
    await page.close();
    continue;
  }
  if (rangeSeconds) {
    const [from, to] = rangeSeconds;
    const page = await openStrip(locale);
    await encodeFrames(page, from, to, join(dir, "clip.mp4"));
    await page.close();
    console.log(join(dir, "clip.mp4"));
    continue;
  }

  // Silent picture: the strip once, the two end cards.
  const strip_ = await openStrip(locale);
  await encodeFrames(strip_, 0, mainSeconds, join(dir, "main.silent.mp4"));
  await strip_.close();
  for (const appstore of [false, true]) {
    const page = await openEnd(locale, appstore);
    await encodeFrames(page, 0, END_SECONDS, join(dir, appstore ? "end-appstore.silent.mp4" : "end.silent.mp4"));
    await page.close();
  }

  // Voice: one line per slide (its headline) and the tagline at the end.
  const lines = await Promise.all([
    ...slides.map((s, i) => speak(`store-${locale}-${String(i + 1).padStart(2, "0")}`, s.text[locale].headline)),
    speak(`store-${locale}-end`, endTexts[locale].tagline),
  ]);
  const musicSeconds = probeSeconds(music);

  /** One cut: the first `count` slides, then the end card; voice windows and music ducking follow the same times. */
  function cut(name: string, count: number, appstore: boolean) {
    const mainLength = count * SLIDE_SECONDS;
    const endStart = mainLength - CROSSFADE;
    const total = endStart + END_SECONDS;
    if (musicSeconds < total) throw new Error(`music.mp3 is ${musicSeconds.toFixed(1)} s, ${name} needs ${total.toFixed(1)} s`);
    const voices: { wav: string; from: number; to: number }[] = [];
    for (let i = 0; i < count; i++) voices.push({ wav: lines[i].wav, from: i * SLIDE_SECONDS + VOICE_OFFSET, to: i * SLIDE_SECONDS + VOICE_OFFSET + lines[i].seconds });
    const endLine = lines[slides.length];
    voices.push({ wav: endLine.wav, from: endStart + 0.9, to: endStart + 0.9 + endLine.seconds });
    const inputs = ["-t", `${mainLength}`, "-i", join(dir, "main.silent.mp4"), "-i", join(dir, appstore ? "end-appstore.silent.mp4" : "end.silent.mp4"), "-i", music];
    const filters = [`[0:v][1:v]xfade=transition=fade:duration=${CROSSFADE}:offset=${endStart.toFixed(3)},format=yuv420p[v]`];
    voices.forEach((voice, n) => {
      inputs.push("-i", voice.wav);
      filters.push(`[${n + 3}:a]adelay=${Math.round(voice.from * 1000)}:all=1[v${n}]`);
    });
    const duck = voices.map((v) => `volume=${DUCKED}:enable='between(t,${v.from.toFixed(3)},${v.to.toFixed(3)})'`).join(",");
    filters.push(`[2:a]volume=${MUSIC_VOLUME},afade=t=in:st=0:d=1,afade=t=out:st=${(total - 1.5).toFixed(3)}:d=1.5,${duck}[m]`);
    const labels = voices.map((_, n) => `[v${n}]`).join("");
    filters.push(`${labels}amix=inputs=${voices.length}:normalize=0[voice]`);
    filters.push(`[m][voice]amix=inputs=2:normalize=0,atrim=0:${total.toFixed(3)}[a]`);
    const target = join(dir, name);
    ffmpeg([...inputs, "-filter_complex", filters.join(";"), "-map", "[v]", "-map", "[a]", "-c:v", "libx264", "-crf", "17", "-preset", "medium", "-pix_fmt", "yuv420p",
      "-c:a", "aac", "-b:a", "256k", "-ar", "48000", "-metadata", `comment=${AI_NOTICE}`, "-movflags", "+faststart", target]);
    return { target, total, voices };
  }

  const hero = cut("hero.mp4", slides.length, false);
  const social = cut("social.mp4", SOCIAL_SLIDES, false);
  const appstore = cut("appstore.mp4", SOCIAL_SLIDES, true);
  copyFileSync(hero.target, join(dir, "web", `${locale}.mp4`));
  ffmpeg(["-ss", `${SLIDE_SECONDS - 0.5}`, "-i", hero.target, "-frames:v", "1", "-q:v", "2", join(dir, "web", `${locale}.jpg`)]);
  const stamp = (s: number) => new Date(Math.round(s * 1000)).toISOString().slice(11, 23);
  const texts = [...slides.map((s) => s.text[locale].headline), endTexts[locale].tagline];
  const cues = hero.voices.map((v, i) => `${stamp(v.from)} --> ${stamp(v.to)}\n${texts[i]}`);
  writeFileSync(join(dir, "web", `${locale}.vtt`), `WEBVTT\n\n${cues.join("\n\n")}\n`);

  for (const out of [hero, social, appstore]) console.log(`${locale} ${out.target.split("/").pop()} ${out.total.toFixed(1)}s`);
}
await browser.close();
