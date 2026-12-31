# Public website

GitHub Pages serves this static landing page. The Website workflow stages just
`index.html`, `style.css`, `site.js`, `fonts/` and the current app icon, checks the
landing-page contract, and deploys only `main`. No old Rust toolchain or demo is built.

Preview locally from the repository root:

```sh
site=$(mktemp -d)
cp -R website/index.html website/style.css website/site.js website/fonts blood/icon.png "$site/"
python3 website/test_site.py "$site"
python3 -m http.server 8000 --directory "$site"
```

Current-app links track GitHub Latest. The retired Rust version is explicitly
pinned to v0.1.84; its source link points to the immutable archived Git tree.
Do not send its users to the Blood release.

The look follows [blood-lang.org](https://blood-lang.org): near-black, one red, a
narrow column of claims beside something to try. The drawings are our own, made in
`site.js` without a library, and the page reads fine without it. The fonts are Anton
and Victor Mono, both under the SIL Open Font License (texts in `fonts/`).

Describe what the latest release does. Work that is on `main` but not in the download
goes under **Just built**, which says so; move it up when a release has it.
