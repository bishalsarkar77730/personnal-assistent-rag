import json
import pathlib
import subprocess
import sys

NAMES = ("license", "licence", "copying", "notice", "unlicense")

metadata = json.loads(
    subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"],
        check=True,
        capture_output=True,
        encoding="utf-8",
    ).stdout
)
local = set(metadata["workspace_members"])
packages = {p["id"]: p for p in metadata["packages"]}
nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}

used, queue = set(), list(local)
while queue:
    current = queue.pop()
    if current in used:
        continue
    used.add(current)
    for dep in nodes[current]["deps"]:
        if any(kind["kind"] is None for kind in dep["dep_kinds"]):
            queue.append(dep["pkg"])

texts = {}
for package in sorted((packages[i] for i in used - local), key=lambda p: (p["name"], p["version"])):
    label = f"{package['name']} {package['version']} ({package['license'] or 'see text'})"
    folder = pathlib.Path(package["manifest_path"]).parent
    found = sorted(f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(NAMES))
    body = "\n\n".join(f.read_text(encoding="utf-8", errors="replace").strip() for f in found)
    texts.setdefault(body or f"Licence: {package['license']}. Source: {package['repository']}", []).append(label)

DOWNLOADS = """The following are downloaded only when you choose them in Settings.

Whisper speech recognition models, OpenAI, MIT licence. https://github.com/openai/whisper
Whisper-Hindi2Hinglish-Apex, Oriserve, Apache-2.0 licence. https://huggingface.co/Oriserve/Whisper-Hindi2Hinglish-Apex
Supertonic 3 voice, Supertone, OpenRAIL-M licence. https://huggingface.co/Supertone/supertonic-3
paraphrase-multilingual-MiniLM-L12-v2, Sentence Transformers, Apache-2.0 licence. https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2
CAM++ speaker verification model trained on VoxCeleb, 3D-Speaker, Alibaba DAMO Academy, Apache-2.0 licence. https://www.modelscope.cn/models/iic/speech_campplus_sv_en_voxceleb_16k

Nova also includes the Vulkan loader, The Khronos Group, Apache-2.0 licence. https://github.com/KhronosGroup/Vulkan-Loader
"""

with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as out:
    out.write(DOWNLOADS)
    out.write("\nNova includes the following open-source software.\n")
    for body, labels in texts.items():
        out.write("\n" + "=" * 78 + "\n" + "\n".join(labels) + "\n" + "-" * 78 + "\n" + body + "\n")
print(f"{sum(map(len, texts.values()))} packages, {len(texts)} distinct texts")
