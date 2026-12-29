# Public website

GitHub Pages serves this static landing page. The Website workflow stages just
`index.html`, `style.css` and the current app icon, checks the landing-page
contract, and deploys only `main`. No old Rust toolchain or demo is built.

Preview locally from the repository root:

```sh
site=$(mktemp -d)
cp website/index.html website/style.css blood/icon.png "$site/"
python3 website/test_site.py "$site"
python3 -m http.server 8000 --directory "$site"
```

Current-app links track GitHub Latest. The retired Rust version is explicitly
pinned to v0.1.84; do not send its users to the Blood release.
