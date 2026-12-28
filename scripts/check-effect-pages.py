"""Cross-check generated documentation with public HTML, keeping the corpus local."""
import concurrent.futures
import hashlib
import html
import json
from pathlib import Path
import re
import subprocess
import sys
import time
from urllib.parse import urlparse


audit = Path(__file__).resolve().parents[1] / "target/effect-audit"
source = audit / "docs-src/docs/effects"
pages = json.loads((audit / "references.json").read_text())["pages"]
cache = audit / "public-pages"
cache.mkdir(exist_ok=True)


def normalized(text):
    plain = html.unescape(re.sub(r"<[^>]*>", "", text))
    return re.sub(r"[\s\u200b]", "", plain)


def table_rows(page):
    return [[normalized(cell) for cell in re.findall(r"<td[^>]*>(.*?)</td>", row, re.S)]
            for row in re.findall(r"<tr[^>]*>(.*?)</tr>", page, re.S) if "<td" in row]


def check(item):
    key, info = item
    url = urlparse(info["url"])
    assert url.scheme == "https" and url.hostname == "kuchingneko28.github.io"
    relative = url.path.split("/effects/")[1]
    assert re.fullmatch(r"[\w-]+/[\w.-]+\.html", relative), relative
    path = (source / relative).with_suffix(".md")
    md = path.read_bytes()
    assert hashlib.sha256(md).hexdigest() == info["pageHash"], key
    out = cache / (key + ".html")
    if "--refresh" in sys.argv or not out.is_file():
        raw = subprocess.check_output(["curl", "-fsS", "--retry", "2", "--max-time", "25", info["url"]])
        content = raw.decode()
        assert "<main" in content and "</main>" in content, key
        out.write_bytes(raw)
        time.sleep(0.35)
    else:
        content = out.read_text()
    body = content[content.index("<main"):content.index("</main>")]
    local = md.decode()
    plain = normalized(body)
    headings = re.findall(r"^#+ (.+?)(?: <Badge.*)?$", local, re.M)
    descriptions = re.findall(r"^> (.*)$", local, re.M)
    tips = re.findall(r"::: tip\n(.*?)\n:::", local, re.S)
    missing = [n for n, text in enumerate(headings + descriptions + tips)
               if normalized(text.strip().replace("**","").replace(chr(96),"")) not in plain]
    cells = table_rows(local)
    return key, dict(page_sha256=info["pageHash"],
                     article_sha256=hashlib.sha256(body.encode()).hexdigest(),
                     tables_match=cells == table_rows(body), rows=len(cells),
                     xml_id=info["id"] in plain, missing_sections=missing)


if __name__ == "__main__":
    assert len(pages) == 196
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        records = dict(pool.map(check, pages.items()))
    (audit/"page-comparison.json").write_text(json.dumps(records, sort_keys=True,indent=2) + "\n")
    differences = [k for k, v in records.items() if not v["tables_match"] or
                   not v["xml_id"] or v["missing_sections"]]
    print(len(records), "complete local pages vs public articles,", sum(v["rows"] for v in records.values()),
          "parameter rows,", len(differences), "unresolved differences")
    assert not differences, differences
