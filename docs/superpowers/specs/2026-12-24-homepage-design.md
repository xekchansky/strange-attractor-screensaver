# Account homepage — design

Date: 2026-12-24
Status: draft for approval
Scope: the `xekchansky.github.io` user-pages repository (a different repository
from this one; the design and plan are kept here because the agent workflow
lives here).

## Intent

The account root `https://xekchansky.github.io/` currently serves only the
Yandex verification file and a README. Search engines can index the domain, but
there is nothing to index. The page should be a small curated showcase — three
projects with names, short bilingual descriptions and useful links — so a
person (and a crawler) arriving at the root finds the work worth linking to.

## Goals

- One static `index.html` at the root of `xekchansky.github.io`: no build, no
  JavaScript, no external assets.
- A curated showcase of three projects: `strange-attractor-screensaver`,
  `Debayering`, `N-body-problem`; all other repositories are reachable through
  one link to the GitHub profile.
- Bilingual content on one page: every description is present in Russian and
  English as visible text, so both are indexable with no language switcher.
- Basic SEO: title and description, canonical URL, Open Graph/Twitter tags,
  JSON-LD (`ProfilePage` with a `Person` and an `ItemList`), `robots.txt` with
  the sitemap URL, and `sitemap.xml` for the root.
- Contact: `xekchansky@gmail.com` and Telegram `@xekchansky`.

## Non-goals

- A full repository catalogue (the account has beginner-era drafts the owner
  does not want to showcase), per-repository detail pages, a blog.
- Live data from the GitHub API, analytics, comments, a theme/Jekyll build.
- Google Search Console itself is a follow-up: once the page exists, the owner
  provides the verification token from the console and it is added as a file or
  meta tag at the root.
- Changing the screen saver project's site.

## Constraints

- The pages repository is separate. Its `main` contains the verification file
  `yandex_bd68d40f559785c0.html` and a short `README.md`; both stay.
- GitHub Pages publishes the repository root from `main`; the file already
  serves (`https://xekchansky.github.io/` returns 200).
- The agent sandbox locks the local `.git/config` of this repository and only a
  bare `git push` reaches the network, so the pages repository cannot be
  cloned or configured conventionally. The push is done by preparing the
  commit in a local repository under `$TMPDIR`, fetching it into this
  repository as a temporary branch, and pushing that branch to
  `git@github.com:xekchansky/xekchansky.github.io.git` with a bare
  `git push <url> <branch>:main`.
- No images or fonts are downloaded: the page must stay one file plus two SEO
  files.

## Approaches considered

**1. One hand-written `index.html` with embedded CSS, plus `robots.txt` and
`sitemap.xml` (chosen).** Three cards fit in a single file; no build to
maintain; fully static and fast.

**2. Generate the page from the GitHub API in an Actions workflow.** Always
current, but curated blurbs are written by hand anyway, and three cards do not
justify a token, a workflow and a failure mode.

**3. A Jekyll theme (minima or similar).** Free styling, but a build step for a
single page and a generic look that loses the project's identity.

## Design

### Page structure

```html
<header>
  xekchansky
  Computer vision · image processing · numerical simulation
  email · Telegram
</header>
<main>
  <article> Strange Attractor Screensaver — Rust · wgpu · … — RU text — EN text — links </article>
  <article> Debayering — Python · Jupyter — RU text — EN text — links </article>
  <article> N-body problem — Python · Jupyter — RU text — EN text — links </article>
</main>
<footer> More repositories on GitHub → </footer>
```

Each card shows the Russian sentence first, then the English one, in a slightly
dimmer style, so the page reads as one system rather than two stacked
languages. Card order: screen saver, Debayering, N-body.

### Copy

Header headline: `Computer vision · image processing · numerical simulation`.
Contacts: `mailto:xekchansky@gmail.com`, `https://t.me/xekchansky`.

Strange Attractor Screensaver — `Rust · wgpu · macOS · Windows · Linux · Android · Web`
- RU: Кроссплатформенная заставка: хаотическая траектория интегрируется в
  реальном времени и рисуется лентой с затуханием. Один движок на Rust и wgpu
  для macOS, Windows, Linux, Android и браузера.
- EN: A cross-platform screen saver that integrates a chaotic trajectory in
  real time and draws it as a fading ribbon: one Rust + wgpu engine for macOS,
  Windows, Linux, Android and the browser.
- Links: Live demo → `https://xekchansky.github.io/strange-attractor-screensaver/`,
  Releases → `https://github.com/xekchansky/strange-attractor-screensaver/releases`,
  Source → `https://github.com/xekchansky/strange-attractor-screensaver`.

Debayering — `Python · Jupyter`
- RU: Реализация дебайеринга на основе guided upsampled residual
  interpolation: тетрадки, повторяющие статью и сравнивающие качество
  восстановления.
- EN: A demosaicing implementation of guided upsampled residual interpolation,
  with notebooks that reproduce the paper and compare reconstruction quality.
- Links: Source → `https://github.com/xekchansky/Debayering`,
  Paper → `http://www.ok.sc.e.titech.ac.jp/res/DM/RI.pdf`.

N-body problem — `Python · Jupyter`
- RU: Сравнение brute force и Barnes–Hut для задачи N тел: скорость итераций,
  дрейф центра масс, визуализация динамики.
- EN: Brute force versus Barnes–Hut for the N-body problem: iteration speed,
  centre-of-mass drift and a visualisation of the dynamics.
- Links: Source → `https://github.com/xekchansky/N-body-problem`,
  Example video → `https://user-images.githubusercontent.com/34571369/173067363-6adf3f9f-8a1c-401f-9184-993f419c501a.mp4`.

Footer: one link, `More repositories on GitHub →`, to
`https://github.com/xekchansky?tab=repositories`. (A Russian twin below the
English one was shipped first and removed the same day: the duplication read
worse than the extra language helped.)

### Visual style

Dark page (`#0b0b10` background), system font stack, content width capped at
860 px, one accent colour, cards separated by thin borders rather than shadows.
The screen saver site's rainbow accent may be echoed in the heading rule only.
Responsive down to phone width (cards stack). No images.

### SEO details

- `<html lang="ru">` with English blocks marked `lang="en"` (the page's primary
  audience and the owner are Russian-speaking; the Russian text comes first).
- `<title>xekchansky — projects · проекты</title>`, a bilingual
  `<meta name="description">`, `<link rel="canonical" href="https://xekchansky.github.io/">`.
- Open Graph: `og:type=profile`, `og:title`, `og:description`, `og:url`; a
  Twitter card summary.
- JSON-LD: `ProfilePage` → `mainEntity` `Person` (name, sameAs GitHub, email,
  url) and `hasPart`/`about` `ItemList` of three `SoftwareSourceCode` items
  (name, description, codeRepository, programmingLanguage).
- `robots.txt`: allow everything, `Sitemap: https://xekchansky.github.io/sitemap.xml`.
- `sitemap.xml`: one `<url>` for `https://xekchansky.github.io/`.
- The Yandex verification file and README are untouched; a Google verification
  file or meta tag is added when the owner supplies the console token.

### Verification

- Serve the files locally once (a plain static server is not a browser and does
  run in the sandbox) and check the HTML parses: title, three `<article>`s,
  both languages present, all six project links, contacts.
- After the push, fetch `https://xekchansky.github.io/`, `/robots.txt`,
  `/sitemap.xml` and the verification file with `curl` and check status 200 and
  the expected markers.
- Yandex Webmaster: submit `https://xekchansky.github.io/sitemap.xml` once the
  page is live; the owner triggers re-indexing.
