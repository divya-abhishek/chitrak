"""Downloads the fonts, models and lighting used by the test suites.

Usage: python suites/fetch.py          download what is missing, check every file
       python suites/fetch.py --lock   also record the SHA-256 of new entries

Files go to suites/assets, which is not committed. suites/assets.json (for the
approved scenes) and suites/models.json (for the model test) record where each
one comes from, who made it, and its licence.
"""
import hashlib
import json
import pathlib
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).parent
LISTS = [HERE / "assets.json", HERE / "models.json"]


def fetch(item):
    path = HERE / "assets" / item["file"]
    if not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        request = urllib.request.Request(item["url"], headers={"User-Agent": "test-suite-fetch"})
        with urllib.request.urlopen(request, timeout=120) as reply:
            data = reply.read()
        path.write_bytes(data)
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    wrong, count = [], 0
    for path in LISTS:
        text = path.read_text(encoding="utf-8")
        items = json.loads(text)
        with ThreadPoolExecutor(6) as pool:
            sums = list(pool.map(fetch, items))
        new = False
        for item, found in zip(items, sums):
            if "--lock" in sys.argv and not item.get("sha256"):
                item["sha256"], new = found, True
            if item.get("sha256") != found:
                wrong.append(item["file"])
        if new:
            text = json.dumps(items, indent=1, ensure_ascii=False) + "\n"
            path.write_text(text, encoding="utf-8", newline="\n")
        count += len(items)
    if wrong:
        sys.exit(f"these files differ from the recorded version, delete them and retry: {wrong}")
    print(f"{count} files ready in {HERE / 'assets'}")


if __name__ == "__main__":
    main()
