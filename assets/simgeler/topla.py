"""simgeler.tsv dosyasını yeniden üretir: topla.py <lucide-static paketi> <simple-icons paketi>"""
import json, re, sys
from pathlib import Path

lucide, brands = map(Path, sys.argv[1:3])
rows, seen = [], set()
tags = json.loads((lucide / "tags.json").read_text())
for file in sorted((lucide / "icons").glob("*.svg")):
    svg = re.sub(r"<!--.*?-->", "", file.read_text(), flags=re.S)
    body = re.sub(r"\s+", " ", svg[svg.index(">") + 1 : svg.rindex("</svg>")]).strip()
    if body in seen:
        continue
    seen.add(body)
    rows.append(["simge", file.stem, "", " ".join(tags.get(file.stem, [])), body.replace(" />", "/>")])
data = json.loads((brands / "data/simple-icons.json").read_text())
for icon in data:
    svg = (brands / "icons" / f"{icon['slug']}.svg").read_text()
    path = re.search(r"<path .*?/>", svg, re.S).group(0)
    rows.append(["logo", icon["slug"], icon["hex"], " ".join([icon["title"], *icon.get("aliases", {}).get("aka", [])]), path])
text = "\n".join("\t".join(re.sub(r"[\t\n]", " ", cell) for cell in row) for row in rows)
(Path(__file__).parent / "simgeler.tsv").write_text(text + "\n")
print(len(rows))
