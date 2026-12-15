# Elsewhere site

Astro builds the product page, local fonts and responsive screenshots into `dist/`. Cloudflare serves that directory as [Workers Static Assets](https://developers.cloudflare.com/workers/framework-guides/web-apps/astro/#if-you-have-a-static-site). The site builds independently of the desktop app.

## Desktop downloads

The site follows published desktop versions in semantic version order, including prereleases. The [Desktop workflow](../.github/workflows/desktop.yml) sends the published tag to [Site](../.github/workflows/site.yml) after uploading the packages. GitHub [suppresses ordinary workflow triggers for events created with its built-in token](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow), so Desktop sends a repository dispatch. Site also handles releases published by hand.

[The sync script](scripts/sync-release.mjs) checks the package names, upload states, sizes and GitHub digests against the published SHA256SUMS. The Mac DMG is the installer and the ZIP is required for automatic updates. After the site build and tests pass, a separate job commits only [downloads.json](src/data/downloads.json) to `main`. Cloudflare Workers Builds deploys this commit to [files.serevant.dev](https://files.serevant.dev). Local builds use the checked-in sizes and version without contacting GitHub.

An incomplete release leaves the previous links in place. To retry after repairing a release, run [Site](https://github.com/killedoxygen/elsewhere/actions/workflows/site.yml) on `main` with its exact tag, for example `v0.0.1-dev.5`. Older versions and unchanged data produce no commit. To check a published tag locally, run `node scripts/sync-release.mjs v0.0.1-dev.5` from `site/`.

## Optional direct deployment from GitHub Actions

Production uses Cloudflare’s Git integration. If you switch to direct deployments, disable Cloudflare Git builds to avoid deploying twice. The [Site workflow](../.github/workflows/site.yml) runs on pull requests and pushes to `main` that change `site/`, the [header mark](../assets/elsewhere-mark.svg), the [app icon](../assets/elsewhere.svg) or the workflow itself. Each run installs the locked dependencies, type-checks and builds the site, runs a Wrangler dry run, then tests the release logic and the built files in Chromium.

1. In Cloudflare, confirm your account has a [workers.dev subdomain](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/). The workflow creates or updates the Worker named `elsewhere-site` in [wrangler.jsonc](wrangler.jsonc). Change that name before deploying if it belongs to another project.
2. Follow [Cloudflare’s GitHub Actions instructions](https://developers.cloudflare.com/workers/ci-cd/external-cicd/github-actions/#1-authentication) to create a token using the **Edit Cloudflare Workers** template, scoped to the target account.
3. Add both values under [GitHub Settings → Secrets and variables → Actions → Repository secrets](https://github.com/killedoxygen/elsewhere/settings/secrets/actions).
   - `CLOUDFLARE_ACCOUNT_ID` holds the target account ID.
   - `CLOUDFLARE_API_TOKEN` holds the scoped token.
4. Push a site change to `main`. If the code is already on `main` when you add the secrets, select **Run workflow** on the [Site workflow page](https://github.com/killedoxygen/elsewhere/actions/workflows/site.yml) and choose `main`.

The deploy step prints the public URL, normally `https://elsewhere-site.<account-subdomain>.workers.dev`.

With both secrets unset, the workflow skips the direct upload and can still commit new download metadata. With only one set, the deploy step fails and names the missing secret. Pull requests never receive deployment credentials.

## Develop locally

From the repository root, use the Node version in [site/.nvmrc](.nvmrc).

```sh
cd site
nvm use
npm ci
npm run dev
```

## Verify a production build

Run these commands from `site/`. They require no Cloudflare account.

```sh
npm run build
npm run deploy -- --dry-run
npx playwright install --only-shell chromium
npm test
```

Playwright starts and stops Wrangler locally on port 18787. Set `CHROMIUM` to an existing Chromium executable to skip the browser install. On a fresh Linux machine, add `--with-deps` to the install command if browser libraries are missing.

- `npm run test:viewports` checks image loading and layout at widths from 280 to 3440 pixels. Selected screenshots go into `test-results/`.
- `npm run test:interactions` checks the direct download for each OS, distro shortcuts, keyboard navigation, downloads without JavaScript, reduced motion, caching and missing paths.
- `npm run preview` serves the last Astro build locally. Running `npm run deploy` **without** `--dry-run` publishes the existing `dist/` using your Cloudflare credentials.

## Update the page

- [astro.config.mjs](astro.config.mjs) sets the public origin for canonical links and social previews. After changing the wordmark or folder artwork, run `npm run build` then `node scripts/render-card.mjs` to refresh [the share image](public/elsewhere.png) with Playwright Chromium.
- After editing the [desktop icon](../assets/elsewhere.svg) or the [small-size favicon](public/favicon.svg), run `node scripts/render-icons.mjs` from `site/` to refresh the desktop, browser and home screen PNGs.
- [src/pages/index.astro](src/pages/index.astro) assembles the sections. Each section owns its layout in [src/components/sections](src/components/sections).
- [FolderWindow.astro](src/components/hero/FolderWindow.astro) renders both folders and the connecting strands as one static SVG. The [highlights](src/scripts/highlights.ts) reuse the marked paths in a cropped canvas, using a worker when available. Keep the SVG and canvas on the same [fold geometry](src/lib/transfer-geometry.ts). To check performance, record the production build at rest, while opening a folder and after scrolling past it. The highlights should move without continuous page repaints and stop when the drawing is hidden.
- [src/data/copy.ts](src/data/copy.ts) contains the main copy. [src/data/places.ts](src/data/places.ts) pairs each protocol with an annotated address and a connection tip. [src/styles/tokens.css](src/styles/tokens.css) controls the palette, type and spacing.
- [src/data/release.ts](src/data/release.ts) defines the platform defaults and display order. [src/lib/release.ts](src/lib/release.ts) derives the download and checksum URLs. When adding a package, include its suffix in [downloads.json](src/data/downloads.json) and in the desktop workflow’s package list.
- [PlatformLinks.astro](src/components/hero/PlatformLinks.astro) maps distro shortcuts to package formats. The shortcuts guide visitors to a file type. The desktop workflow records which environments have integration tests. [Simple Icons](https://github.com/simple-icons/simple-icons) supplies the distro marks at build time.
- [src/assets/shots](src/assets/shots) contains native captures of the two-pane workspace, pane layouts, concurrent uploads, folder comparison and remote editing. The workspace, layouts and comparison also have compact captures for phones. Astro generates the responsive formats. Only fingerprinted files under `/_astro/` receive the long cache lifetime in [public/_headers](public/_headers).
