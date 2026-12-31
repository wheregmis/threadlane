"""Verify the packaged public landing page without network access."""
import re
import sys
from html.parser import HTMLParser
from pathlib import Path


class Site(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = set()
        self.links = []
        self.assets = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            assert attrs["id"] not in self.ids
            self.ids.add(attrs["id"])
        if tag == "a":
            self.links.append(attrs["href"])
        if tag == "img":
            self.assets.append(attrs["src"])
        if tag == "link":
            self.assets.append(attrs["href"])
        if tag == "script":
            self.assets.append(attrs["src"])


root = Path(sys.argv[1])
html = (root / "index.html").read_text()
site = Site()
site.feed(html)
base = "https://github.com/wheregmis/threadlane"
assert site.links.count(f"{base}/releases/latest") == 2
assert f"{base}/releases/tag/v0.1.84" in site.links
assert f"{base}/tree/5b51d24e657ef3ab134c2a2e0b3e9015af63148d/old" in site.links
assert f"{base}/tree/main/old" not in site.links
assert "Windows is not supported by the current Blood release" in html
assert "macOS 15" in html and "glibc 2.38" in html
site.assets += re.findall(r"url\((fonts/[^)]+)\)", (root / "style.css").read_text())
for url in site.links:
    if url.startswith("#"):
        assert url[1:] in site.ids, url
    assert "tree/main/mobile" not in url and not url.startswith("demo/"), url
for asset in site.assets:
    assert (root / asset).is_file(), asset
print("Static site links, platforms, legacy release and assets verified.")
